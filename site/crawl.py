#!/usr/bin/env python3
"""Visits the live site the way search engines and AI agents do, without JavaScript, and says what they get.

    python3 site/crawl.py [address] [commit]

It starts from sitemap.xml, asks for every page under each crawler's name to see whether the host treats one of them
differently, and checks what a page must have to be found, read and quoted. Exits with 1 if something is wrong.
"""
import concurrent.futures, html, json, os, re, sys, time, urllib.error, urllib.request
from urllib.parse import urldefrag, urljoin, urlsplit

HERE = os.path.dirname(os.path.abspath(__file__))
SITE = sys.argv[1] if len(sys.argv) > 1 else json.load(open(os.path.join(HERE, "config.json")))["site"]
AGENTS = {
    "a browser": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
    "Googlebot": "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
    "Bingbot": "Mozilla/5.0 (compatible; bingbot/2.0; +http://www.bing.com/bingbot.htm)",
    "GPTBot": "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; GPTBot/1.2; +https://openai.com/gptbot)",
    "OAI-SearchBot": "Mozilla/5.0 (compatible; OAI-SearchBot/1.0; +https://openai.com/searchbot)",
    "ChatGPT-User": "Mozilla/5.0 (compatible; ChatGPT-User/1.0; +https://openai.com/bot)",
    "ClaudeBot": "Mozilla/5.0 (compatible; ClaudeBot/1.0; +claudebot@anthropic.com)",
    "Claude-User": "Mozilla/5.0 (compatible; Claude-User/1.0; +Claude-User@anthropic.com)",
    "PerplexityBot": "Mozilla/5.0 (compatible; PerplexityBot/1.0; +https://perplexity.ai/perplexitybot)",
    "CCBot": "CCBot/2.0 (https://commoncrawl.org/faq/)",
    "DuckDuckBot": "DuckDuckBot/1.1; (+http://duckduckgo.com/duckduckbot.html)",
    "curl": "curl/8.5.0",
}
wrong = []


def get(url, agent="a browser"):
    for left in (2, 1, 0):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": AGENTS[agent]}), timeout=30) as r:
                return r.status, dict((k.lower(), v) for k, v in r.headers.items()), r.read()
        except urllib.error.HTTPError as e:
            return e.code, dict((k.lower(), v) for k, v in e.headers.items()), e.read()
        except OSError:
            if not left:
                return 0, {}, b""
            time.sleep(2)


def need(ok, page, words):
    if not ok:
        wrong.append(f"{page or 'home'}: {words}")


def words(page):
    t = re.sub(r"<(script|style|svg|noscript)\b.*?</\1>", " ", page, flags=re.S)
    return len(re.sub(r"<[^>]+>", " ", t).split())


def look(url):
    name = url[len(SITE):]
    asked = {a: get(url, a) for a in AGENTS}
    status, head, body = asked["a browser"]
    for a, (s, h, b) in asked.items():
        need(s == 200, name, f"{a} gets {s}")
        need(b == body, name, f"{a} gets another page than a browser")
        need("noindex" not in h.get("x-robots-tag", ""), name, f"{a} is told not to index")
    if url.endswith(".pdf"):
        need(head.get("content-type") == "application/pdf", name, "isn't sent as a PDF")
        return name, None, None, set(), set()
    t = body.decode()
    one = lambda p: (re.findall(p, t, re.S) or [""])
    title, about = html.unescape(one(r"<title>(.*?)</title>")[0]), html.unescape(one(r'<meta name="description" content="(.*?)"')[0])
    need(10 < len(title) < 80, name, f"title of {len(title)} letters")
    need(50 < len(about) < 200, name, f"description of {len(about)} letters")
    need(one(r'<link rel="canonical" href="(.*?)"') == [url], name, "canonical address isn't its own")
    need("noindex" not in one(r'<meta name="robots" content="(.*?)"')[0], name, "asks not to be indexed")
    levels = [int(x) for x in re.findall(r"<h([1-6])\b", t)]
    need(levels.count(1) == 1 and all(b <= a + 1 for a, b in zip(levels, levels[1:])), name, "headings out of order")
    for block in re.findall(r'<script type="application/ld\+json">(.*?)</script>', t, re.S) or ["none"]:
        try:
            need("@graph" in json.loads(block), name, "structured data without a graph")
        except ValueError:
            need(False, name, "structured data can't be read")
    image = one(r'<meta property="og:image" content="(.*?)"')[0]
    copy = one(r'<link rel="alternate" type="text/markdown" href="(.*?)"')[0]
    s, h, m = get(copy)
    m = m.decode()
    need(s == 200 and h.get("content-type", "").startswith("text/"), name, "no Markdown copy")
    inside = re.sub(r'<footer.*', "", t[t.index('<main'):], flags=re.S)
    for x in re.findall(r"<h[123]\b[^>]*>(.*?)</h[123]>", re.sub(r'<h\d[^>]*class="unseen".*?</h\d>', "", inside), re.S):
        x = html.unescape(re.sub(r"<a class=\"anchor\".*?</a>|<[^>]+>", "", x)).strip()
        need(re.sub(r"\W+", "", x) in re.sub(r"\W+", "", m), name, f"the Markdown copy lacks “{x}”")
    links = {urljoin(url, html.unescape(x)) for x in re.findall(r'(?:href|src)="([^"]+)"', t)} | {image}
    marks = {x for x in links if urldefrag(x)[1]}
    return name, words(t), len(m.split()), {urldefrag(x)[0] for x in links if x.startswith(SITE)}, {x for x in marks if x.startswith(SITE)}, set(re.findall(r'\bid="([^"]+)"', t)), title


def main():
    if len(sys.argv) > 2:  # a new version takes a moment to reach every server of the host
        for _ in range(30):
            if sys.argv[2][:7].encode() in get(SITE + f"?{time.time()}")[2]:
                break
            time.sleep(10)
    root = "{0.scheme}://{0.netloc}/robots.txt".format(urlsplit(SITE))
    s, _, body = get(root)
    print(f"{root}: {'none, so every crawler may read everything' if s == 404 else s}")
    if s == 200:
        print(body.decode()[:600])
    s, _, body = get(SITE + "sitemap.xml")
    pages = re.findall(r"<loc>(.*?)</loc>", body.decode())
    need(s == 200 and pages, "sitemap.xml", "can't be read")
    print(f"sitemap.xml: {len(pages)} addresses, {len(set(re.findall(r'<lastmod>(.*?)</lastmod>', body.decode())))} different dates\n")
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        seen = list(pool.map(look, pages))
        links = set().union(*(x[3] for x in seen))
        for u in ("llms.txt", "llms-full.txt", "feed.xml", "data/results.json"):
            links.add(SITE + u)
        states = dict(zip(sorted(links), pool.map(lambda u: get(u)[0], sorted(links))))
    for u, s in states.items():
        need(s == 200, u[len(SITE):], f"linked, and gives {s}")
    ids = {SITE + x[0]: x[5] for x in seen if len(x) > 5}
    for x in seen:
        for u in x[4]:
            page, mark = urldefrag(u)
            need(page not in ids or mark in ids[page], x[0], f"links to a part that isn't there: {u}")
    text = get(SITE + "llms-full.txt")[2].decode()
    need(all(f"Page: {p} " in text for p in ids), "llms-full.txt", "lacks a page")
    print("| Page | Words in the HTML | Words in the Markdown copy |\n| --- | ---: | ---: |")
    for x in seen:
        print(f"| [{x[0] or 'home'}]({SITE}{x[0]}) | {x[1] or 'a PDF'} | {x[2] or ''} |")
    print(f"\nEvery page as {', '.join(AGENTS)}: {'all the same' if not wrong else 'see below'}. {len(states)} addresses on the site are linked, llms-full.txt has {len(text.split()):,} words.")
    print("\nWrong:\n- " + "\n- ".join(wrong) if wrong else "\nNothing wrong.")
    sys.exit(bool(wrong))


main()

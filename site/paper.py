"""Turns paper/sangam.tex into a page of the website, so that it can be read without a PDF viewer.

It knows the LaTeX that this one paper uses and stops the build at a command it doesn't know, so nothing goes missing in
silence. Figures are cut out of paper/sangam.pdf as drawings where poppler's tools are installed (`pdftohtml`, `pdftocairo`);
where they aren't, the page keeps the captions and links to the PDF.
"""
import html, os, re, shutil, subprocess

import facts

esc = lambda t: html.escape(t, quote=False)
CHARS = {"dots": "…", "ldots": "…", "cdots": "⋯", "oplus": "⊕", "times": "×", "approx": "≈", "le": "≤", "ge": "≥", "quad": " ", "textbackslash": "\\", ";": " ", ",": "\u202f", " ": " ", "!": "",
         "%": "%", "&": "&amp;", "_": "_", "#": "#", "$": "$", "{": "{", "}": "}", "-": "", "\\": " ", "bigl": "", "bigr": "", "Bigl": "", "Bigr": "", "sys": "Sangam", "fig": "Fig.\u00a0",
         "noindent": "", "smallskip": "", "centering": "", "footnotesize": "", "scriptsize": "", "raggedright": "", "itshape": "", "maketitle": "", "toprule": "", "midrule": "", "bottomrule": "", "arraybackslash": ""}
WRAP = {"textbf": "strong", "emph": "em", "textit": "em", "texttt": "code", "code": "code", "win": "strong", "missed": "em", "mathrm": "span", "text": "span", "textsf": "span"}
ACCENTS = {'"': "\u0308", "'": "\u0301", "`": "\u0300", "^": "\u0302", "~": "\u0303", "v": "\u030c"}


def group(t, i):
    """The text of the {group} that starts at or after i, and where it ends."""
    while t[i] in " \n":
        i += 1
    if t[i] != "{":
        return t[i], i + 1
    depth, j = 0, i
    while True:
        if t[j] == "\\":
            j += 2
            continue
        depth += (t[j] == "{") - (t[j] == "}")
        j += 1
        if not depth:
            return t[i + 1:j - 1], j


class Paper:
    ROMAN = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV"]

    def __init__(self):
        read = lambda p: facts.text("paper/" + p)
        self.val = dict(re.findall(r"\\expandafter\\def\\csname v@(.+?)\\endcsname\{(.*)\}", read("gen/numbers.tex")))
        t = read("sangam.tex")
        t = re.sub(r"(?<!\\)%.*", "", t)
        t = re.sub(r"\\rawinput (\S+)", lambda m: read(m.group(1)), t)
        self.title = " ".join(group(t, t.index("\\title{") + 6)[0].replace("\\\\", " ").split())
        self.keywords = re.search(r"\\begin\{IEEEkeywords\}(.*?)\\end", t, re.S).group(1).strip()
        abstract = re.search(r"\\begin\{abstract\}(.*?)\\end\{abstract\}", t, re.S).group(1)
        body = t[t.index("\\end{IEEEkeywords}") + 18:t.index("\\bibliographystyle")]
        self.refs = self.bibliography(read("refs.bib"))
        self.cited, self.labels, self.nfig, self.toc, self.wide = [], {}, 0, [], set()
        self.number(body)
        self.abstract = self.inline(abstract.strip())
        self.at = [0, 0]
        self.body = self.blocks(body)

    # ---- what \ref points to ----
    def number(self, t):
        roman = self.ROMAN
        sec = sub = fig = tab = eq = 0
        here = ""
        for m in re.finditer(r"\\section\{|\\subsection\{|\\begin\{(figure|table|equation)\*?\}|\\label\{(.+?)\}", t):
            if m.group().startswith("\\section"):
                sec, sub = sec + 1, 0
                here = roman[sec]
            elif m.group().startswith("\\subsection"):
                sub += 1
                here = f"{roman[sec]}-{chr(64 + sub)}"
            elif m.group(1) == "figure":
                fig += 1
                here = str(fig)
            elif m.group(1) == "table":
                tab += 1
                here = roman[tab]
            elif m.group(1) == "equation":
                eq += 1
                here = str(eq)
            else:
                self.labels[m.group(2)] = here
                continue

    # ---- words ----
    def inline(self, t, math=False):
        out, i = [], 0
        while i < len(t):
            c = t[i]
            if c == "\\":
                m = re.compile(r"[a-zA-Z]+\*?|.", re.S).match(t, i + 1)
                cmd, i = m.group(), m.end()
                if cmd[0].isalpha():
                    while i < len(t) and t[i] == " ":
                        i += 1
                if cmd in WRAP:
                    a, i = group(t, i)
                    tag = WRAP[cmd]
                    inside = self.inline(a, math and tag != "span")
                    out.append(inside if tag == "span" else f"<{tag}>{inside}</{tag}>")
                elif cmd == "val":
                    a, i = group(t, i)
                    out.append(self.inline(self.val[a]))
                elif cmd == "loss":
                    a, i = group(t, i)
                    out.append("<em>−" + self.inline(a) + "</em>")
                elif cmd == "tofill":
                    a, i = group(t, i)
                    out.append(f"<mark>{self.inline(a)}</mark>")
                elif cmd == "para":
                    a, i = group(t, i)
                    out.append(f"<strong>{self.inline(a)}.</strong> ")
                elif cmd == "ref":
                    a, i = group(t, i)
                    out.append(f'<a href="#{self.anchor(a)}">{self.labels[a]}</a>')
                elif cmd == "eqref":
                    a, i = group(t, i)
                    out.append(f'<a href="#{self.anchor(a)}">({self.labels[a]})</a>')
                elif cmd == "cite":
                    a, i = group(t, i)
                    ns = []
                    for k in a.split(","):
                        k = k.strip()
                        if k not in self.cited:
                            self.cited.append(k)
                        ns.append(f'<a href="#ref-{self.cited.index(k) + 1}">[{self.cited.index(k) + 1}]</a>')
                    out.append(", ".join(ns))
                elif cmd == "url":
                    a, i = group(t, i)
                    out.append(f'<a href="{a}">{esc(a)}</a>')
                elif cmd == "label":
                    _, i = group(t, i)
                elif cmd == "setlength":
                    _, i = group(t, i)
                    _, i = group(t, i)
                elif cmd == "tabcolsep":
                    pass
                elif cmd in ACCENTS:
                    a, i = group(t, i)
                    out.append(a + ACCENTS[cmd])
                elif cmd == "addlinespace":
                    if t[i:i + 1] == "[":
                        i = t.index("]", i) + 1
                elif cmd == "cmidrule":
                    if t[i:i + 1] == "(":
                        i = t.index(")", i) + 1
                    _, i = group(t, i)
                elif cmd in CHARS:
                    out.append(CHARS[cmd])
                    if cmd[0].isalpha() and t[i:i + 2] == "{}":
                        i += 2
                        if cmd == "sys":
                            pass
                else:
                    raise SystemExit(f"site/paper.py doesn't know \\{cmd}: …{t[max(0, i - 60):i + 20]!r}")
            elif c == "$":
                j = i + 1
                while t[j] != "$":
                    j += 2 if t[j] == "\\" else 1
                out.append(self.inline(t[i + 1:j], True))
                i = j + 1
            elif math and c in "_^":
                a, i = group(t, i + 1)
                tag = "sub" if c == "_" else "sup"
                out.append(f"<{tag}>{self.inline(a, True)}</{tag}>")
            elif math and c.isalpha():
                out.append(f"<i>{c}</i>")
                i += 1
            elif c in "{}":
                i += 1
            elif c == "~":
                out.append("\u00a0")
                i += 1
            elif t.startswith("``", i):
                out.append("“")
                i += 2
            elif t.startswith("''", i):
                out.append("”")
                i += 2
            elif t.startswith("--", i) and not math:
                n = 3 if t.startswith("---", i) else 2
                out.append("—" if n == 3 else "–")
                i += n
            else:
                out.append({"'": "’", "-": "−" if math else "-"}.get(c, esc(c)))
                i += 1
        import unicodedata
        return unicodedata.normalize("NFC", "".join(out))

    def words(self, t):
        return re.sub(r"[ \n]+", " ", self.inline(t)).strip()

    def anchor(self, label):
        return label.replace(":", "-")

    # ---- blocks ----
    def blocks(self, t):
        out, i = [], 0
        parts = re.compile(r"\\(section|subsection)(\*?)\{|\\begin\{(\w+)(\*?)\}")
        def paragraphs(x):
            for p in re.split(r"\n\s*\n", x):
                if self.words(p):
                    out.append(f"<p>{self.words(p)}</p>")
        while True:
            m = parts.search(t, i)
            if not m:
                paragraphs(t[i:])
                break
            paragraphs(t[i:m.start()])
            if m.group(1):
                name, i = group(t, m.end() - 1)
                label = re.compile(r"\\label\{(.+?)\}").match(t, i)
                words = self.words(name)
                slug = re.sub(r"[^a-z0-9]+", "-", html.unescape(re.sub("<.*?>", "", words)).lower()).strip("-")
                anchor = self.anchor(label.group(1)) if label else slug
                level = 2 if m.group(1) == "section" else 3
                self.at = [self.at[0] + (level == 2 and not m.group(2)), 0 if level == 2 else self.at[1] + 1]
                if level == 2:
                    self.toc.append((anchor, words))
                if not m.group(2):
                    words = f"{self.ROMAN[self.at[0]]}. {words}" if level == 2 else f"{chr(64 + self.at[1])}. {words}"
                out.append(f'<h{level} id="{anchor}">{words}</h{level}>')
                i = label.end() if label else i
                continue
            env, star = m.group(3), m.group(4)
            end = f"\\end{{{env}{star}}}"
            j = t.index(end, m.end())
            inside, i = t[m.end():j], j + len(end)
            out.append(getattr(self, env)(inside, bool(star)))
        return "\n".join(out)

    def itemize(self, t, _=False):
        items = "".join(f"<li>{self.blocks(x)}</li>" for x in re.split(r"\\item\b", t)[1:])
        return f"<ul>{items}</ul>"

    def enumerate(self, t, _=False):
        return self.itemize(t).replace("<ul>", "<ol>", 1)[:-5] + "</ol>"

    def quote(self, t, _=False):
        return f"<blockquote><p>{self.words(t)}</p></blockquote>"

    def lstlisting(self, t, _=False):
        shell = t.startswith("[language=bash")
        t = re.sub(r"^\[.*?\]", "", t)
        return f'<pre class="code" data-lang="{"sh" if shell else "sangam"}" tabindex="0" aria-label="{"Commands" if shell else "Sangam program"}"><code>{esc(t.strip(chr(10)))}</code></pre>'

    def equation(self, t, _=False):
        label = re.search(r"\\label\{(.+?)\}", t)
        n = self.labels[label.group(1)] if label else str(max([int(v) for k, v in self.labels.items() if k.startswith("eq:")] + [0]) + 1)
        name = f' id="{self.anchor(label.group(1))}"' if label else ""
        said = re.sub(r"\s+", " ", self.inline(t, True)).strip()
        return f'<p class="eq"{name}>{said} <span class="n">({n})</span></p>'

    def figure(self, t, wide):
        self.nfig += 1
        n = self.nfig
        cap = self.words(group(t, t.index("\\caption") + 8)[0])
        label = re.search(r"\\label\{(.+?)\}", t).group(1)
        if wide:
            self.wide.add(n)
        return f'<figure id="{self.anchor(label)}" class="{"wide" if wide else ""}">{{{{figure {n} {label[4:]}}}}}<figcaption><b>Fig. {n}.</b> {cap}</figcaption></figure>'

    def table(self, t, wide):
        cap = self.words(group(t, t.index("\\caption") + 8)[0])
        label = re.search(r"\\label\{(.+?)\}", t).group(1)
        m = re.search(r"\\begin\{(tabularx?)\}", t)
        i = m.end()
        if m.group(1) == "tabularx":
            _, i = group(t, i)
        _, i = group(t, i)  # the columns' shapes
        j = t.index(f"\\end{{{m.group(1)}}}")
        note = self.words(t[j + len(m.group(1)) + 6:].split("\\end{table")[0])
        head, rows, body = [], [], re.split(r"\\\\(?:\[.*?\])?", t[i:j].replace("\\\\\\addlinespace", "\\\\ \\addlinespace"))
        into, seen = head, 0
        for r in body:
            if "\\midrule" in r and into is head:
                into = rows
            cells = []
            for c in re.split(r"(?<!\\)&", re.sub(r"\\(?:top|mid|bottom)rule|\\cmidrule(?:\(.*?\))?\{.*?\}|\\addlinespace(?:\[.*?\])?", "", r)):
                c = c.strip()
                wide_cell = re.match(r"\\multicolumn\{(\d+)\}", c)
                if wide_cell:
                    k = wide_cell.end()
                    _, k = group(c, k)
                    c, _ = group(c, k)
                    cells.append((self.words(c), int(wide_cell.group(1))))
                else:
                    cells.append((self.words(c), 1))
            if any(c for c, _ in cells):
                into.append(cells)
        cell = lambda tag, c, n, more="": f'<{tag}{more}{f" colspan={chr(34)}{n}{chr(34)}" if n > 1 else ""}>{c}</{tag}>'
        hs = "".join("<tr>" + "".join(cell("th", c, n, ' scope="col"') if c else cell("td", c, n) for c, n in r) + "</tr>" for r in head)
        rs = "".join("<tr>" + "".join(cell("th", c, n, ' scope="row"') if k == 0 and c else cell("td", c, n) for k, (c, n) in enumerate(r)) + "</tr>" for r in rows)
        after = f'<p class="cond">{note}</p>' if note else ""
        return f'<div class="tab" id="{self.anchor(label)}"><p class="cap"><b>Table {self.labels[label]}.</b> {cap}</p><div class="scroll" tabindex="0" role="group" aria-label="Table {self.labels[label]}"><table><thead>{hs}</thead><tbody>{rs}</tbody></table></div>{after}</div>'

    # ---- references ----
    def bibliography(self, t):
        t = re.sub(r"(?m)^%.*", "", t)
        short = dict(re.findall(r"@string\{(\w+) = \{(.*?)\}\}", t))
        out = {}
        for m in re.finditer(r"@(\w+)\{(\w+),", t):
            if m.group(1) == "string":
                continue
            e, i = {"kind": m.group(1)}, m.end()
            while True:
                k = re.compile(r"\s*(\w+)\s*=\s*").match(t, i)
                if not k:
                    break
                if t[k.end()] == "{":
                    v, i = group(t, k.end())
                else:
                    w = re.compile(r"\w+").match(t, k.end())
                    v, i = short.get(w.group(), w.group()), w.end()
                e[k.group(1)] = v
                if t[i:i + 1] == ",":
                    i += 1
            out[m.group(2)] = e
        return out

    def references(self):
        out = []
        for i, k in enumerate(self.cited):
            e = self.refs[k]
            names = [self.words(a) for a in e.get("author", "").split(" and ") if a]
            who = ", ".join(names[:-1]) + (" and " if len(names) > 1 else "") + names[-1] if names else ""
            if len(names) > 6:
                who = f"{names[0]} et al."
            where = self.words(e.get("journal") or e.get("booktitle") or e.get("howpublished") or "")
            for key, word in (("volume", "vol. "), ("number", "no. "), ("pages", "pp. ")):
                if key in e:
                    where += f", {word}{self.words(e[key])}"
            link = f"https://doi.org/{e['doi']}" if "doi" in e else e.get("url") or (f"https://arxiv.org/abs/{m.group(1)}" if (m := re.search(r"arXiv:([\d.]+)", e.get("howpublished", ""))) else "")
            title = self.words(e["title"])
            title = f'<a href="{html.escape(link)}">{title}</a>' if link else title
            out.append(f'<li id="ref-{i + 1}">{who + ", " if who else ""}“{title},” {where + ", " if where else ""}{e.get("year", "")}.</li>')
        return f'<ol class="refs">{"".join(out)}</ol>'


def cut_figures(pdf, folder, spanning):
    """Cuts each figure out of the PDF as an SVG: what stands between a caption and the text above it. {number: (file, width, height)}.
    `spanning` are the numbers of those that go over both columns."""
    if not (shutil.which("pdftohtml") and shutil.which("pdftocairo")):
        return {}
    os.makedirs(folder, exist_ok=True)
    x = subprocess.run(["pdftohtml", "-xml", "-i", "-stdout", pdf], capture_output=True, text=True).stdout
    fonts = {i: (int(s), fam) for i, s, fam in re.findall(r'<fontspec id="(\d+)" size="(-?\d+)" family="([^"]*)"', x)}
    out = {}
    for page in re.finditer(r'<page number="(\d+)"[^>]*height="(\d+)" width="(\d+)">(.*?)</page>', x, re.S):
        number, _, width, inside = int(page.group(1)), *map(int, page.group(2, 3)), page.group(4)
        lines = [(int(a), int(b), int(c), int(d), fonts[f], re.sub("<.*?>", "", s)) for a, b, c, d, f, s in re.findall(r'<text top="(-?\d+)" left="(-?\d+)" width="(-?\d+)" height="(-?\d+)" font="(\d+)">(.*?)</text>', inside)]
        text = [l for l in lines if "Termes" in l[4][1] and l[4][0] >= 11 and l[2] > 40]
        captions = [(int(m.group(1)), l) for l in lines if (m := re.match(r"Fig\. (\d+)\. ", l[5])) and "Termes" in l[4][1]]
        for n, (top, left, w, _, _, _) in captions:
            mid = width / 2
            wide = n in spanning
            x0, x1 = (60, width - 60) if wide else (60, mid - 4) if left < mid else (mid + 4, width - 60)
            above = [l[0] + l[3] for l in text if l[0] + l[3] <= top and l[1] < x1 - 8 and l[1] + l[2] > x0 + 8]
            y0 = max([58] + above) + 3
            if top - y0 < 60:
                continue
            k = 72 / 108  # pdftohtml counts 108 to the inch, a PDF 72
            name = f"fig-{n}.svg"
            box = [str(int(v * k)) for v in (x0, y0, x1 - x0, top - y0 - 2)]
            r = subprocess.run(["pdftocairo", "-svg", "-f", str(number), "-l", str(number), "-x", box[0], "-y", box[1], "-W", box[2], "-H", box[3], "-paperw", box[2], "-paperh", box[3], pdf, os.path.join(folder, name)], capture_output=True, text=True)
            if r.returncode == 0:
                out[n] = (name, int(box[2]), int(box[3]))
    return out

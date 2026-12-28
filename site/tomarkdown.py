"""Turns the main part of a finished page into Markdown, for readers that want the words and not the design.

Everything a visitor can read is kept: text, links (made absolute), code, and the table behind every chart. What only
draws or steers a chart is left out, and so is anything marked `data-page-only`.
"""
import re
from html.parser import HTMLParser
from urllib.parse import urljoin

VOID = {"br", "img", "input", "hr", "meta", "link", "source", "wbr", "col"}
DROP_TAGS = {"script", "style", "svg", "canvas", "button", "noscript", "input", "label", "math"}
DROP_CLASSES = {"controls", "plot", "xaxis", "ask", "jobhead", "labels", "anchor", "foot", "rows", "no"}
KEEP_NO = {"details"}  # class "no" on these means "refused", not "leave out"


class Node:
    def __init__(self, tag, attrs=None):
        self.tag, self.a, self.kids = tag, dict(attrs or []), []


class Tree(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.root = Node("root")
        self.at = [self.root]

    def handle_starttag(self, tag, attrs):
        n = Node(tag, attrs)
        self.at[-1].kids.append(n)
        if tag not in VOID:
            self.at.append(n)

    def handle_startendtag(self, tag, attrs):
        self.at[-1].kids.append(Node(tag, attrs))
        # an SVG shape or a void element: nothing inside

    def handle_endtag(self, tag):
        for i in range(len(self.at) - 1, 0, -1):
            if self.at[i].tag == tag:
                del self.at[i:]
                return

    def handle_data(self, data):
        self.at[-1].kids.append(data)


def dropped(n):
    c = set(n.a.get("class", "").split()) & DROP_CLASSES
    if n.tag in KEEP_NO:
        c.discard("no")
    return n.tag in DROP_TAGS or bool(c) or "hidden" in n.a or n.a.get("aria-hidden") == "true" or "data-page-only" in n.a


def raw(n):
    return n if isinstance(n, str) else "".join(raw(k) for k in n.kids)


def ticks(t):
    t = re.sub(r"\s+", " ", t)
    return f"`` {t} ``" if "`" in t else f"`{t}`" if t.strip() else ""


class Writer:
    def __init__(self, address):
        self.address = address

    # ---- text inside a block ----
    def inline(self, n):
        if isinstance(n, str):
            return re.sub(r"\s+", " ", n)
        if dropped(n):
            if n.tag == "math":
                return n.a.get("alttext", "")
            return ""
        if n.tag == "code":
            return ticks(raw(n))
        inside = "".join(self.inline(k) for k in n.kids)
        if n.tag == "br":
            return " "
        if n.tag == "img":
            return f"![{n.a['alt']}]({urljoin(self.address, n.a['src'])})" if n.a.get("alt") else ""
        if n.tag == "a" and n.a.get("href") and inside.strip():
            return f"[{inside.strip()}]({urljoin(self.address, n.a['href'])})"
        for tags, mark in ((("b", "strong"), "**"), (("em", "i"), "*")):
            if n.tag in tags and inside.strip():
                a, b = inside[:len(inside) - len(inside.lstrip())], inside[len(inside.rstrip()):]
                return f"{a}{mark}{inside.strip()}{mark}{b}"
        if n.tag in ("sup", "sub") and inside.strip() and not inside.startswith("["):
            return ("^" if n.tag == "sup" else "_") + inside.strip()
        if n.tag in ("span", "small", "p", "div", "td", "th"):
            return f" {inside} " if n.a.get("class") in ("who", "v", "v loop", "v run") or n.tag in ("p", "small", "div") else inside
        return inside

    def line(self, *kids):
        t = re.sub(r"\s+", " ", "".join(self.inline(k) for k in kids)).strip()
        return re.sub(r" ([.,;:])(?=\s|$)", r"\1", t)

    # ---- blocks ----
    def blocks(self, n, out):
        loose = []

        def flush():
            t = self.line(*loose)
            loose.clear()
            if t:
                out.append(t)
        for k in n.kids:
            if isinstance(k, str) or k.tag in ("a", "b", "strong", "em", "i", "code", "span", "small", "time", "br", "sup", "sub", "img", "abbr", "math"):
                loose.append(k)
                continue
            if dropped(k):
                continue
            flush()
            self.block(k, out)
        flush()

    def block(self, n, out):
        t = n.tag
        if t in ("h1", "h2", "h3", "h4", "h5"):
            said = self.line(*n.kids)
            if said:
                out.append("#" * int(t[1]) + " " + said)
        elif t in ("p", "figcaption") and not any(not isinstance(k, str) and k.tag in ("p", "h3", "h4") for k in n.kids):
            said = self.line(*n.kids)
            if said:
                out.append(said)
        elif t == "pre":
            c = raw(n).strip("\n")
            lang = n.a.get("data-lang") or {"code": "sangam", "out": "text"}.get(n.a.get("class", "").split(" ")[0], "")
            wall = "````" if "```" in c else "```"
            out.append(f"{wall}{lang}\n{c}\n{wall}")
        elif t in ("ul", "ol"):
            out.append(self.items(n, t == "ol" and "course" not in n.a.get("class", "")))
        elif t == "dl":
            out.append(self.terms(n))
        elif t == "table":
            out.append(self.table(n))
        elif t == "blockquote":
            inner = []
            self.blocks(n, inner)
            out.append("\n>\n".join("\n".join("> " + l for l in b.split("\n")) for b in inner))
        elif t == "summary":
            said = self.line(*n.kids)
            if said:
                out.append(said if said.startswith("`") else f"**{said}**")
        else:
            self.blocks(n, out)

    def items(self, n, numbered):
        out, i = [], 0
        for li in (k for k in n.kids if not isinstance(k, str) and k.tag == "li" and not dropped(k)):
            inner = []
            self.blocks(li, inner)
            if not inner:
                continue
            i += 1
            lead = f"{i}. " if numbered else "- "
            inner = [re.sub(r"^#+ (.*)$", r"**\1**", b) if b.startswith("#") else b for b in inner]
            text = "\n\n".join(inner)
            out.append(lead + text.replace("\n", "\n" + " " * len(lead)).replace("\n" + " " * len(lead) + "\n", "\n\n"))
        return ("\n\n" if any("\n\n" in x for x in out) else "\n").join(out)

    def terms(self, n):
        out, term = [], ""
        def walk(x):
            nonlocal term
            for k in x.kids:
                if isinstance(k, str) or dropped(k):
                    continue
                if k.tag == "dt":
                    term = self.line(*k.kids)
                elif k.tag == "dd":
                    out.append(f"- **{term}**: {self.line(*k.kids)}" if "`" not in term else f"- {term}: {self.line(*k.kids)}")
                else:
                    walk(k)
        walk(n)
        return "\n".join(out)

    def table(self, n):
        rows, title = [], ""
        def walk(x):
            nonlocal title
            for k in x.kids:
                if isinstance(k, str) or dropped(k):
                    continue
                if k.tag == "caption":
                    title = self.line(*k.kids)
                elif k.tag == "tr":
                    cells = []
                    for c in k.kids:
                        if not isinstance(c, str) and c.tag in ("td", "th"):
                            cells += [self.line(*c.kids).replace("|", "\\|")] + [""] * (int(c.a.get("colspan", 1)) - 1)
                    rows.append(cells)
                else:
                    walk(k)
        walk(n)
        wide = max(map(len, rows))
        rows = [r + [""] * (wide - len(r)) for r in rows]
        text = "\n".join("| " + " | ".join(r) + " |" for r in [rows[0], ["---"] * wide, *rows[1:]])
        return f"**{title}**\n\n{text}" if title else text


def convert(page, address):
    """`page` is HTML; links in it are read as standing at `address`."""
    t = Tree()
    t.feed(page)
    out = []
    Writer(address).blocks(t.root, out)
    return "\n\n".join(b for b in out if b.strip()).strip() + "\n"

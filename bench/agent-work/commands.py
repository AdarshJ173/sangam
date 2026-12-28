#!/usr/bin/env python3
"""Counts which tools and shell programs coding agents used in saved previews of nvidia/Open-SWE-Traces.

    python3 commands.py PREVIEW.json...

Each file is one answer of the Hugging Face dataset viewer for one row, with its table escapes. The viewer
cuts a row at about 66,000 characters, so long runs lose their last steps; the count of cut runs is printed.
"""
import collections, json, re, sys

tools, progs, first, runs, cut, calls, inline = (collections.Counter(), collections.Counter(), collections.Counter(), 0, 0, 0, [])
KEYWORDS = {"for", "do", "done", "if", "then", "else", "fi", "while", "{", "}", "(", ")", "[", "!", "time", "in", "export", "set"}


def programs(cmd):
    """The programs of a command line, one per pipeline stage. Quoted text and here-documents are dropped first."""
    cmd = re.sub(r"<<-?\s*['\"]?(\w+)['\"]?.*?\n\1\b", " ", cmd, flags=re.S)
    cmd = re.sub(r"\\.", "_", cmd)
    cmd = re.sub(r"'[^']*'|\"[^\"]*\"", " _ ", cmd, flags=re.S)
    for part in re.split(r"\|\||&&|[|;\n]|(?<![>&])&(?![>&\d])", cmd):
        w = part.split()
        while w and (w[0] in KEYWORDS or re.match(r"\w+=", w[0])):
            w.pop(0)
        if w and re.match(r"[\w./-]+$", w[0]) and not w[0].startswith(("#", "-")) and w[0] != "_":
            yield w[0].rsplit("/", 1)[-1]


for p in sys.argv[1:]:
    t = json.load(open(p))[0]["text"]
    cut += "output was truncated" in t
    t = t[t.index("### Rows"):]
    runs += t.count('[{"role":"system"') or 1
    t = re.sub(r"\\([_|#*<>~`\[\]])", r"\1", t)  # the viewer's Markdown escapes
    for m in re.finditer(r'\{"function":\{"arguments":("(?:[^"\\]|\\.)*"),"name":"(\w+)"\}', t):
        calls += 1
        name = m[2].lower()
        tools[name] += 1
        if name != "bash":
            continue
        try:
            cmd = json.loads(json.loads(m[1], strict=False), strict=False)["command"]
        except (ValueError, KeyError):
            tools["(unreadable)"] += 1
            continue
        ps = list(programs(cmd))
        progs.update(set(ps))
        first.update(ps[:1])
        if re.search(r"python3?\s+(-c|-\s|<<|-$)", cmd):
            inline.append(cmd)

print(f"{runs} runs ({cut} cut short), {calls} tool calls\n\ntools")
for k, n in tools.most_common(12):
    print(f"  {n:4} {100 * n / calls:5.1f}%  {k}")
shell = tools["bash"]
print(f"\nprograms, by share of the {shell} shell calls that use them")
for k, n in progs.most_common(22):
    print(f"  {n:4} {100 * n / shell:5.1f}%  {k}")
data = [c for c in inline if re.search(r"json\.load|csv\.|read_csv|Counter|groupby|splitlines", c)]
print(f"\ninline Python: {len(inline)} calls, of which {len(data)} read or count data")

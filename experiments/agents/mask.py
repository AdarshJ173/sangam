"""mask.py FILE...: takes other people's names and mail addresses out of transcripts, in place.

The data the agents read is public, but there's no need to repeat who is in it. transcript.py does the same to
every transcript it writes. A name is what stands before an address or after `Author:`, `Signed-off-by:` and the like, or in a
CVE record's credits; a name found once in a file is masked wherever that file repeats it."""
import re, sys
WHO = r"(?:Author|Commit|Committer|From|To|Cc|CC|[A-Z][a-z]+(?:-[a-zA-Z]+)*-(?:by|to|By|To))"
ADDR = re.compile(r"[\w.+%=!#&*/?~\x80-\U0010ffff-]*[\w+%\x80-\U0010ffff]@[\w-]+(?:\.[\w-]+)+|(?<=<)[^<>\s@]+@[^<>\s]*(?=>)")
BEFORE = re.compile(r"((?:^|[|:\"'&,(\[]|\\t|\\n|\b(?:by|to|from)\b)[ \t]*)([^|:\"'<>\n&,()\[\]=]{2,70}?)([ \t]*(?:\\?\"|')?[ \t]*<?\[address\])", re.M)
AFTER = re.compile(r"(^|\\n|[|\"' ])((?:    )?" + WHO + r":[ \t]+)(?!\[)([^<>\n|\"'\\:(){}=*$%^]{3,60})(?=\s*(?:<|$|\\n|\||\"))", re.M)
CREDIT = re.compile(r"(\"credits\":\s*)\[.*?\](?=\s*[,}])", re.S)
# What is left: `Name <name at host>`, two names before one address, and addresses hidden in other ways.
HID = r"[\w-]+(?:\.[\w-]+){2,}|[\w.+\- ]+ (?:at|\(\)) [\w.\-! ]+|[\w.+-]+ [\w-]+ com|at [\w.-]+|\(address hidden\)|\[address\](?:, \[address\])*"
LOOSE = re.compile(r"((?:^|[|\"])[ \t]*(?:" + WHO + r":[ \t]+)?)([^|<>\n\"'(){}=;]{3,70}?)([ \t]*<)(?:" + HID + r")(?=>)", re.M)
CELL = re.compile(r"(?<=<\[address\]> \| )\S*\.\S*(?= \|)|(?<=\| )(?:[\w.+-]+ (?:at|\(\)) [\w.-]+(?: ! \w+)?|\(address hidden\))(?= \|)")
# `sangam look` shows examples of a CVE record's credits; `ps` shows how the harness starts a shell.
SEEN = re.compile(r"^([ \t]+(?:value|reporter)[ \t]+str[ \t]+(?:in [\d.]+%, )?)\".*$", re.M)
SHELL = re.compile(r"^(\S+ +\d+ .*?/bin/bash -c ).*shell-snapshots.*$", re.M)
isname = lambda s: len(s) > 5 and re.fullmatch(r"\S+(?: \S+){1,4}", s) and any(c.isupper() for c in s) and not re.search(r"[{}$*\\;/]|\d\d", s)
def mask(t):
    t = CREDIT.sub(r'\1["[names]"]', t)
    t = SHELL.sub(r"\1[the harness's own command]", SEEN.sub(r"\1[examples]", t))
    t = ADDR.sub("[address]", t)
    names = {m[2].strip() for m in BEFORE.finditer(t)} | {m[3].strip() for m in AFTER.finditer(t)}
    t = BEFORE.sub(lambda m: m[1] + ("[name]" if re.search(r"\w", m[2]) else m[2]) + m[3], t)
    t = AFTER.sub(lambda m: m[1] + m[2] + ("[name]" if isname(m[3].strip()) else m[3]), t)
    t = LOOSE.sub(lambda m: m[1] + "[name]" + m[3] + "[address]", CELL.sub("[address]", t))
    for n in sorted(filter(isname, names), key=len, reverse=True): t = t.replace(n, "[name]")
    return t
if __name__ == "__main__":
    for f in sys.argv[1:]:
        a = open(f, encoding="utf-8", errors="surrogateescape", newline="").read(); b = mask(a)
        if a != b: open(f, "w", encoding="utf-8", errors="surrogateescape", newline="").write(b); print(f, a.count("[address]"), "->", b.count("[name]"), "names")

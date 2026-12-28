# Run F-python-2

**Given to the agent**

Work only inside /tmp/agents/r3-F-python-2. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

Do the three data tasks in TASKS.md there by writing programs in Python, with its standard library only. Run programs only as /tmp/agents/r3-F-python-2/bin/python3, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed by a Python program, with its output saved where the task says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which tasks you finished, and anything you're unsure of.

## Turn 1 (12:17:24 UTC)

**Bash**

~~~
cd /tmp/agents/r3-F-python-2 && cat TASKS.md && ls -laR . | head -50
~~~

Result:

~~~
data/linux is the source tree of the Linux kernel, without its symbolic links. "Top directory" means the first part of a file's path below data/linux, like `drivers`; files directly in data/linux don't count.

1. In all .c files, count the lines that start with `EXPORT_SYMBOL(` and those that start with `EXPORT_SYMBOL_GPL(`, per top directory. Print the 10 directories with the most of both together as `DIR PLAIN GPL`, ties by name, then `total PLAIN GPL` over all directories. Save the output as out/1.txt.
2. In all .c and .h files, count per top directory the files, the lines, and the lines that contain TODO or FIXME (in capitals; a line with both counts once). Print the 10 directories with the most such lines as `DIR FILES LINES HITS`, ties by name. Save the output as out/2.txt.
3. In all .c and .h files, take the first line that contains `SPDX-License-Identifier:`. The licence is the text after it on that line, up to `*/` if there is one, with white space at both ends removed. Print the 10 most frequent licences as `COUNT LICENCE`, ties by licence, then `none N` for the number of files with no such line. Save the output as out/3.txt.
.:
total 20
drwxr-xr-x  4 root root 4096 Dec 28 12:15 .
drwxr-xr-x 47 root root 4096 Dec 28 12:15 ..
-rw-r--r--  1 root root 1154 Dec 28 12:15 TASKS.md
drwxr-xr-x  2 root root 4096 Dec 28 12:15 bin
lrwxrwxrwx  1 root root    8 Dec 28 12:15 data -> /tmp/big
drwxr-xr-x  2 root root 4096 Dec 28 12:15 out

./bin:
total 16
drwxr-xr-x 2 root root 4096 Dec 28 12:15 .
drwxr-xr-x 4 root root 4096 Dec 28 12:15 ..
-rw-r--r-- 1 root root   68 Dec 28 12:15 env
-rwxr-xr-x 1 root root  852 Dec 28 12:15 logged
lrwxrwxrwx 1 root root    6 Dec 28 12:15 python3 -> logged

./out:
total 8
drwxr-xr-x 2 root root 4096 Dec 28 12:15 .
drwxr-xr-x 4 root root 4096 Dec 28 12:15 ..
~~~

## Turn 2 (12:17:39 UTC)

**Bash**

~~~
cd /tmp/agents/r3-F-python-2 && cat > tasks.py <<'E'
import os
from collections import Counter, defaultdict
from multiprocessing import Pool

ROOT = b"data/linux"

def scan(p):
    with open(p, "rb") as f:
        b = f.read()
    n = b.count(b"\n") + (b != b"" and not b.endswith(b"\n"))
    plain = gpl = 0
    if p.endswith(b".c") and b"EXPORT_SYMBOL" in b:
        s = b"\n" + b
        plain = s.count(b"\nEXPORT_SYMBOL(")
        gpl = s.count(b"\nEXPORT_SYMBOL_GPL(")
    hits = 0
    if b"TODO" in b or b"FIXME" in b:
        hits = sum(b"TODO" in l or b"FIXME" in l for l in b.split(b"\n"))
    lic = None
    tag = b"SPDX-License-Identifier:"
    i = b.find(tag)
    if i >= 0:
        lic = b[i + len(tag):].split(b"\n", 1)[0].split(b"*/", 1)[0].strip()
    rel = p[len(ROOT) + 1:]
    top = rel.split(b"/", 1)[0].decode() if b"/" in rel else None
    return top, p.endswith(b".c"), plain, gpl, n, hits, lic

def save(name, lines):
    text = "\n".join(lines) + "\n"
    with open("out/" + name, "w", encoding="utf-8", errors="surrogateescape") as f:
        f.write(text)
    print(name, text, sep="\n")

if __name__ == "__main__":
    paths = [os.path.join(d, f) for d, _, fs in os.walk(ROOT) for f in fs if f.endswith((b".c", b".h"))]
    with Pool() as pool:
        res = pool.map(scan, paths, chunksize=200)
    ex = defaultdict(lambda: [0, 0])
    td = defaultdict(lambda: [0, 0, 0])
    lics, none = Counter(), 0
    for top, isc, plain, gpl, n, hits, lic in res:
        if lic is None:
            none += 1
        else:
            lics[lic] += 1
        if top is None:
            continue
        if isc:
            ex[top][0] += plain
            ex[top][1] += gpl
        t = td[top]
        t[0] += 1; t[1] += n; t[2] += hits
    r = sorted(ex.items(), key=lambda x: (-sum(x[1]), x[0]))[:10]
    save("1.txt", [f"{d} {a} {b}" for d, (a, b) in r]
         + [f"total {sum(v[0] for v in ex.values())} {sum(v[1] for v in ex.values())}"])
    r = sorted(td.items(), key=lambda x: (-x[1][2], x[0]))[:10]
    save("2.txt", [f"{d} {a} {b} {c}" for d, (a, b, c) in r])
    r = sorted(lics.items(), key=lambda x: (-x[1], x[0]))[:10]
    save("3.txt", [f"{c} {l.decode('utf-8', 'surrogateescape')}" for l, c in r] + [f"none {none}"])
    print("files", len(paths), "top-level", sum(x[0] is None for x in res), "empty licence", lics[b""])
E
/tmp/agents/r3-F-python-2/bin/python3 tasks.py; ls -l out
~~~

Result:

~~~
1.txt
drivers 8162 13417
net 2143 1761
arch 1972 1136
sound 626 1561
kernel 618 1178
fs 851 833
lib 876 520
mm 445 230
crypto 42 314
block 129 194
total 16000 21212

2.txt
drivers 34638 27020031 6822
arch 9080 2191892 460
sound 2786 1749246 426
fs 2216 1741789 313
net 1762 1330404 295
tools 5569 1633302 233
include 6812 1511883 159
scripts 120 56041 78
security 273 131384 77
kernel 679 611931 46

3.txt
22604 GPL-2.0
15009 GPL-2.0-only
8397 GPL-2.0-or-later
2861 GPL-2.0+
2563 MIT
1110 GPL-2.0 WITH Linux-syscall-note
674 GPL-2.0 OR BSD-3-Clause
605 (GPL-2.0-only OR BSD-2-Clause)
521 GPL-2.0 OR Linux-OpenIB
398 BSD-3-Clause-Clear
none 7602

files 65549 top-level 0 empty licence 0
total 12
-rw-r--r-- 1 root root 159 Dec 28 12:17 1.txt
-rw-r--r-- 1 root root 227 Dec 28 12:17 2.txt
-rw-r--r-- 1 root root 239 Dec 28 12:17 3.txt
~~~

## Turn 3 (12:17:48 UTC)

**SubagentHandback**

~~~
{
 "message": "All three tasks are finished. One program, /tmp/agents/r3-F-python-2/tasks.py (Python standard library), computed everything and ran cleanly the first time over 65,549 .c/.h files.\nOutput is saved in out/1.txt, out/2.txt and out/3.txt in that folder.\nTotals: 16,000 plain and 21,212 GPL exports; drivers has the most TODO/FIXME lines (6,822); the top licence is GPL-2.0 (22,604 files), and 7,602 files have no licence line.\nMy reading of the tasks: a last line without a newline counts as a line, and licence text is kept exactly as written, so `GPL-2.0` and `GPL-2.0-only` are counted separately.\nI did not cross-check the numbers with a second method."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

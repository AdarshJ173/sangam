"""How much of a test suite's time belongs to tests that a real edit could affect.

    python impact.py REPO COV_DIR JUNIT.xml HUNKS.json      (needs the coverage package)

HUNKS.json: {session: [[file, first old line, old line count, heading], ...]}, read from the diffs the agents printed.
line      tests that ran a changed line or its neighbours: a perfect selector, and a generous one, because a change
          to a line that runs at import counts as affecting nothing
function  tests that ran any line of the changed function, and every test for a change outside functions: pytest-testmon's rule
file      tests that ran any function of the changed file
"""
import ast, collections, glob, json, os, random, re, sqlite3, statistics, sys
import xml.etree.ElementTree as ET

from coverage.numbits import numbits_to_nums

repo, covdir, junit, hunks = sys.argv[1:]
dur = collections.Counter()
for c in ET.parse(junit).getroot().iter("testcase"):
    dur[(c.get("classname").replace(".", "/"), c.get("name"))] += float(c.get("time"))


def key(nodeid):
    """coverage's context (a pytest node id) to junit's (classname, name)"""
    p = nodeid.split("::")
    return (re.sub(r"\.py$", "", p[0]) + "".join("/" + x for x in p[1:-1]), p[-1])


wanted = {h[0] for hs in json.load(open(hunks)).values() for h in hs}
lines = collections.defaultdict(lambda: collections.defaultdict(set))  # file -> line -> test numbers
ids, times = {}, []
for f in glob.glob(covdir + "/cov.*"):  # read the tables directly: the library's own calls take minutes here
    if f.endswith(".log"):
        continue
    db = sqlite3.connect(f)
    num = {}
    for i, c in db.execute("select id, context from context where context != ''"):
        if c not in ids:
            ids[c] = len(times)
            times.append(dur.get(key(c), 0.0))
        num[i] = ids[c]
    files = {i: os.path.relpath(p, repo) for i, p in db.execute("select id, path from file")}
    for fi, ci, bits in db.execute("select file_id, context_id, numbits from line_bits"):
        if ci in num and files[fi] in wanted:
            for ln in numbits_to_nums(bits):
                lines[files[fi]][ln].add(num[ci])
total = sum(times)
print(f"{len(times)} tests ran library code, {total:.0f} s of {sum(dur.values()):.0f} s in {len(dur)} tests")


def functions(rel):
    t = ast.parse(open(os.path.join(repo, rel), encoding="utf-8").read())
    return [(n.lineno, n.end_lineno) for n in ast.walk(t) if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))]


funcs, share = {}, lambda s: 100 * sum(times[i] for i in s) / total
allt, rows, seen = set(range(len(times))), collections.defaultdict(list), {}
for ses, hs in json.load(open(hunks)).items():
    u = {"line": set(), "function": set(), "file": set()}
    for rel, a, n, _ in hs:
        k = (rel, a, n)
        if not os.path.exists(os.path.join(repo, rel)):
            continue
        if k not in seen:
            funcs.setdefault(rel, functions(rel))
            lo, hi = (a + 2, a + n - 3) if n > 6 else (a, a + n)
            L = lines[rel]
            ln = set().union(*(L.get(i, set()) for i in range(lo, hi + 1)))
            inner = [max((f for f in funcs[rel] if f[0] <= i <= f[1]), default=None) for i in range(lo, hi + 1)]
            fn = set(allt) if any(f is None for f in inner[1:-1] or inner) else set()
            for f in set(inner) - {None}:
                fn |= set().union(*(L.get(i, set()) for i in range(f[0] + 1, f[1] + 1)))
            seen[k] = {"line": ln, "function": fn, "file": set().union(*L.values()) if L else set()}
            for r, s in seen[k].items():
                rows[r].append(share(s))
        for r in u:
            u[r] |= seen[k][r]
    print(f"{ses:14} {len(hs):4} changes, all together affect: " + ", ".join(f"{r} {share(s):.1f}%" for r, s in u.items()))
print(f"one change at a time ({len(rows['line'])} different ones), share of suite time affected:")
for r, v in rows.items():
    v.sort()
    print(f"  {r:9} median {statistics.median(v):5.1f}%, mean {statistics.mean(v):5.1f}%, a quarter are over {v[int(.75 * len(v))]:.1f}%")

# Agents ran the whole suite 24 times in 7 sessions, with about 80 changes each: some 23 changes between two runs.
rnd, hs = random.Random(20261228), [json.load(open(hunks))[k] for k in json.load(open(hunks))]
for size in (3, 10, 23):
    got = collections.defaultdict(list)
    for _ in range(40):
        ses = [h for h in rnd.choice(hs) if tuple(h[:3]) in seen]
        # neighbours in the same files, as in real work, not scattered changes
        i = rnd.randrange(max(1, len(ses) - size + 1))
        for r in rows:
            got[r].append(share(set().union(*(seen[tuple(h[:3])][r] for h in ses[i:i + size]))))
    print(f"{size:3} neighbouring changes, mean of 40 draws: " + ", ".join(f"{r} {statistics.mean(v):.0f}%" for r, v in got.items()))

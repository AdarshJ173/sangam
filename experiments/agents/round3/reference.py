"""First method: plain Python. reference.py DATA OUT [E F G]"""
import collections as C, csv, glob, json, os, re, sys
D, O = sys.argv[1] + "/", sys.argv[2] + "/"
def save(n, rows): open(O + n, "w").write("".join(str(r) + "\n" for r in rows))
top = lambda c, n=10: [f"{v} {k}" for k, v in sorted(c.items(), key=lambda x: (-x[1], x[0]))[:n]]
def E():
    vs, y, used, last, rv = C.Counter(), 0, C.defaultdict(set), {}, C.Counter()
    for l in open(D + "crates.jsonl", encoding="utf-8"):
        r = json.loads(l); n = r["name"]; vs[n] += 1; y += r["yanked"]
        for d in r["deps"]:
            if d["kind"] == "normal": used[d.get("package") or d["name"]].add(n)
        last[n] = {d.get("package") or d["name"] for d in r["deps"] if d["kind"] == "normal" and not d["optional"]}
        if r.get("rust_version") is not None: rv[".".join(r["rust_version"].split(".")[:2])] += 1
    save("E1.txt", [f"versions {sum(vs.values())}", f"crates {len(vs)}", f"yanked {y}"] + top(vs))
    save("E2a.txt", top({k: len(v) for k, v in used.items()}))
    save("E2b.txt", top(C.Counter(d for s in last.values() for d in s)))
    save("E3.txt", [f"with {sum(rv.values())}"] + top(rv))
def F():
    ex, t, lic, none = C.defaultdict(lambda: [0, 0]), C.defaultdict(lambda: [0, 0, 0]), C.Counter(), 0
    for d, _, fs in os.walk(D + "linux"):
        q = d[len(D + "linux/"):].split("/")[0]
        for f in fs:
            if f[-2:] not in (".c", ".h"): continue
            b = open(d + "/" + f, "rb").read(); ls = b.split(b"\n"); ls = ls[:-1] if ls[-1] == b"" else ls
            i = next((l for l in ls if b"SPDX-License-Identifier:" in l), None)
            if i is None: none += 1
            else: lic[i.split(b"SPDX-License-Identifier:", 1)[1].split(b"*/")[0].strip().decode()] += 1
            if not q: continue
            if f.endswith(".c"):
                for l in ls: ex[q][0] += l.startswith(b"EXPORT_SYMBOL("); ex[q][1] += l.startswith(b"EXPORT_SYMBOL_GPL(")
            t[q][0] += 1; t[q][1] += len(ls); t[q][2] += sum(b"TODO" in l or b"FIXME" in l for l in ls)
    save("F1.txt", [f"{k} {a} {b}" for k, (a, b) in sorted(ex.items(), key=lambda x: (-sum(x[1]), x[0]))[:10]] + [f"total {sum(a for a, _ in ex.values())} {sum(b for _, b in ex.values())}"])
    save("F2.txt", [f"{k} {a} {b} {c}" for k, (a, b, c) in sorted(t.items(), key=lambda x: (-x[1][2], x[0]))[:10]])
    save("F3.txt", top(lic) + [f"none {none}"])
def G():
    hi, yr, mo, run, best = {}, C.Counter(), C.defaultdict(C.Counter), (None, 0, ""), {}
    for r in csv.DictReader(open(D + "covid.csv", newline="", encoding="utf-8")):
        c, l, v = r["continent"], r["location"], r["total_deaths_per_million"]
        if c:
            if v and (c not in hi or float(v) > float(hi[c][1])): hi[c] = (l, v)
            n = float(r["new_cases"] or 0); yr[r["date"][:4], c] += n
            if r["date"][:4] == "2021": mo[r["date"][:7]][c] += n
        up = float(r["new_deaths_smoothed"] or 0) > 1
        run = (l, run[1] + 1, run[2]) if up and run[0] == l and run[1] else (l, int(up), r["date"])
        if up and run[1] > best.get(l, (0,))[0]: best[l] = (run[1], run[2], r["date"])
    save("G1.txt", [f"{c} {l} {v}" for c, (l, v) in sorted(hi.items())])
    save("G2a.txt", [f"{y} {c} {n:.0f}" for (y, c), n in sorted(yr.items())])
    save("G2b.txt", [m + "".join(f" {c}={100 * n / sum(x.values()):.1f}" for c, n in sorted(x.items())) for m, x in sorted(mo.items())])
    save("G3.txt", [f"{l} {n} {a} {b}" for l, (n, a, b) in sorted(best.items(), key=lambda x: (-x[1][0], x[0]))[:10]])
for f in sys.argv[3:] or "EFG": globals()[f]()

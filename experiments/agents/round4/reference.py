"""First method: plain Python on all cores. reference.py DATA OUT [H I]"""
import collections as C, json, os, re, sys
from multiprocessing import Pool
D, O = sys.argv[1] + "/", sys.argv[2] + "/"
def save(n, rows): open(O + n, "w").write("".join(str(r) + "\n" for r in rows))
top = lambda c, n=10: [f"{v} {k}" for k, v in sorted(c.items(), key=lambda x: (-x[1], x[0]))[:n]]
def cut(path, n, start):
    """n pieces of the file, each beginning where `start` (bytes after a line end) matches."""
    size, at = os.path.getsize(path), [0]
    with open(path, "rb") as f:
        for i in range(1, n):
            f.seek(size * i // n); b = f.read(1 << 22); at.append(f.tell() - len(b) + re.search(rb"\n(?=" + start + rb")", b).end())
    return list(zip(at, at[1:] + [size]))
def h(p):
    out = []
    with open(D + "crates.jsonl", "rb") as f:
        f.seek(p[0])
        while f.tell() < p[1]:
            r = json.loads(f.readline())
            out.append((r["name"], r["pubtime"], r["yanked"], any(d["kind"] == "normal" and (d.get("package") or d["name"]) == "tokio" for d in r["deps"])))
    return out
def H():
    ver, yk, tk, seen, n, first, last, ever, days = C.Counter(), C.Counter(), C.Counter(), C.defaultdict(set), C.Counter(), {}, {}, set(), C.defaultdict(C.Counter)
    with Pool() as pool:
        for part in pool.imap(h, cut(D + "crates.jsonl", 64, b"")):
            for name, t, y, tok in part:
                q = t[:4]; ver[q] += 1; yk[q] += y; seen[q].add(name); n[name] += 1; first[name] = min(first.get(name, t), t)
                last[name] = tok; tk[q] += tok; days[t[:10]][name] += 1
                if tok: ever.add(name)
    save("H1.txt", [f"{q} {ver[q]} {len(seen[q])} {yk[q]}" for q in sorted(ver)])
    new = {k: n[k] for k, t in first.items() if t[:4] == "2026"}; save("H2.txt", [f"new {len(new)}"] + top(new))
    save("H3.txt", [f"{q} {tk[q]} {100 * tk[q] / ver[q]:.1f}" for q in sorted(ver) if tk[q]])
    drop = {k: n[k] for k in ever if not last[k]}; save("H4.txt", [f"kept {len(ever) - len(drop)}", f"dropped {len(drop)}"] + top(drop))
    save("H5.txt", [f"{d} {sum(c.values())} {' '.join(map(str, min(c.items(), key=lambda x: (-x[1], x[0]))))}" for d, c in sorted(days.items(), key=lambda x: (-sum(x[1].values()), x[0]))[:5]])
def g(p):
    with open(D + "gitlog.txt", "rb") as f: f.seek(p[0]); b = f.read(p[1] - p[0])
    out = []
    for c in re.split(rb"(?m)^commit (?=[0-9a-f]{40}$)", b)[1:]:
        head, _, msg = c.partition(b"\n\n"); hd = head.split(b"\n")
        a = next(l for l in hd if l.startswith(b"Author:")); a = a[a.rfind(b"<") + 1:a.rfind(b">")]
        d = next(l for l in hd if l.startswith(b"Date:")).split()[1][:4].decode(); ls = [l.strip() for l in msg.split(b"\n")]
        out.append((d, any(l.startswith(b"Merge:") for l in hd), a.rsplit(b"@", 1)[1].lower().decode("utf-8", "replace") if b"@" in a else None,
            any(re.match(rb"Fixes: [0-9a-f]{8}", l) for l in ls), any(b"stable@vger.kernel.org" in l or b"stable@kernel.org" in l for l in ls), msg.split(b"\n")[0].decode("utf-8", "replace") if d == "2025" else ""))
    return out
def I():
    y, m, fx, dom, sub, k = C.Counter(), C.Counter(), C.Counter(), C.Counter(), C.Counter(), C.Counter()
    with Pool() as pool:
        for part in pool.imap(g, cut(D + "gitlog.txt", 16, rb"commit [0-9a-f]{40}\n")):
            for d, mg, a, f, s, t in part:
                y[d] += 1; m[d] += mg; fx[d] += f; k[f, s] += 1
                if a is not None: dom[a] += 1
                if d == "2025" and not mg and ":" in t: sub[t.split(":")[0].strip().lower()] += 1
    save("I1.txt", [f"{q} {y[q]} {m[q]}" for q in sorted(y)]); save("I2.txt", top(dom))
    save("I3.txt", [f"{q} {fx[q]} {100 * fx[q] / y[q]:.1f}" for q in sorted(y) if "2015" <= q <= "2026"])
    save("I4.txt", [f"both {k[True, True]}", f"fix-only {k[True, False]}", f"stable-only {k[False, True]}"]); save("I5.txt", top(sub))
if __name__ == "__main__":
    for f in sys.argv[3:] or "HI": globals()[f]()

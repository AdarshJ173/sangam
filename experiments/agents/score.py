"""score.py: compares /tmp/agents/r2-* with round2/answers and counts failed program runs."""
import glob, os, re, sys
R = os.path.dirname(os.path.abspath(__file__)) + "/round2/answers/"
norm = lambda p: [l.rstrip() for l in open(p, encoding="utf-8").read().rstrip("\n").split("\n")] if os.path.exists(p) else None
print("run,right,wrong,runs,failed_runs,same_lines_other_order")
for d in sorted(glob.glob("/tmp/agents/r2-*")):
    s, lang, k = os.path.basename(d).split("-")[1:]
    calls = [open(c).read() for c in glob.glob(f"/tmp/agents-log/{os.path.basename(d)}/*.call")]
    if not calls: continue
    ok, bad, order = [], [], []
    for t in "123":
        fs = [f for f in sorted(os.listdir(R)) if f.startswith(s + t)]
        got = [(norm(R + f), norm(f"{d}/out/{f[1:]}")) for f in fs]
        if all(a == b for a, b in got): ok.append(s + t)
        else:
            bad.append(s + t)
            if all(b and sorted(a) == sorted(b) for a, b in got): order.append(s + t)
    print(f"{s}-{lang}-{k},{len(ok)},{'+'.join(bad)},{len(calls)},{sum(not re.search(r'^exit 0,', c, re.M) for c in calls)},{'+'.join(order)}")

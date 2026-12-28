"""score.py N: compares /tmp/agents/rN-* with roundN/answers, counts failed program runs and adds up their seconds.

ANSWERS names another folder of answers (round 5 keeps L5 here with addresses hashed)."""
import glob, os, re, sys
R = os.environ.get("ANSWERS", os.path.dirname(os.path.abspath(__file__)) + f"/round{sys.argv[1]}/answers").rstrip("/") + "/"
norm = lambda p: [l.rstrip() for l in open(p, encoding="utf-8").read().rstrip("\n").split("\n")] if os.path.exists(p) else None
print("run,right,wrong,runs,failed_runs,same_lines_other_order,program_seconds")
for d in sorted(glob.glob(f"/tmp/agents/r{sys.argv[1]}-*")):
    s, lang, k = os.path.basename(d).split("-")[1:]
    calls = [open(c).read() for c in glob.glob(f"/tmp/agents-log/{os.path.basename(d)}/*.call")]
    if not calls: continue
    ok, bad, order = [], [], []
    for t in sorted({f[1] for f in os.listdir(R) if f[0] == s}):
        fs = [f for f in sorted(os.listdir(R)) if f.startswith(s + t)]
        got = [(norm(R + f), norm(f"{d}/out/{f[1:]}")) for f in fs]
        if all(a == b for a, b in got): ok.append(s + t)
        else:
            bad.append(s + t)
            if all(b and sorted(a) == sorted(b) for a, b in got): order.append(s + t)
    print(f"{s}-{lang}-{k},{len(ok)},{'+'.join(bad)},{len(calls)},{sum(not re.search(r'^exit 0,', c, re.M) for c in calls)},{'+'.join(order)},{sum(int(re.search(r', (\d+) ms', c)[1]) for c in calls) / 1000:.1f}")

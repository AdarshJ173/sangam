"""What would remembering save? Reads replay.py's output.   python3 -I saved.py replay.jsonl

A script's share in the replay, times its time in the log, over the wait (model plus tools) of the same sessions.
Scripts stopped by a missing helper (`No module named`) or by the 60 s limit can't be timed: they are counted
as if they saved what the timed ones do.
"""
import json, sys

START = 0.03  # seconds to start Python here, measured; the replay's own clock also holds the storing, which isn't the script's

n = lost = rep = opaque = 0
wait = script = timed = store = lead = proc = 0.0
sec = dict.fromkeys(["imports", "lead", "rest", "load"], 0.0)
for l in open(sys.argv[1]):
    s = json.loads(l)
    wait += s["model"] + s["tools"]
    script += sum(s["log"])
    first = True
    for t, r in zip(s["log"], s["replay"]):
        n += 1
        if "k" not in r or "No module named" in (r["err"] or ""):
            lost += 1
            continue
        timed += t
        rep += r["k"] > 0
        opaque += bool(r.get("cannot"))
        w = START + r["imports"] + r["lead"] + r["rest"]
        for k in sec:
            sec[k] += r.get(k) or 0
        lead += t * r["lead"] / w
        store += t * max(0, r["lead"] - (r["load"] or 0)) / w
        if not first:  # a kept process: no start-up, no imports, no repeated steps
            proc += t * (w - r["rest"] - (r["load"] or 0)) / w
        first = False
up = script / timed / wait * 100
print(f"{n} scripts, {n - lost} timed, {lost} not (a helper is missing, or 60 s passed); {rep} open with repeated steps, {opaque} of those leave something that can't be stored (a connection, a reader)")
print("seconds in the replay: " + ", ".join(f"{k} {v:.1f}" for k, v in sec.items()))
print(f"wait {wait / 3600:.2f} h, in these scripts {script / 3600:.2f} h = {100 * script / wait:.1f}%")
print(f"repeated steps {lead * up:.2f}% of the wait; saved by a store on disk {store * up:.2f}%; by a kept Python process {proc * up:.2f}%")

#!/usr/bin/env python3
"""How long the compiler takes for the guide's example programs. Writes paper/data/compile.json.

    cargo build --release && python3 paper/measure_compile.py
"""
import glob, json, os, re, subprocess, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
REPS = 21
out = {}
for p in sorted(glob.glob(f"{ROOT}/skill/sangam/examples/*.sgm") + glob.glob(f"{ROOT}/experiments/shorter/*.sgm")):
    v = []
    for _ in range(REPS):
        o = subprocess.run([f"{ROOT}/target/release/sangam", "--no-cache", "--time", "run", p], capture_output=True, text=True, cwd=os.path.dirname(p), stdin=subprocess.DEVNULL).stderr
        if m := re.search(r"^compile ([\d.]+) ms", o, re.M):
            v.append(float(m[1]))
    if v:
        out[os.path.relpath(p, ROOT)] = {"ms": v, "characters": len(open(p).read())}
sh = subprocess.getoutput
cpu = next(l.split(":")[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name"))
json.dump({"when": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "compiler": sh(f"git -C {ROOT} log -1 --format=%h -- src Cargo.toml"), "cpu": cpu, "cores": os.cpu_count(), "repeats": REPS, "programs": out}, open(f"{HERE}/data/compile.json", "w"), indent=1)
print(len(out), "programs")

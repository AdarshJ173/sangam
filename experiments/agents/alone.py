"""alone.py N [GLOB]: runs the programs that gave each agent's answers again, one at a time on an idle machine.

Takes, for every answer file, the last logged call that printed it (or, where a program wrote the file
itself, the last call that names it or whose source does), three times each, and keeps the middle time.
Sangam runs without its store of earlier results, which would otherwise answer the second and third time.
Writes run,seconds,calls,answers_found."""
import glob, os, re, shlex, statistics, subprocess, sys, time
REAL = {"sangam": os.environ.get("SANGAM", "/tmp/agents-bin/sangam"), "python3": "/usr/bin/python3", "duckdb": "/usr/local/bin/duckdb"}
os.environ["SANGAM_NO_CACHE"] = "1"
rd = lambda p: open(p, encoding="utf-8", errors="replace").read() if os.path.exists(p) else ""
print("run,seconds,calls,answers_found")
for d in sorted(glob.glob(f"/tmp/agents/r{sys.argv[1]}-{sys.argv[2] if len(sys.argv) > 2 else ''}*")):
    log = sorted(glob.glob(f"/tmp/agents-log/{os.path.basename(d)}/*.call"))
    use, found, files = [], 0, sorted(glob.glob(d + "/out/*.txt") + glob.glob(d + "/out/*.csv"))
    files = [f for f in files if re.fullmatch(r"\d[ab]?\.(txt|csv)", os.path.basename(f))]
    for f in files:
        t, b = rd(f).strip(), os.path.basename(f)
        c = [c for c in log if rd(c[:-5] + ".out").strip() == t] or [c for c in log if b in rd(c) or b in rd(c[:-5] + ".src")]
        if c:
            found += 1
            if c[-1] not in use: use.append(c[-1])
    s = 0
    for c in use:
        a = shlex.split(rd(c).splitlines()[0]) if "\n" in rd(c) else []
        ts = []
        for _ in range(3):
            i = open(c[:-5] + ".src", "rb") if a[0] in ("duckdb",) or "-" in a or len(a) == 1 else subprocess.DEVNULL
            if os.path.exists(c[:-5] + ".src") is False: i = subprocess.DEVNULL
            b = time.time(); subprocess.run([REAL[a[0]], *a[1:]], cwd=d, stdin=i, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); ts.append(time.time() - b)
        s += statistics.median(ts)
    print(f"{os.path.basename(d)[3:]},{s:.2f},{len(use)},{found} of {len(files)}", flush=True)

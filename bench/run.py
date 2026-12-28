#!/usr/bin/env python3
"""Times every job in every language on this machine, and checks that all of them print the same.

    python3 bench/run.py [--jobs errors,csv] [--only sangam,rust] [--reps 5] [--small]

Each contender has a build step (its compiler, timed from an edited source file) and a run step.
"Time to answer" is build + run: what someone waits for after writing or editing the program.
"""
import argparse, hashlib, json, os, platform, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
SGM = f"{ROOT}/target/release/sangam"
PY = os.environ.get("BENCH_PYTHON", "python3")
BLOOD = os.environ.get("BLOOD", "blood")
OUT = tempfile.mkdtemp(prefix="sangam-bench-")

JOBS = {
    "hello": [], "errors": ["log.jsonl"], "csv": ["log.csv"], "access": ["access.log"], "ips": ["access.log"], "grep": ["access.log"],
    "nbody": ["5000000"], "mandel": ["1600"], "matmul": ["700"], "sieve": ["50000000"], "fib": ["40"], "sort": ["5000000"], "collatz": ["3000000"], "memo": ["20000000"],
}
SMALL = {"nbody": ["50000"], "mandel": ["200"], "matmul": ["150"], "sieve": ["500000"], "fib": ["28"], "sort": ["100000"], "collatz": ["50000"], "memo": ["200000"]}
NAMES = {"sangam": "Sangam", "rust": "Rust", "sonic": "Rust, sonic-rs", "c": "C, gcc -O3", "go": "Go", "blood": "Blood", "python": "Python", "numpy": "NumPy", "duckdb": "DuckDB", "polars": "Polars", "node": "Node", "bun": "Bun", "jq": "jq", "awk": "mawk", "rg": "ripgrep", "grep": "GNU grep"}


def contenders(job):
    d = f"{HERE}/jobs/{job}"
    has = lambda f: os.path.exists(f"{d}/{f}")
    v = {"sangam": (None, [SGM, "run", f"{d}/sangam.sgm"], f"{d}/sangam.sgm")}
    rs = f"{HERE}/rust/src/bin/{job}.rs"
    if os.path.exists(rs):
        v["rust"] = (["cargo", "build", "--release", "--quiet", "--manifest-path", f"{HERE}/rust/Cargo.toml", "--bin", job], [f"{HERE}/rust/target/release/{job}"], rs)
    if job == "errors":
        v["sonic"] = (["cargo", "build", "--release", "--quiet", "--manifest-path", f"{HERE}/rust/Cargo.toml", "--bin", "errors_sonic"], [f"{HERE}/rust/target/release/errors_sonic"], rs.replace("errors", "errors_sonic"))
    if has("main.c"):
        v["c"] = (["gcc", "-O3", "-march=native", "-fopenmp", f"{d}/main.c", "-lm", "-o", f"{OUT}/{job}-c"], [f"{OUT}/{job}-c"], None)
    if has("main.go"):
        v["go"] = (["go", "build", "-o", f"{OUT}/{job}-go", f"{d}/main.go"], [f"{OUT}/{job}-go"], f"{d}/main.go")
    if has("main.blood") and shutil.which(BLOOD):
        # Blood builds packages, so each job gets a small one of its own.
        p = f"{OUT}/{job}.pkg"
        os.makedirs(p, exist_ok=True)
        shutil.copy(f"{d}/main.blood", p)
        open(f"{p}/package.blood", "w").write(f'Package {{ name: "{job}", entry: "{job}.main" }}\n')
        v["blood"] = (["sh", "-c", f"cd {p} && {BLOOD} build --release -o {OUT}/{job}-blood"], [f"{OUT}/{job}-blood"], f"{p}/main.blood")
    for n, f, c in [("python", "main.py", [PY, "-I"]), ("numpy", "numpy.py", [PY]), ("duckdb", "duckdb.py", [PY]), ("polars", "polars.py", [PY]), ("node", "main.mjs", ["node"]), ("bun", "main.mjs", ["bun"]),
                    ("jq", "jq.sh", ["sh"]), ("awk", "awk.sh", ["sh"]), ("rg", "rg.sh", ["sh"]), ("grep", "grep.sh", ["sh"])]:
        if has(f):
            v[n] = (None, c + [f"{d}/{f}"], None)
    return v


def timed(cmd, limit):
    t = time.perf_counter()
    try:
        r = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, timeout=limit)
    except subprocess.TimeoutExpired:
        return None, None
    t = time.perf_counter() - t
    if r.returncode:
        sys.exit(f"{' '.join(cmd)} failed:\n{r.stderr.decode()[-2000:]}")
    return t, r.stdout


def build(name, b, src, reps):
    """Each build sees a source file that has just been edited: its last line, a comment, is new."""
    if not b:
        return [0.0]
    ts = []
    old = open(src).read() if src else None
    try:
        for i in range(reps):
            if src:
                open(src, "w").write(old + f"// edit {time.time_ns()}\n")
            ts.append(timed(b, 300)[0])
    finally:
        if src:
            open(src, "w").write(old)
    return ts


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--jobs", default="")
    a.add_argument("--only", default="")
    a.add_argument("--reps", type=int, default=5)
    a.add_argument("--small", action="store_true", help="first 20,000 lines, or a small problem size")
    a.add_argument("--limit", type=float, default=60, help="give up on a run after this many seconds")
    a.add_argument("--save", default="")
    a = a.parse_args()
    data = f"{HERE}/data" + ("/small" if a.small else "")
    if a.small and not os.path.exists(data):
        os.makedirs(data)
        for f in os.listdir(f"{HERE}/data"):
            if os.path.isfile(f"{HERE}/data/{f}"):
                with open(f"{HERE}/data/{f}", "rb") as i, open(f"{data}/{f}", "wb") as o:
                    o.writelines(l for _, l in zip(range(20000), i))
    res = {"when": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "small": a.small, "commit": subprocess.getoutput(f"git -C {ROOT} rev-parse --short HEAD"),
           "cpu": next((l.split(":")[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name")), platform.machine()), "threads": os.cpu_count(), "jobs": {}}
    for job, args in JOBS.items():
        if a.jobs and job not in a.jobs.split(","):
            continue
        args = [f"{data}/{x}" if not x.isdigit() else x for x in (SMALL.get(job, args) if a.small else args)]
        for x in args:
            if x.startswith("/"):
                with open(x, "rb") as f:  # into the page cache
                    while f.read(1 << 24):
                        pass
        want, rows = None, {}
        cs = {n: c for n, c in contenders(job).items() if not a.only or n in a.only.split(",")}
        # Go around the contenders, not five times each in a row, so slow drifts hit all of them alike.
        for n, (b, _, src) in cs.items():
            rows[n] = {"build": build(n, b, src, min(a.reps, 3)), "run": []}
        for i in range(a.reps):
            for n, (_, cmd, _) in cs.items():
                r = rows[n]
                # Slow ones get fewer turns; their spread is small next to the gap.
                if r.get("timeout") or r["run"] and i > 0 and min(r["run"]) > 5 and i >= 2:
                    continue
                t, out = timed(cmd + args, a.limit)
                if t is None:
                    r["timeout"] = a.limit
                    continue
                r["run"].append(t)
                h = "\n".join(l.rstrip() for l in out.decode().strip().splitlines())
                if want is None:
                    want = h
                r["agrees"] = h == want
                if not r["agrees"]:
                    r["output"] = h[:400]
        res["jobs"][job] = {"args": [os.path.basename(x) for x in args], "output": hashlib.sha256(want.encode()).hexdigest()[:16], "rows": rows}
        print(f"\n{job}  ({', '.join(os.path.basename(x) for x in args)})")
        key = lambda r: statistics.median(r["build"]) + (statistics.median(r["run"]) if r["run"] else 1e9)
        for n, r in sorted(rows.items(), key=lambda x: key(x[1])):
            m = statistics.median
            if r["run"]:
                print(f"  {NAMES[n]:16} build {m(r['build'])*1e3:8.1f}  run {m(r['run'])*1e3:9.1f}  answer {key(r)*1e3:9.1f} ms{'' if r['agrees'] else '   DIFFERENT OUTPUT'}", flush=True)
            else:
                print(f"  {NAMES[n]:16} over {a.limit:.0f} s")
    if a.save:
        os.makedirs(os.path.dirname(a.save) or ".", exist_ok=True)
        json.dump(res, open(a.save, "w"), indent=1)
    shutil.rmtree(OUT, ignore_errors=True)


main()

#!/usr/bin/env python3
"""Times every job in every language on this machine, and checks that all of them print the same.

    python3 bench/run.py [--set real|generated] [--jobs crates,covid] [--only sangam,rust] [--reps 5] [--save FILE]

Four things are timed apart, on copies of the programs:

  cold     building a program the compiler hasn't seen, with its standard library and dependencies ready
  rebuild  building again after a real edit of the code (see edits.py), so nothing can be skipped
  run      running the original program. Sangam starts with no saved results and stores them, as it does by default
  answer   rebuild + run of the edited program, after a run of the original: what someone waits for
  load     reading the data into a database first, for the one tool that works on such a copy

There are two edits, one in the part that reads the data and one in the part that prints. Sangam may reuse
saved results in the second, and in `again`, a second run of the same program. Before each edit its store is
emptied and the original runs once. `series` is the original and five edits of the reading part one after
another, where it may also reuse fields that earlier programs left on disk; `kept_mb` is what they left there. No other tool here saves anything between runs, except the database that `load` makes.
For each we keep every sample: wall time, CPU time of all processes, and peak memory of the largest one.
"""
import argparse, hashlib, json, os, platform, random, re, shutil, signal, statistics, subprocess, sys, tempfile, threading, time

from edits import EDITS, edited

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
SGM = os.environ.get("SANGAM", f"{ROOT}/target/release/sangam")  # with SANGAM, say which commit it is in SANGAM_COMMIT
PY = os.environ.get("BENCH_PYTHON", "python3")  # one that has DuckDB, Polars, pandas and NumPy
BLOOD = shutil.which(os.environ.get("BLOOD", "blood")) or os.path.expanduser("~/.blood/bin/blood")
OUT = tempfile.mkdtemp(prefix="sangam-bench-")

REAL = {"crates": ["real/crates.jsonl"], "covid": ["real/covid.csv"], "weblog": ["real/weblog.log"], "tree": ["real/linux"]}
GENERATED = {
    "hello": [], "errors": ["log.jsonl"], "csv": ["log.csv"], "access": ["access.log"], "ips": ["access.log"], "grep": ["access.log"],
    "nbody": ["5000000"], "mandel": ["1600"], "matmul": ["700"], "sieve": ["50000000"], "fib": ["40"], "sort": ["5000000"], "collatz": ["3000000"], "memo": ["20000000"],
}
NAMES = {"sangam": "Sangam", "rust": "Rust", "sonic": "Rust, sonic-rs", "c": "C, gcc -O3", "cc": "C++, g++ -O3", "go": "Go", "blood": "Blood", "blooddev": "Blood, dev build", "python": "Python",
         "numpy": "NumPy", "pandas": "pandas", "duckdb": "DuckDB", "duckpy": "DuckDB from Python", "ducktab": "DuckDB, loaded first", "polars": "Polars", "node": "Node", "bun": "Bun", "jq": "jq", "awk": "mawk", "rg": "ripgrep", "grep": "GNU grep", "gitgrep": "git grep"}
ENV = dict(os.environ, RUSTFLAGS="-C target-cpu=native", CARGO_TARGET_DIR=f"{OUT}/rust-target", GOCACHE=f"{OUT}/gocache", GOAMD64="v3", GOFLAGS="-mod=mod", PYTHONDONTWRITEBYTECODE="1", PATH=f"{os.path.dirname(shutil.which(PY))}:{os.environ['PATH']}")
for k in ("AI_AGENT", "CLAUDECODE"):  # some tools print other things when an agent runs them
    ENV.pop(k, None)
MACHINE = "bench-1"  # our benchmark machine: a cloud virtual machine. Use another name for another one.
SLOW = 3.0  # seconds; slower runs are repeated less, as their spread is small next to the gaps


def execute(cmd, limit=60, env=ENV, cwd=None):
    """Runs a command and measures it: wall and CPU seconds, peak memory in MB, and its output."""
    with tempfile.TemporaryFile() as o, tempfile.TemporaryFile() as e:
        t = time.perf_counter()
        p = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=o, stderr=e, env=env, cwd=cwd, start_new_session=True)
        late = threading.Timer(limit, lambda: os.killpg(p.pid, signal.SIGKILL))
        late.start()
        _, st, ru = os.wait4(p.pid, 0)
        t = time.perf_counter() - t
        late.cancel()
        p.returncode = os.waitstatus_to_exitcode(st)
        o.seek(0)
        e.seek(0)
        out = "\n".join(l.rstrip() for l in o.read().decode(errors="replace").strip().splitlines())
        err = e.read().decode(errors="replace")
    r = {"s": round(t, 6), "cpu": round(ru.ru_utime + ru.ru_stime, 4), "mb": ru.ru_maxrss // 1024}
    if p.returncode:
        r["failed"] = f"over {limit} s" if t >= limit else (err.strip().splitlines() or [f"exit {p.returncode}"])[0][:300]
    return r, out


class Tool:
    """One program in one language: where its copy is, how it is built and run."""
    def __init__(self, job, name, src, run, build=None, clean=None, env=ENV):
        self.job, self.name, self.src, self.run, self.build, self.clean, self.env = job, name, src, run, build, clean, env
        self.text = open(src).read()
        self.load = None  # (command, database): a step that reads the data once, before any question

    def write(self, text):
        # A new time stamp for each edit, for tools that look at nothing else.
        open(self.src, "w").write(text)


def prepare(jobs, only):
    """Everything that isn't timed: copies, dependencies, and caches as they are before a first build."""
    if not only or only & {"rust", "sonic"}:
        shutil.copytree(f"{HERE}/rust", f"{OUT}/rust", ignore=shutil.ignore_patterns("target"))
        subprocess.run(["cargo", "build", "--release", "--quiet", "--locked", "--bin", "hello", "--manifest-path", f"{OUT}/rust/Cargo.toml"], check=True, env=ENV)
        subprocess.run(["cargo", "build", "--release", "--quiet", "--locked", "--manifest-path", f"{OUT}/rust/Cargo.toml"], check=True, env=ENV)
    if not only or "go" in only:
        # Go compiles the packages of its standard library on first use; do that once, for all jobs together.
        pk = sorted({m for j in jobs for f in [f"{HERE}/jobs/{j}/main.go"] if os.path.exists(f) for m in re.findall(r'^(?:import )?\s*"([\w/]+)"$', open(f).read(), re.M)})
        os.makedirs(f"{OUT}/warm")
        open(f"{OUT}/warm/main.go", "w").write("package main\n\nimport (\n" + "".join(f'\t_ "{p}"\n' for p in pk) + ")\n\nfunc main() {}\n")
        subprocess.run(["go", "build", "-o", f"{OUT}/warm/x", f"{OUT}/warm/main.go"], check=True, env=ENV)
        shutil.move(f"{OUT}/gocache", f"{OUT}/gocache.ready")
        shutil.copytree(f"{OUT}/gocache.ready", f"{OUT}/gocache")
    for mode in ("blood", "blooddev"):
        if os.path.exists(BLOOD) and (not only or mode in only):
            d = f"{OUT}/{mode}-warm"
            os.makedirs(d)
            shutil.copy(f"{HERE}/jobs/hello/main.blood", d)
            open(f"{d}/package.blood", "w").write('Package { name: "hello", entry: "hello.main" }\n')
            subprocess.run([BLOOD, "build", "--dev" if mode == "blooddev" else "--release", "-o", "x"], cwd=d, check=True, env=dict(ENV, XDG_CACHE_HOME=f"{OUT}/{mode}-ready"), stdout=subprocess.DEVNULL)


def fresh(src, dst):
    shutil.rmtree(dst, ignore_errors=True)
    shutil.copytree(src, dst, symlinks=True)


def tools(job, only):
    d = f"{HERE}/jobs/{job}"
    out = []

    def copy(name, path, as_name=None):
        w = f"{OUT}/{job}/{name}"
        os.makedirs(w, exist_ok=True)
        return shutil.copy(path, f"{w}/{as_name or os.path.basename(path)}")

    def want(name, path):
        return (not only or name in only) and os.path.exists(path)

    if want("sangam", f"{d}/sangam.sgm"):
        cache = f"{OUT}/{job}/sangam-cache"
        s = copy("sangam", f"{d}/sangam.sgm")
        t = Tool(job, "sangam", s, [SGM, "run", s], env=dict(ENV, XDG_CACHE_HOME=cache))
        t.cache = cache
        out.append(t)
    for name, b in (("rust", job), ("sonic", f"{job}_sonic")):
        if want(name, f"{HERE}/rust/src/bin/{b}.rs"):
            m = ["--manifest-path", f"{OUT}/rust/Cargo.toml"]
            out.append(Tool(job, name, f"{OUT}/rust/src/bin/{b}.rs", [f"{ENV['CARGO_TARGET_DIR']}/release/{b}"], ["cargo", "build", "--release", "--quiet", "--locked", "--offline", *m, "--bin", b],
                            lambda m=m: subprocess.run(["cargo", "clean", "--release", "--quiet", "--offline", *m, "-p", "rivals"], check=True, env=ENV)))
    for name, f, cc in (("c", "main.c", "gcc"), ("cc", "main.cc", "g++")):
        if want(name, f"{d}/{f}"):
            s = copy(name, f"{d}/{f}")
            out.append(Tool(job, name, s, [s + ".out"], [cc, "-O3", "-march=native", "-fopenmp", s, "-lm", "-o", s + ".out"]))
    if want("go", f"{d}/main.go"):
        s = copy("go", f"{d}/main.go")
        out.append(Tool(job, "go", s, [f"{s}.out"], ["go", "build", "-o", f"{s}.out", s], lambda: fresh(f"{OUT}/gocache.ready", f"{OUT}/gocache")))
    for name, flag in (("blood", "--release"), ("blooddev", "--dev")):
        if want(name, f"{d}/main.blood") and os.path.exists(BLOOD):
            s = copy(name, f"{d}/main.blood")
            w = os.path.dirname(s)
            open(f"{w}/package.blood", "w").write(f'Package {{ name: "{job}", entry: "{job}.main" }}\n')
            c = f"{OUT}/{name}-cache"
            out.append(Tool(job, name, s, [f"{w}/x"], ["sh", "-c", f"cd {w} && exec {BLOOD} build {flag} -o x"], lambda c=c, name=name: fresh(f"{OUT}/{name}-ready", c), dict(ENV, XDG_CACHE_HOME=c)))
    for name, f, c in [("python", "main.py", [PY, "-I"]), ("numpy", "numpy.py", [PY]), ("pandas", "pandas.py", [PY]), ("duckpy", "duckdb.py", [PY]), ("polars", "polars.py", [PY]), ("node", "main.mjs", ["node"]), ("bun", "main.mjs", ["bun"]),
                       ("duckdb", "duckdb.sh", ["sh"]), ("ducktab", "duckdb_table.sh", ["sh"]), ("jq", "jq.sh", ["sh"]), ("awk", "awk.sh", ["sh"]), ("rg", "rg.sh", ["sh"]), ("grep", "grep.sh", ["sh"]), ("gitgrep", "gitgrep.sh", ["sh"])]:
        if want(name, f"{d}/{f}"):
            s = copy(name, f"{d}/{f}")
            out.append(Tool(job, name, s, c + [s]))
            if name == "ducktab":
                out[-1].load = (["sh", f"{d}/duckdb_load.sh"], f"{OUT}/{job}/{name}/data.db")
    return out


def quiet(res):
    """Waits until nothing else uses the processor, and notes the time stolen by other virtual machines."""
    def used():
        v = [int(x) for x in open("/proc/stat").readline().split()[1:]]
        return sum(v) - v[3] - v[4], sum(v), v[7]
    for _ in range(60):
        a = used()
        time.sleep(0.5)
        b = used()
        busy = (b[0] - a[0]) / max(1, b[1] - a[1])
        if busy < 0.03:
            break
    res["busy_before"] = round(busy, 3)
    return used


def evict(paths):
    """Takes the input out of the page cache, and nothing else: not the tools themselves."""
    for x in paths:
        for f in [x] if os.path.isfile(x) else (os.path.join(d, f) for d, _, fs in os.walk(x) for f in fs):
            if os.path.isfile(f) and not os.path.islink(f):
                fd = os.open(f, os.O_RDONLY)
                os.posix_fadvise(fd, 0, 0, os.POSIX_FADV_DONTNEED)
                os.close(fd)


def bench(job, args, a, only):
    ts = tools(job, only)
    rows = {t.name: {"cold": [], "rebuild": [], "run": [], "again": [], "loop": [], "report": []} for t in ts}
    answers, disagree = {}, {}
    info = {"args": [os.path.basename(x) for x in args]}
    used = quiet(info)
    before = used()

    def note(t, key, out):
        # The first tool to answer sets the expected output; differences are listed, whoever is right.
        h = hashlib.sha256(out.encode()).hexdigest()[:16]
        who = answers.setdefault(key, {}).setdefault(h, [])
        if t.name not in who:
            who.append(t.name)
        if len(answers[key]) > 1:
            disagree[key] = {k: v for k, v in answers[key].items()}

    def build(t, col):
        if not t.build:
            return None
        r, _ = execute(t.build, 300, t.env)
        if "failed" in r:
            sys.exit(f"{job}, {t.name}: {r['failed']}")
        if col:
            rows[t.name][col].append(r)
        return r

    def slow(t):
        r = rows[t.name]["run"]
        return bool(r) and (r[0]["s"] > SLOW or "failed" in r[0])

    given = {t.name: args for t in ts}
    for t in ts:
        if t.load:
            for _ in range(2):
                if os.path.exists(t.load[1]):
                    os.remove(t.load[1])
                r, _ = execute(t.load[0] + args + [t.load[1]], 300, t.env)
                if "failed" in r:
                    sys.exit(f"{job}, {t.name}: {r['failed']}")
                rows[t.name].setdefault("load", []).append(r | {"stored_mb": os.path.getsize(t.load[1]) // 1000000})
            given[t.name] = [t.load[1]]
    order = list(ts)
    rnd = random.Random(1)
    # Go around the tools in a new order each time, so that slow drifts hit all of them alike.
    for i in range(a.reps):
        rnd.shuffle(order)
        for t in order:
            if i >= 2 and slow(t) or i and rows[t.name]["run"] and "failed" in rows[t.name]["run"][0]:
                continue
            if i < a.builds and t.build:
                t.write(t.text)
                if t.clean:
                    t.clean()
                if os.path.exists(t.run[0]):
                    os.remove(t.run[0])  # Go skips linking when the old program is still right
                build(t, "cold")
            elif t.build and not os.path.exists(t.run[0]):
                build(t, None)  # untimed: cleaning up for another Rust program's first build took this one along
            if t.name == "sangam":
                shutil.rmtree(t.cache, ignore_errors=True)
            r, out = execute(t.run + given[t.name], a.limit, t.env)
            rows[t.name]["run"].append(r)
            if "failed" not in r:
                note(t, "original", out)
                if t.name == "sangam":
                    r, out = execute(t.run + given[t.name], a.limit, t.env)
                    rows[t.name]["again"].append(r)
                    note(t, "original", out)
    for i in range(a.disk):
        # The same run with the input on disk instead of in memory.
        rnd.shuffle(order)
        for t in order:
            if not rows[t.name]["run"] or "failed" in rows[t.name]["run"][0]:
                continue
            if t.name == "sangam":
                shutil.rmtree(t.cache, ignore_errors=True)
            evict(given[t.name])
            r, out = execute(t.run + given[t.name], a.limit, t.env)
            rows[t.name].setdefault("disk", []).append(r)
            if "failed" not in r:
                note(t, "original", out)
    for kind in EDITS[job]:
        for i in range(a.edits):
            rnd.shuffle(order)
            for t in order:
                if i >= 1 and slow(t) or not rows[t.name]["run"] or "failed" in rows[t.name]["run"][0]:
                    continue
                if t.name == "sangam":
                    # As it stands for someone who has run the program once and then edits it.
                    shutil.rmtree(t.cache, ignore_errors=True)
                    t.write(t.text)
                    execute(t.run + given[t.name], a.limit, t.env)
                t.write(edited(job, kind, i, t.text, t.src))
                b = build(t, "rebuild")
                r, out = execute(t.run + given[t.name], a.limit, t.env)
                if "failed" not in r:
                    note(t, f"{kind} {i}", out)
                rows[t.name][kind].append({k: round(r[k] + (b[k] if b else 0), 6) if k != "mb" else r[k] for k in ("s", "cpu", "mb")} | ({"failed": r["failed"]} if "failed" in r else {}))
    for t in ts:
        if t.name == "sangam" and "failed" not in rows[t.name]["run"][0]:
            # A series of edits, one after another, with what each leaves behind for the next.
            shutil.rmtree(t.cache, ignore_errors=True)
            kind = next(iter(EDITS[job]))
            for i in [None, *range(len(EDITS[job][kind][0]))]:
                t.write(t.text if i is None else edited(job, kind, i, t.text, t.src))
                r, _ = execute(t.run + given[t.name], a.limit, t.env)
                rows[t.name].setdefault("series", []).append(r)
        if t.name == "sangam" and os.path.isdir(t.cache):
            info["kept_mb"] = round(sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(t.cache) for f in fs) / 1e6, 1)
    after = used()
    info |= {"stolen": round((after[2] - before[2]) / max(1, after[1] - before[1]), 4), "disagree": disagree, "rows": {k: {c: v for c, v in r.items() if v} for k, r in rows.items()}}
    return info


def med(v):
    v = [x["s"] for x in v if "failed" not in x]
    return statistics.median(v) * 1e3 if v else None


def machine(kind):
    """What every file in bench/results starts with. Builds the compiler, so that its commit is right."""
    sh = subprocess.getoutput
    if "SANGAM" not in os.environ:  # so that the commit we record is the compiler we run
        subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=ROOT, check=True)
    return {"kind": kind, "when": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "commit": sh(f"git -C {ROOT} rev-parse --short HEAD"), "compiler": os.environ.get("SANGAM_COMMIT") or sh(f"git -C {ROOT} log -1 --format=%h -- src Cargo.toml") + ("+" if sh(f"git -C {ROOT} status --short src") else ""),
           "cpu": next((l.split(":")[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name")), platform.machine()), "cores": os.cpu_count(), "memory_mb": os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") >> 20, "kernel": platform.release(), "machine": MACHINE,
           "versions": {"rust": sh("rustc --version"), "gcc": sh("gcc -dumpfullversion"), "go": sh("go version"), "blood": sh(f"{BLOOD} --version"), "python": sh(f"{PY} --version"), "node": sh("node --version"), "bun": sh("bun --version"),
                        "duckdb, polars, numpy, pandas": sh(f"{PY} -c 'import duckdb,polars,numpy,pandas; print(duckdb.__version__, polars.__version__, numpy.__version__, pandas.__version__)'"), "jq": sh("jq --version"),
                        "ripgrep": sh("rg --version | head -1"), "grep": sh("grep --version | head -1"), "git": sh("git --version")}}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--set", default="real,generated")
    p.add_argument("--jobs", default="")
    p.add_argument("--only", default="")
    p.add_argument("--reps", type=int, default=7)
    p.add_argument("--builds", type=int, default=3)
    p.add_argument("--edits", type=int, default=3)
    p.add_argument("--disk", type=int, default=0, help="also this many runs with the input not in memory yet")
    p.add_argument("--limit", type=float, default=60, help="give up on a run after this many seconds")
    p.add_argument("--save", default="")
    a = p.parse_args()
    jobs = {}
    if "real" in a.set:
        jobs |= REAL
    if "generated" in a.set:
        jobs |= GENERATED
    if a.jobs:
        jobs = {j: (REAL | GENERATED)[j] for j in a.jobs.split(",")}
    only = set(a.only.split(",")) - {""}
    res = machine("jobs") | {"jobs": {}}
    try:
        prepare(jobs, only)
        for job, args in jobs.items():
            args = [x if x.isdigit() else f"{HERE}/data/{x}" for x in args]
            for x in args:
                if os.path.isfile(x):  # into the page cache
                    with open(x, "rb") as f:
                        while f.read(1 << 24):
                            pass
                elif os.path.isdir(x):
                    subprocess.getoutput(f"grep -rqF nothing-has-this-text --exclude-dir=.git {x}")
            r = res["jobs"][job] = bench(job, args, a, only)
            r |= {"real": job in REAL, "compiler": res["compiler"], "when": res["when"]}
            print(f"\n{job}  ({', '.join(r['args'])})   {'cold':>8} {'rebuild':>8} {'run':>8} {'loop':>8} {'report':>8} ms")
            f = lambda v: f"{v:8.1f}" if v is not None else "       -"
            for n, w in sorted(r["rows"].items(), key=lambda x: med(x[1].get("loop") or x[1].get("report") or []) or 1e9):
                why = next((x["failed"] for c in w.values() for x in c if "failed" in x), "")
                print(f"  {NAMES[n]:18} {f(med(w.get('cold', [])))} {f(med(w.get('rebuild', [])))} {f(med(w.get('run', [])))} {f(med(w.get('loop', [])))} {f(med(w.get('report', [])))}  {why[:90]}", flush=True)
            if r["disagree"]:
                print("  DIFFERENT ANSWERS", json.dumps(r["disagree"]))
            if a.save:
                os.makedirs(os.path.dirname(os.path.abspath(a.save)), exist_ok=True)
                json.dump(res, open(a.save, "w"), indent=1)
    finally:
        shutil.rmtree(OUT, ignore_errors=True)


if __name__ == "__main__":
    main()

"""Every figure on the site comes through here, read from the files where the results are kept. Nothing is typed by hand.

A pattern that no longer matches its file stops the build, so a page can't go on showing a figure that its source has dropped.
"""
import csv, glob, importlib.util, json, os, re, statistics, subprocess, sys, types

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)


def path(p):
    return os.path.join(ROOT, p)


def text(p):
    with open(path(p), encoding="utf-8") as f:
        return f.read()


def git(*a):
    return subprocess.run(["git", "-C", ROOT, *a], capture_output=True, text=True, check=True).stdout.strip()


def changed(*paths):
    """When the newest commit touched any of these files or folders."""
    return git("log", "-1", "--format=%cI", "--", *paths)


def quote(p, pattern):
    """The groups of a pattern in one of the write-ups."""
    m = re.search(pattern, text(p), re.S)
    if not m:
        sys.exit(f"{p} no longer says: {pattern}")
    return m.group(1) if len(m.groups()) == 1 else m.groups()


# ---- the series of 35 questions ----

def harder():
    """The harder set: its programs, each with its name."""
    spec = importlib.util.spec_from_file_location("harder_questions", path("experiments/harder/questions.py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return {k: [f"# {name}\n{p.strip()}" for name, p, _ in getattr(m, k)(f)] for k, f in (("crates", "crates.jsonl"), ("covid", "covid.csv"))}


def questions():
    """The programs asked, from the script that asks them. It imports duckdb, which isn't needed for this."""
    sys.modules.setdefault("duckdb", types.ModuleType("duckdb"))
    spec = importlib.util.spec_from_file_location("followups_run", path("experiments/followups/run.py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    names = {"crates": "crates.jsonl", "covid": "covid.csv"}
    return {k: [p.strip() for p, _ in getattr(m, k)(f)] for k, f in names.items()}


def in_sql():
    """The same questions as SQL for a table `t`, and names for those that have one: {file: [(name, sql)]} for both sets."""
    questions(), harder()  # they put a stand-in where duckdb would be
    out = []
    for name, where in (("followups_sql", "experiments/followups/run.py"), ("harder_sql", "experiments/harder/questions.py")):
        spec = importlib.util.spec_from_file_location(name, path(where))
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        out.append({k: [(q[0] if len(q) == 3 else "", " ".join(q[-1].split())) for q in getattr(m, k)(f)] for k, f in (("crates", "crates.jsonl"), ("covid", "covid.csv"))})
    return out


# Our names for the contenders of bench/followups.py. DuckDB with its table in memory is the ordinary way and the fastest.
# The chart draws the first four; the table has all.
CONTENDERS = {"sangam": ("sangam", "sangam_each_ms"), "columns": ("duckdb_columns_memory", "duckdb_columns_memory_query_each_ms"), "open": ("duckdb_memory", "duckdb_memory_query_each_ms"),
              "process": ("duckdb_cli", "duckdb_cli_each_ms"), "columns_disk": ("duckdb_columns_open", "duckdb_columns_query_each_ms"), "open_disk": ("duckdb_kept_open", "duckdb_query_each_ms"),
              "raw": ("duckdb_raw", "duckdb_raw_each_ms")}


def race(where, asked, last):
    """A series of questions about each file: totals after each, for every contender. `last` questions give the pace."""
    lines = [json.loads(l) for l in text(where).splitlines() if l.strip()]
    out = {}
    for f in ("crates", "covid"):
        rs = [r for r in lines if r["file"] == f and "duckdb_memory_load_ms" in r]  # older lines had DuckDB on disk only
        rs = [r for r in rs if r["compiler"] == rs[-1]["compiler"]]
        n = len(rs[0]["sangam_each_ms"])
        # Each contender loads for itself, so its load is what its total has beyond its questions.
        def load(r, who):
            name, each = CONTENDERS[who]
            return max(0, r["total_ms"][str(n)][name] - sum(r[each]))
        def total(r, who):
            t, v = load(r, who), []
            for x in r[CONTENDERS[who][1]]:
                t += x
                v.append(t)
            return v
        tools = {k: [round(statistics.median(x), 1) for x in zip(*(total(r, k) for r in rs))] for k in CONTENDERS}
        # Where an open database catches up: read off the medians if it did, and otherwise an estimate from their pace over the
        # `last` questions.
        pace = {k: (v[-1] - v[-1 - last]) / last for k, v in tools.items()}
        def crossing(k):
            a, b = tools["sangam"], tools[k]
            if b[-1] < a[-1]:
                return next(i + 1 for i in range(n) if all(y < x for x, y in zip(a[i:], b[i:])))
            slower = pace["sangam"] - pace[k]
            return n + (b[-1] - a[-1]) / slower if slower > 0 else 0
        meet = {k: crossing(k) for k in ("open", "columns")}
        # The time of a question wherever it came in the row, since most repeats shuffled them.
        own = lambda k: [statistics.median(r[k][r["question_order"].index(j)] for r in rs) for j in range(n)]
        each = lambda k: [statistics.median(x) for x in zip(*(r[k] for r in rs))]
        out[f] = {"tools": tools, "n": n, "runs": len(rs), "bytes": rs[0]["bytes"], "loads": {k: round(statistics.median(load(r, k) for r in rs), 1) for k in tools},
                  "each": each("sangam_each_ms"), "own": own("sangam_each_ms"), "own_columns": own(CONTENDERS["columns"][1]), "open_each": each(CONTENDERS["open"][1]), "ends": {k: sorted(total(r, k)[-1] for r in rs) for k in tools},
                  "kept": min(r["questions_from_kept_fields"] for r in rs), "sangam_disk": statistics.median(r["sangam_disk_mb"] for r in rs), "duckdb_disk": statistics.median(r["duckdb_disk_mb"] for r in rs),
                  "differ": sum(r["answers_that_differ"] for r in rs), "pace": pace, "meet": meet, "questions": asked[f],
                  "in_order": sum(r["question_order"] == list(range(n)) for r in rs),
                  "date": rs[-1]["date"][:10], "compiler": rs[-1]["compiler"]}
    return out


# ---- single jobs against other tools ----

JOBS = {
    "crates": ("936 MB of JSON lines", "Which Rust crates have the most yanked versions?", "crates.io index, every eighth crate"),
    "covid": ("98 MB of CSV, 67 columns", "Which places had the most cases, and their worst day?", "Our World in Data COVID-19 table"),
    "tree": (f"The Linux source, {quote('bench/RESULTS.md', r'in the Linux kernel, ([0-9,]+) files')} files", "How many lines export a symbol, in how many files?", "torvalds/linux"),
    "weblog": ("A 2.4 MB web log", "How many requests by status, and which pages are missing?", "a public access log from May 2015"),
}


def bench():
    names = re.search(r"^NAMES = (\{.*?\})$", text("bench/run.py"), re.S | re.M)
    names = eval(names.group(1), {"__builtins__": {}})
    runs = [json.load(open(p)) for p in glob.glob(path("bench/results/*.json"))]
    runs = sorted((r for r in runs if isinstance(r.get("jobs"), dict)), key=lambda r: r["when"])
    jobs, disk = {}, {}
    good = lambda v: [x["s"] * 1e3 for x in v or [] if "failed" not in x]
    for r in runs:
        for k, j in r["jobs"].items():
            if k not in JOBS or not j.get("real"):
                continue
            if good(j["rows"]["sangam"].get("disk")):  # a run of its own, with the file dropped from memory first
                disk[k] = {t: statistics.median(good(x["disk"])) for t, x in j["rows"].items() if good(x.get("disk"))}
            if not good(j["rows"]["sangam"].get("loop")):
                continue
            rows = []
            for t, x in j["rows"].items():
                run, loop = good(x.get("run")), good(x.get("loop"))
                if not run or not loop:
                    continue
                cpu = [s["cpu"] for s in x["run"] if "failed" not in s]
                mb = [s["mb"] for s in x["run"] if "failed" not in s]
                rows.append({"id": t, "name": names[t], "run": statistics.median(run), "low": min(run), "high": max(run), "loop": statistics.median(loop), "loop_low": min(loop), "loop_high": max(loop), "cpu": statistics.median(cpu), "mb": statistics.median(mb),
                             "report": statistics.median(good(x["report"])) if good(x.get("report")) else None, "build": statistics.median(good(x["rebuild"])) if good(x.get("rebuild")) else 0,
                             "load": statistics.median(good(x["load"])) if good(x.get("load")) else 0, "runs": len(run)})
            s = j["rows"]["sangam"]
            jobs[k] = {"rows": rows, "when": r["when"][:10], "compiler": r["compiler"], "cpu": r["cpu"], "cores": r["cores"], "versions": r["versions"],
                       "again": statistics.median(good(s["again"])) if good(s.get("again")) else None, "series": good(s.get("series"))}
            me = next(x for x in rows if x["id"] == "sangam")
            jobs[k]["me"] = me
            for what in ("loop", "run"):
                rest = [x for x in rows if x["id"] not in ("sangam", "ducktab")]
                b = min(rest, key=lambda x: x[what])
                ends = {"loop": ("loop_low", "loop_high"), "run": ("low", "high")}[what]
                ratio = max(b[what] / me[what], me[what] / b[what])
                # As in bench/RESULTS.md: level if some runs of the two overlap and the medians are within a quarter.
                level = ratio < 1.25 and me[ends[0]] <= b[ends[1]] and b[ends[0]] <= me[ends[1]]
                jobs[k][what] = {"rival": b["name"], "how": "level" if level else "win" if me[what] < b[what] else "loss", "times": ratio, "me": me[what], "other": b[what], "first": (me["run"], b["run"])}
    for k in jobs:
        jobs[k]["disk"] = disk.get(k, {})
    return {k: jobs[k] for k in JOBS if k in jobs}


# ---- many processes at once ----

SWARMS = {"table": "Each asks the 98 MB CSV for the ten highest places by another column", "tree": "Each counts another word in the Linux source"}


def swarms():
    """For each question, how long until the last of n processes had answered. The newest full run counts."""
    runs = sorted((r for r in (json.load(open(p)) for p in glob.glob(path("bench/results/*swarm*.json"))) if r.get("kind") == "swarm"), key=lambda r: r["when"])
    out = {}
    for r in runs:
        seen = {}
        for x in r["rows"]:
            if x["cores"]:  # held to fewer cores: another question
                continue
            s = [y for y in x["samples"] if "failed" not in y]
            if s:
                seen.setdefault(x["job"], {}).setdefault(x["tool"], {})[x["n"]] = {"s": statistics.median(y["total"] for y in s), "cpu": statistics.median(y["cpu"] for y in s), "right": all(y["agrees"] == x["n"] for y in s)}
        for k, tools in seen.items():
            if k in SWARMS:
                out[k] = {"tools": tools, "most": max(n for t in tools.values() for n in t), "when": r["when"][:10], "compiler": r["compiler"], "right": all(y["right"] for t in tools.values() for y in t.values())}
    return {k: out[k] for k in SWARMS if k in out}


# ---- agents ----

ROUNDS = {2: "Small files, up to 14 MB", 3: "Three big files", 4: "7.2 GB and 1.3 GB, five questions in a row", 5: "0.7 to 1.9 GB, five questions in a row"}


def agents():
    out = {}
    for p in sorted(glob.glob(path("experiments/agents/round*/results.csv"))):
        n = int(re.search(r"round(\d+)", p).group(1))
        rows = list(csv.DictReader(open(p)))
        each = max(int(r["right"]) + len((r.get("wrong") or "").split()) for r in rows)
        tools = {}
        for r in rows:
            task, tool, _ = r["run"].rsplit("-", 2)
            t = tools.setdefault(tool, {"seconds": [], "right": 0, "of": 0, "failed": 0, "programs": 0, "turns": []})
            t["seconds"].append((float(r["seconds"]), task))
            t["right"] += int(r["right"])
            t["of"] += each
            t["failed"] += int(r["failed_runs"])
            t["programs"] += int(r["program_runs"])
            t["turns"].append(int(r["turns"]))
        for t in tools.values():
            t["median"] = statistics.median(s for s, _ in t["seconds"])
        out[n] = {"tools": tools, "runs": len(rows), "what": ROUNDS.get(n, "")}
    return out


def by_set(rounds, n, letter, tool):
    return statistics.median(s for s, k in rounds[n]["tools"][tool]["seconds"] if k == letter)


# ---- the log of tries, and the rest ----

def tries():
    rows = [[c.strip() for c in l.strip("|\n").split("|")] for l in text("experiments/speed/README.md").splitlines() if re.match(r"\| \d+ \|", l)]
    return [{"n": r[0], "job": r[1], "try": r[2], "before": r[3], "after": r[4], "kept": r[5] == "yes"} for r in rows]


def lengths():
    return [int(x) for x in quote("experiments/shorter/README.md", r"\| Sum \| (\d+) \| (\d+) \| (\d+) \|")]


def commits():
    out = {}
    for l in git("log", "--reverse", "--format=%h%x09%aI%x09%s").splitlines():
        h, when, s = l.split("\t", 2)
        out[h] = {"hash": h, "when": when, "subject": s}
    return out


def load():
    c = commits()
    P, A, R = "experiments/python/RESULTS.md", "experiments/agent-time/RESULTS.md", "experiments/repeated-steps/RESULTS.md"
    f = types.SimpleNamespace(
        race=race("experiments/followups/results.jsonl", questions(), 15), hard=race("experiments/harder/results.jsonl", harder(), 5), bench=bench(), swarms=swarms(), agents=agents(), tries=tries(), commits=c, ncommits=len(c), head=git("rev-parse", "--short", "HEAD"),
        updated=git("log", "-1", "--format=%cI"), started=next(iter(c.values()))["when"],
        sql=in_sql(), examples=json.load(open(os.path.join(HERE, "data/examples.json"))),
        compiler=json.load(open(os.path.join(HERE, "data/compiler.json"))),
        lengths=dict(zip(("python", "before", "now"), lengths())),
        python=dict(zip(("scripts", "runs"), quote(P, r"([\d,]+) inline Python scripts, in (\d+) whole runs")), fit=quote(P, r"scripts \(([\d.]+%)\) could fit"), wait=quote(P, r"at least 5% in real people's sessions \| ([\d.]+%) and")),
        bigfiles=quote(A, r"\| (\d+) of (\d+) runs; at most"),
        repeated=quote(R, r"\*\*Saved, after bringing the state back\*\* \| \*\*([\d.]+%)\*\* \| \*\*([\d.]+%)\*\*"),
        reader=quote("experiments/001-json-reader/README.md", r"\*\*(90, 92, 97) ms\*\*.*?\| (437, 311, 304) ms"),
    )
    f.stray = quote("experiments/agents/round5/README.md", r"Without those 120 s DuckDB's mean is\s+(\d+) s")
    f.query = sorted(statistics.median(r["open_each"]) for r in f.race.values())
    f.start = sorted(statistics.median(r["each"]) for r in f.race.values())
    f.by_set = lambda n, letter, tool: by_set(f.agents, n, letter, tool)
    return f


if __name__ == "__main__":
    f = load() if os.path.exists(os.path.join(HERE, "data/compiler.json")) else None
    for k, r in [*race("experiments/followups/results.jsonl", questions(), 15).items(), *race("experiments/harder/results.jsonl", harder(), 5).items()]:
        print(k, r["runs"], "runs", {t: v[-1] for t, v in r["tools"].items()}, "meet", r["meet"], "loads", r["loads"], "each", statistics.median(r["each"]), statistics.median(r["open_each"]))
    for k, j in bench().items():
        print(k, j["loop"], j["run"])
    for n, a in agents().items():
        print(n, {t: (x["right"], x["of"], x["median"], x["failed"]) for t, x in a["tools"].items()})
    print(len(tries()), "tries", lengths(), f and (f.python, f.bigfiles, f.repeated, f.reader))

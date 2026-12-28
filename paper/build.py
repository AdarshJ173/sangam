#!/usr/bin/env python3
"""Turns the raw results in this repository into every number, table and plot of the paper.

    python3 paper/build.py          # writes paper/gen/*, needs only Python

The paper never holds a measured number of its own: the text says \\val{name}, and an unknown name stops LaTeX.
Where a result file has a newer version, the newest one counts, and the text says how many repeats it holds.
"""
import csv, glob, json, os, random, re, statistics as st, subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
GEN = f"{HERE}/gen"
V = {}


def put(k, v):
    assert k not in V, k
    V[k] = str(v)


def num(x, d=None):
    """1234.5 -> 1,234 with a thin comma; small numbers keep the digits that say something."""
    if d is None:
        d = 0 if abs(x) >= 100 else 1 if abs(x) >= 10 else 2
    return f"{x:,.{d}f}".replace(",", "{,}")


def write(name, text):
    os.makedirs(GEN, exist_ok=True)
    p = f"{GEN}/{name}"
    if not os.path.exists(p) or open(p).read() != text:
        open(p, "w").write(text)


def read(p):
    return open(f"{ROOT}/{p}").read()


def git(*a):
    return subprocess.run(["git", "-C", ROOT, *a], capture_output=True, text=True, check=True).stdout


def need(pattern, text, what):
    """A figure that only exists in a results page: taken from its sentence, so that a changed page is noticed."""
    m = re.search(pattern, text, re.S)
    if not m:
        raise SystemExit(f"build.py: {what} no longer reads as expected")
    return m.groups() if len(m.groups()) > 1 else m.group(1)


# ---------------------------------------------------------------- the 35 questions
WHO = {"sangam": ("sangam", "sangam_each_ms"), "partmem": ("duckdb_columns_memory", "duckdb_columns_memory_query_each_ms"), "mem": ("duckdb_memory", "duckdb_memory_query_each_ms"), "partopen": ("duckdb_columns_open", "duckdb_columns_query_each_ms"),
       "open": ("duckdb_kept_open", "duckdb_query_each_ms"), "part": ("duckdb_columns", "duckdb_columns_each_ms"), "proc": ("duckdb_cli", "duckdb_cli_each_ms"), "py": ("duckdb", "duckdb_process_each_ms"), "raw": ("duckdb_raw", "duckdb_raw_each_ms")}


def followups():
    rows = [json.loads(l) for l in read("experiments/followups/results.jsonl").splitlines() if l.strip()]
    rows = [r for r in rows if "duckdb_memory_load_ms" in r]  # older lines lack DuckDB's fastest form
    rows = [r for r in rows if r["compiler"] == rows[-1]["compiler"]]
    put("fu.compiler", rows[-1]["compiler"])
    page = read("experiments/followups/README.md")
    for f, n in (("crates", "json"), ("covid", "csv")):
        rs = [r for r in rows if r["file"] == f]
        put(f"fu.{n}.repeats", len(rs))
        put({"crates": "crates.size", "covid": "covid.size"}[f], num(rs[0]["bytes"] / 1e6, 0))
        cols = {}
        for c, (who, each) in WHO.items():
            cols[c] = []
            for r in rs:
                load = r["total_ms"]["1"][who] - r[each][0]  # each contender's own load
                cols[c].append([load + sum(r[each][: i + 1]) for i in range(35)])
                assert abs(cols[c][-1][34] - r["total_ms"]["35"][who]) < 5
        out = "q " + " ".join(f"{c} {c}lo {c}hi" for c in cols) + "\n"
        for i in range(35):
            out += str(i + 1) + "".join(f" {st.median(x[i] for x in c) / 1e3:.4f} {min(x[i] for x in c) / 1e3:.4f} {max(x[i] for x in c) / 1e3:.4f}" for c in cols.values()) + "\n"
        write(f"fu-{n}.dat", out)
        t = {c: st.median(y[34] for y in x) for c, x in cols.items()}
        for c, x in cols.items():
            for i in (1, 2, 5, 10, 20, 35):
                put(f"fu.{n}.{c}.{i}", num(st.median(y[i - 1] for y in x) / 1e3))
            put(f"fu.{n}.{c}.lo", num(min(y[34] for y in x) / 1e3)), put(f"fu.{n}.{c}.hi", num(max(y[34] for y in x) / 1e3))
            if c != "sangam":
                put(f"fu.{n}.x{c}", num(t[c] / t["sangam"], 1))
            put(f"fu.{n}.med.{c}", num(st.median(x for r in rs for x in r[WHO[c][1]])))
        rivals = [c for c in cols if c != "sangam"]
        assert min(rivals, key=t.get) == "partmem", "the text calls another one the closest rival"
        at = lambda c, i: st.median(y[i - 1] for y in cols[c])
        assert all(at("sangam", i) < at(c, i) for c in rivals for i in range(1, 21)), "the text says that Sangam is ahead of all for 20 questions"
        assert all(at("sangam", 35) < at(c, 35) for c in rivals if c != "partmem"), "the text says that at 35 only the closest rival has caught up"
        for i in (20, 35):
            put(f"fu.{n}.ahead.{i}", sum(a[i - 1] < b[i - 1] for a, b in zip(cols["sangam"], cols["partmem"])))
        assert not any(r["answers_that_differ"] for r in rs), "the text says that no answer differed"
        kept = {r["questions_from_kept_fields"] for r in rs}
        put(f"fu.{n}.kept", " to ".join(str(k) for k in sorted({min(kept), max(kept)})))
        for k, c in (("disk", "sangam_disk_mb"), ("duckdisk", "duckdb_disk_mb"), ("partdisk", "duckdb_columns_disk_mb")):
            put(f"fu.{n}.{k}", num(st.median(r[c] for r in rs), 0))
        # One repeat in the order in which the questions were written, question by question.
        r = next(r for r in rs if r["question_order"] == list(range(35)))
        write(f"fu-{n}-each.dat", "q ms mem\n" + "".join(f"{i + 1} {a} {b}\n" for i, (a, b) in enumerate(zip(r["sangam_each_ms"], r["duckdb_columns_memory_query_each_ms"]))))
    a, b, c, d = need(r"the two meet at about question (\d+) on the JSON file and (\d+) on the CSV\. With all columns loaded into memory they would meet at about\s+(\d+) and (\d+)", page, "where DuckDB catches up")
    put("fu.json.meet", a), put("fu.csv.meet", b), put("fu.json.meetall", c), put("fu.csv.meetall", d)


# ---------------------------------------------------------------- twenty questions of other kinds
def harder():
    rows = [json.loads(l) for l in read("experiments/harder/results.jsonl").splitlines() if l.strip()]
    rows = [r for r in rows if r["compiler"] == rows[-1]["compiler"]]
    assert not any(r["answers_that_differ"] for r in rows), "the text says that no answer differed"
    put("fh.compiler", rows[-1]["compiler"])
    for f, n in (("crates", "json"), ("covid", "csv")):
        rs = [r for r in rows if r["file"] == f]
        put(f"fh.{n}.repeats", len(rs))
        cols = {}
        for c in ("sangam", "partmem", "mem", "raw"):
            who, each = WHO[c]
            cols[c] = [[r["total_ms"]["1"][who] - r[each][0] + sum(r[each][: i + 1]) for i in range(10)] for r in rs]
            for i in (1, 5, 10):
                put(f"fh.{n}.{c}.{i}", num(st.median(y[i - 1] for y in cols[c]) / 1e3))
        write(f"fh-{n}.dat", "q " + " ".join(f"{c} {c}lo {c}hi" for c in cols) + "\n" + "".join(
            str(i + 1) + "".join(f" {st.median(x[i] for x in c) / 1e3:.4f} {min(x[i] for x in c) / 1e3:.4f} {max(x[i] for x in c) / 1e3:.4f}" for c in cols.values()) + "\n" for i in range(10)))
        put(f"fh.{n}.disk", num(st.median(r["sangam_disk_mb"] for r in rs), 0)), put(f"fh.{n}.partdisk", num(st.median(r["duckdb_columns_disk_mb"] for r in rs), 0))
        # The question from which DuckDB with the needed columns in memory stays ahead, in each repeat.
        at = [next((i + 1 for i in range(10) if all(b < a for a, b in zip(x[i:], y[i:]))), 11) for x, y in zip(cols["sangam"], cols["partmem"])]
        put(f"fh.{n}.from", min(at)), put(f"fh.{n}.to", max(at))
        put(f"fh.{n}.ahead", sum(a[9] < b[9] for a, b in zip(cols["sangam"], cols["partmem"])))
        # Query against query, by question.
        ask = lambda r, c, q: r[WHO[c][1]][r["question_order"].index(q)]
        put(f"fh.{n}.slower", sum(st.median(ask(r, "sangam", q) for r in rs) > st.median(ask(r, "partmem", q) for r in rs) for q in range(10)))
    assert V["fh.json.slower"] == V["fh.csv.slower"] == "10" and float(V["fh.json.partmem.10"]) < float(V["fh.json.sangam.10"]) and int(V["fh.json.to"]) <= 10, "the harder questions no longer read as the text says"


# ---------------------------------------------------------------- jobs against other tools
NAMES = {"sangam": "Sangam", "rust": "Rust", "sonic": "Rust, sonic-rs", "go": "Go", "blood": "Blood", "blooddev": "Blood, dev", "python": "Python", "pandas": "pandas", "duckdb": "DuckDB", "duckpy": "DuckDB, Python", "ducktab": "DuckDB, loaded",
         "polars": "Polars", "node": "Node", "bun": "Bun", "jq": "jq", "awk": "mawk", "rg": "ripgrep", "grep": "GNU grep", "gitgrep": "git grep"}
JOBS = {"crates": "Package index, 936\\,MB JSON", "covid": "COVID table, 98\\,MB CSV", "weblog": "Web log, 2.4\\,MB", "tree": "Linux source, 97{,}787 files"}

SHORT = {"crates": "Package index", "covid": "COVID table", "weblog": "Web log", "tree": "Linux source"}


def jobs():
    fs = sorted((json.load(open(p)) for p in glob.glob(f"{ROOT}/bench/results/*-real-*.json")), key=lambda d: d["when"])
    fs = [d for d in fs if "jobs" in d]
    at = {}
    for d in fs:
        for j, x in d["jobs"].items():
            if j in JOBS:
                at[j] = (d, x)
    med = lambda v, k="s": st.median(x[k] for x in v if "failed" not in x)
    first = at["crates"][0]
    put("bench.cpu", re.sub(r"\(R\)|\(TM\)", "", first["cpu"]).replace("@", "at"))
    put("bench.cores", first["cores"])
    put("bench.compilers", ", ".join(sorted({f"\\texttt{{{d['compiler']}}}" for d, _ in at.values()})))
    put("bench.reps", len(at["crates"][1]["rows"]["sangam"]["run"]))
    v = first["versions"]
    dk = v["duckdb, polars, numpy, pandas"].split()
    for k, x in {"duckdb": dk[0], "polars": dk[1], "pandas": dk[3], "rust": v["rust"].split()[1], "go": v["go"].split()[2][2:], "python": v["python"].split()[1], "blood": v["blood"].split()[1], "rg": v["ripgrep"].split()[1], "node": v["node"][1:], "bun": v["bun"], "jq": v["jq"][3:]}.items():
        put(f"ver.{k}", x)
    head = ""
    for j, (d, x) in at.items():
        rows = []
        for t, r in x["rows"].items():
            run = [y for y in r["run"] if "failed" not in y]
            if not run:
                continue
            ans = med(r.get("loop") or r["run"]) * 1e3
            rows.append((ans, med(run) * 1e3, min(y["s"] for y in run) * 1e3, max(y["s"] for y in run) * 1e3, t, med(run, "mb"), med(run, "cpu")))
            put(f"job.{j}.{t}.ans", num(ans)), put(f"job.{j}.{t}.run", num(med(run) * 1e3)), put(f"job.{j}.{t}.mb", num(med(run, "mb"), 0))
        rows.sort(reverse=True)
        # One file for each kind of mark, in the order of the axis.
        out = "y ans run lo hi gap\n"
        ours = "y ans run lo hi gap\n"
        for i, (a, r, lo, hi, t, *_ ) in enumerate(rows):
            line = f"{i} {a:.3f} {r:.3f} {lo:.3f} {hi:.3f} {max(0, a - r):.3f}\n"
            if t == "sangam":
                ours += line
            else:
                out += line
        write(f"job-{j}.dat", out), write(f"job-{j}-sangam.dat", ours)
        lab = ",".join("{\\textbf{Sangam}}" if t == "sangam" else "{" + NAMES[t] + "}" for *_, t, _, _ in rows)
        head += f"\\pgfplotsset{{job {j}/.style={{ytick={{0,...,{len(rows) - 1}}},ymax={len(rows) - 0.4},yticklabels={{{lab}}}}}}}\n"
        S = next(r for r in rows if r[4] == "sangam")
        rest = [r for r in rows if r[4] not in ("sangam", "ducktab")]
        for k, i in (("ans", 0), ("run", 1)):
            b = min(rest, key=lambda r: r[i])
            put(f"job.{j}.{k}.best", NAMES[b[4]].replace("DuckDB, Python", "DuckDB called from Python").replace("Blood, dev", "Blood"))
            # Level, as bench/RESULTS.md has it: some of the runs overlap, and the medians are within a quarter.
            runs = [[y["s"] for y in (x["rows"][w[4]].get("loop") if k == "ans" and x["rows"][w[4]].get("loop") else x["rows"][w[4]]["run"]) if "failed" not in y] for w in (S, b)]
            level = max(min(v) for v in runs) <= min(max(v) for v in runs) and max(S[i] / b[i], b[i] / S[i]) < 1.25
            put(f"job.{j}.{k}.word", "level" if level else "ahead" if S[i] < b[i] else "behind")
            put(f"job.{j}.{k}.x", num(max(b[i] / S[i], S[i] / b[i]), 1))
            put(f"job.{j}.{k}.bestms", num(b[i]))
        if again := x["rows"]["sangam"].get("again"):
            put(f"job.{j}.again", num(med(again) * 1e3))
            put(f"job.{j}.again.lo", num(min(y["s"] for y in again) * 1e3)), put(f"job.{j}.again.hi", num(max(y["s"] for y in again) * 1e3))
        if series := x["rows"]["sangam"].get("series"):
            put(f"job.{j}.series", ", ".join(num(y["s"] * 1e3, 0) for y in series))
        if ld := x["rows"].get("ducktab", {}).get("load"):
            put(f"job.{j}.ducktab.load", num(med(ld) * 1e3, 0))
        put(f"job.{j}.tools", len(rows) - 1)
        put(f"job.{j}.compiler", d["compiler"])
    write("jobs.tex", head)
    tab = ""
    for j in JOBS:
        def cell(k):
            w, x = V[f"job.{j}.{k}.word"], V[f"job.{j}.{k}.x"]
            c = {"ahead": f"\\win{{{x}$\\times$}}", "behind": f"\\loss{{{x}$\\times$}}", "level": "level"}[w]
            return c + " & " + V[f"job.{j}.{k}.best"].replace(" called from Python", "")

        tab += f"{SHORT[j]} & {V[f'job.{j}.sangam.ans']} & {cell('ans')} & {V[f'job.{j}.sangam.run']} & {cell('run')} \\\\\n"
    write("jobs-table.tex", tab)
    # The JSON job with the file dropped from memory first.
    disk = json.load(open(sorted(glob.glob(f"{ROOT}/bench/results/*-disk-*.json"))[-1]))["jobs"]["crates"]["rows"]
    for t in ("sangam", "duckdb", "blood"):
        put(f"disk.{t}", num(st.median(y["s"] for y in disk[t]["disk"] if "failed" not in y) * 1e3))
    words = [V[f"job.{j}.{k}.word"] for k in ("ans", "run") for j in JOBS]
    assert words == ["ahead"] * 3 + ["level", "ahead", "level", "behind", "level"], f"the text says otherwise: {words}"


# ---------------------------------------------------------------- many processes at once
def swarm():
    fs = sorted((json.load(open(p)) for p in glob.glob(f"{ROOT}/bench/results/*-swarm-*.json")), key=lambda d: d["when"])
    for job, who in (("table", {"sangam": "Sangam", "loaded": "DuckDB, loaded first", "polars": "Polars", "duck": "DuckDB"}), ("tree", {"sangam": "Sangam", "rg": "ripgrep", "grep": "GNU grep", "git": "git grep"})):
        d = [d for d in fs if any(r["job"] == job for r in d.get("rows", []))][-1]
        put(f"swarm.{job}.compiler", d["compiler"])
        rows = [r for r in d["rows"] if r["job"] == job and not r["cores"]]
        out, ends = "n " + " ".join(who) + "\n", []
        for n in (1, 4, 16, 64):
            line = []
            for k, w in who.items():
                x = [y["total"] for y in next(r["samples"] for r in rows if r["n"] == n and r["tool"] == w)]
                line.append(st.median(x))
                put(f"swarm.{job}.{k}.{n}", num(line[-1]))
            assert n == 1 or line[0] == min(line), "the text says that Sangam finishes first from 4 processes on"
            out += f"{n} " + " ".join(f"{m:.4f}" for m in line) + "\n"
        write(f"swarm-{job}.dat", out)


# ---------------------------------------------------------------- live agents
def agents():
    out = {}
    for n in (2, 3, 4, 5, 6):
        p = f"{ROOT}/experiments/agents/round{n}/results.csv"
        if not os.path.exists(p):
            continue
        rows = list(csv.DictReader(open(p)))
        tools = {}
        for r in rows:
            s, t, i = r["run"].split("-")
            tools.setdefault(t, []).append((s, r))
        asked = {2: 3, 3: 3, 4: 5, 5: 5}.get(n)
        put(f"ag{n}.runs", len(rows))
        for t, rs in tools.items():
            f = lambda k: [float(r[k]) for _, r in rs if r.get(k)]
            sec = f("seconds")
            put(f"ag{n}.{t}.sec", num(st.median(sec), 0)), put(f"ag{n}.{t}.mean", num(st.mean(sec), 0))
            put(f"ag{n}.{t}.lo", num(min(sec), 0)), put(f"ag{n}.{t}.hi", num(max(sec), 0))
            put(f"ag{n}.{t}.right", int(sum(f("right"))))
            if asked:
                put(f"ag{n}.{t}.of", asked * len(rs))
            put(f"ag{n}.{t}.turns", num(st.mean(f("turns")), 1))
            put(f"ag{n}.{t}.tokens", num(st.mean(f("tokens")) / 1e3, 0))
            put(f"ag{n}.{t}.failed", int(sum(f("failed_runs")))), put(f"ag{n}.{t}.programs", int(sum(f("program_runs"))))
            for k, c in (("inrun", "program_seconds_in_the_run"), ("alone", "program_seconds_alone")):
                if f(c):
                    put(f"ag{n}.{t}.{k}", num(st.median(f(c)), 1 if st.median(f(c)) < 10 else 0))
            for s in sorted({s for s, _ in rs}):
                x = [float(r["seconds"]) for q, r in rs if q == s]
                put(f"ag{n}.{t}.{s}", num(st.median(x), 0)), put(f"ag{n}.{t}.{s}.mean", num(st.mean(x), 0))
            out[n, t] = sec
            if n == 4:
                for f_ in "HI":
                    out[f"4{f_}", t] = [float(r["seconds"]) for q, r in rs if q == f_]
                    put(f"ag4.{t}.{f_}.all", ", ".join(num(x, 0) for x in sorted(out[f"4{f_}", t])))
            if n == 5:
                for f_ in "JKL":
                    out[f"5{f_}", t] = [float(r["seconds"]) for q, r in rs if q == f_]
    # Rounds 4 and 5 file by file. Round 5: J vulnerabilities, K Uber pickups, L Chromium's log.
    three, two = ("sangam", "duckdb", "python"), ("sangam", "python")
    for name, groups in (("now", [("5J", three), ("5K", three), ("5L", three)]), ("before", [(2, two), (3, two), ("4H", three), ("4I", three)])):
        y, order = 0, []
        for n, tools in groups:
            for t in tools:
                order.append((n, t, y))
                y -= 1
            y -= 0.8
        for t in three:
            write(f"agents-{name}-{t}.dat", "sec y\n" + "".join(f"{s} {y:.1f}\n" for n, u, y in order if u == t for s in out[n, t]))
            write(f"agents-{name}-{t}-med.dat", "sec y\n" + "".join(f"{st.median(out[n, t])} {y:.1f}\n" for n, u, y in order if u == t))
        lab = {"sangam": "\\textbf{Sangam}", "duckdb": "DuckDB", "python": "Python"}
        write(f"agents-{name}.tex", f"\\pgfplotsset{{agents {name}/.style={{ytick={{{','.join(f'{y:.1f}' for *_, y in order)}}},yticklabels={{{','.join(lab[t] for _, t, _ in order)}}}}}}}\n")

    # Round 5: could the differences be chance? Labels shuffled within each file, 20,000 times, both sides.
    def chance(a, b, files, f):
        R, G = random.Random(5), [(out[f"5{x}", a], out[f"5{x}", b]) for x in files]
        gap = lambda G: abs(f([v for g in G for v in g[0]]) - f([v for g in G for v in g[1]]))
        seen, hits = gap(G), 0
        for _ in range(20000):
            H = []
            for x, y in G:
                z = x + y
                R.shuffle(z)
                H.append((z[: len(x)], z[len(x):]))
            hits += gap(H) >= seen - 1e-9
        return f"{hits / 20000:.2f}" if hits >= 100 else f"{hits / 20000:.3f}"
    for k, a, b, files in (("duck.all", "sangam", "duckdb", "JKL"), ("duck.K", "sangam", "duckdb", "K"), ("duck.J", "sangam", "duckdb", "J"), ("duck.JK", "sangam", "duckdb", "JK"), ("py.JK", "sangam", "python", "JK"), ("py.all", "sangam", "python", "JKL")):
        put(f"p.{k}.med", chance(a, b, files, st.median)), put(f"p.{k}.mean", chance(a, b, files, st.mean))
    for t in three:
        x = out["5J", t] + out["5K", t]
        put(f"ag5.{t}.JK", num(st.median(x), 0)), put(f"ag5.{t}.JK.mean", num(st.mean(x), 0))
    r5 = read("experiments/agents/round5/README.md")
    put("ag5.duckdb.nocat", need(r"mean without the 120 s of the stray `cat` \| \d+ s \| (\d+) s", r5, "round 5 without the stray cat"))
    m = {t: st.median(float(r["program_seconds_in_the_run"]) for r in csv.DictReader(open(f"{ROOT}/experiments/agents/round5/results.csv")) if f"-{t}-" in r["run"]) for t in three}
    put("ag5.half", num(m["sangam"] / m["duckdb"], 2))
    x = V
    assert int(x["ag5.sangam.sec"]) < int(x["ag5.duckdb.sec"]) and int(x["ag5.duckdb.JK"]) < int(x["ag5.sangam.JK"]) and float(x["p.duck.all.med"]) > 0.1, "round 5 no longer reads as the text says"
    r2 = read("experiments/agents/round2/README.md")
    a, b = need(r"Program text per run, characters, mean \| ([\d,]+) \| ([\d,]+)", r2, "round 2's program length")
    put("ag2.sangam.chars", a.replace(",", "{,}")), put("ag2.python.chars", b.replace(",", "{,}"))
    r6 = read("experiments/agents/round6/README.md")
    a, b = need(r"M, small files, five separate jobs \| (\d+) s \| \d+ s \| \*\*(\d+) s\*\*", r6, "round 6 on small files")
    put("ag6.sangam", a), put("ag6.python", b)
    a, b, c, d = need(r"failed program runs \| no more \| \*\*(\d+) of (\d+)\*\* \| \*\*(\d+) of (\d+)\*\*", r6, "round 6's failed runs")
    put("ag6.long", f"{a} of {b}"), put("ag6.short", f"{c} of {d}")
    t = read("experiments/shorter/README.md")
    a, b, c = need(r"\| Sum \| (\d+) \| (\d+) \| (\d+) \|", t, "the program lengths")
    for k, x in (("python", a), ("agents", b), ("now", c)):
        put(f"short.{k}", num(int(x), 0))



# ---------------------------------------------------------------- what published agent runs spend their time on
def traces():
    t = read("experiments/python/results/timing.txt")
    e2f = read("experiments/agent-time/results/timing_E2_F.txt")
    names = {"C": t, "E1": t, "E2": e2f, "F": e2f}
    out = "y model tests build search python other\n"
    for i, (s, text) in enumerate(names.items()):
        block = need(rf"(?:^|\n){s}: (.*?)(?:\n\n|\Z|\n(?=[A-Z]\d?: ))", text, f"source {s}")
        runs, wait, model, tools = need(r"(\d+) runs, wait ([\d.]+) h, model ([\d.]+)%, tools ([\d.]+)%", block, f"source {s}")
        kinds = {k.strip(): float(p) for k, p in re.findall(r"([a-z ]+) ([\d.]+)% \(\d+\)", block.split("tool time:")[1])}
        share = lambda *k: sum(kinds.get(x, 0) for x in k) * float(tools) / 100
        parts = [float(model), share("tests"), share("build"), share("search or read"), share("python script", "python file")]
        out += f"{3 - i} " + " ".join(f"{p:.2f}" for p in parts + [100 - sum(parts)]) + "\n"
        put(f"tr.{s}.runs", runs), put(f"tr.{s}.wait", num(float(wait), 1)), put(f"tr.{s}.model", num(float(model), 0)), put(f"tr.{s}.tools", num(float(tools), 0))
        put(f"tr.{s}.testbuild", num(share("tests", "build"), 0))
        put(f"tr.{s}.python", num(share("python script", "python file"), 0))
    write("wait.dat", out)
    r = read("experiments/python/RESULTS.md")
    a, b = need(r"([\d,]+) inline Python scripts, in (\d+) whole runs", r, "the script count")
    put("py.scripts", a.replace(",", "{,}")), put("py.runs", b)
    put("py.fit", need(r"scripts \(([\d.]+)%\) could fit", r, "the share that fits"))
    put("py.g1", ", ".join(need(r"\| ([\d.]+)%, ([\d.]+)%, ([\d.]+)%, ([\d.]+)% \|", r, "G1")))
    put("py.g2", need(r"\| ([\d.]+)% and 0.00% \|", r, "G2"))
    put("py.repeat", need(r"at most ([\d.]+)% of the wait", r, "the repeats"))
    a = read("experiments/agent-time/RESULTS.md")
    put("big.coding", need(r"\| (1 of 423) runs", a, "big files")), put("big.gene", need(r"\| (128 of 237) gene", a, "big files, gene")), put("big.kaggle", need(r"(12 of 30) Kaggle", a, "big files, Kaggle"))
    put("test.generous", need(r"at most about (\d+)%", a, "tests")), put("test.likely", need(r"more likely about (\d+)%", a, "tests"))
    put("test.testmon", need(r"\| 23, about what lay between two whole-suite runs \| \d+% \| (\d+)%", a, "testmon")), put("test.perfect", need(r"\| 23, about what lay between two whole-suite runs \| (\d+)%", a, "selector"))
    q = read("experiments/repeated-steps/RESULTS.md")
    put("rep.store", " and ".join(need(r"Saved, after bringing the state back\*\* \| \*\*([\d.]+)%\*\* \| \*\*([\d.]+)%", q, "stored steps")))
    put("rep.kernel", " and ".join(need(r"one Python process alive \| ([\d.]+)% \| ([\d.]+)%", q, "kept process")))
    put("rep.share", need(r"Scripts that open with an earlier script's steps \| \d+% \| \d+% \| (\d+)%", q, "repeats in gene data"))
    hi, lo = need(r"Its ceiling is ([\d.]+)%, its floor ([\d.]+)%", q, "their cost")
    put("rep.lo", lo), put("rep.hi", hi)


# ---------------------------------------------------------------- the log of attempts to make it faster
def ledger():
    t = read("experiments/speed/README.md")
    rows = []
    for l in t.splitlines():
        c = [x.strip() for x in l.strip().strip("|").split("|")]
        if len(c) == 6 and re.fullmatch(r"\d+[a-z]?", c[0]):
            ms = [re.search(r"([\d,.]+) ms", x) for x in c[3:5]]
            riv = [float(x) for x in re.findall(r"(?:Rust|C|ripgrep|`rg --files`) (\d+)", c[4])]
            rows.append((int(c[0]) if c[0].isdigit() else 0, c[1], ms[0] and float(ms[0][1].replace(",", "")), ms[1] and float(ms[1][1].replace(",", "")), min(riv) if riv else None, c[5]))
    put("led.tries", len(rows))
    put("led.dropped", sum(r[5] == "no" for r in rows))
    show = [r for r in rows if r[5] == "yes" and r[2] and r[0] not in (7,)]
    label = {1: "text search", 2: "matrix product", 3: "Mandelbrot", 4: "Collatz", 5: "CSV, 510\\,MB", 6: "CSV, 67 columns", 8: "access log", 12: "sums, 60{,}000 keys", 13: "list source tree", 14: "search source tree", 20: "JSON, 936\\,MB"}
    # The access log was made faster in several steps; show them as one.
    late = next(r for r in rows if r[0] == 15)
    show = [r[:3] + (late[3], late[4]) + r[5:] if r[0] == 8 else r for r in show if r[0] in label]
    d, riv = "y before after\n", "y ms\n"
    for i, r in enumerate(reversed(show)):
        d += f"{i} {r[2]} {r[3]}\n"
        if r[4] and r[0] not in (13, 14):  # those two compared unequal sets of files
            riv += f"{i} {r[4]}\n"
        put(f"led.{r[0]}.before", num(r[2], 0)), put(f"led.{r[0]}.after", num(r[3], 0))
        if r[4]:
            put(f"led.{r[0]}.rival", num(r[4], 0))
    write("ledger.dat", d), write("ledger-rival.dat", riv)
    write("ledger.tex", "\\pgfplotsset{ledger/.style={ytick={0,...," + str(len(show) - 1) + "},ymax=" + str(len(show) - 0.4) + ",yticklabels={" + ",".join("{" + label[r[0]] + "}" for r in reversed(show)) + "}}}\n")
    put("fuzz.flows", need(r"([\d,]+) ran without a difference", t, "the flow fuzzer").replace(",", "{,}"))
    a, b = need(r"([\d,]+) files, all kinds of\s+processor.*?first run found (\d+)\s+differences", t, "the CSV fuzzer")
    put("fuzz.csv", a.replace(",", "{,}")), put("fuzz.csvfound", b)
    put("led.memb", need(r"673 ms, ([\d,]+) MB", t, "memory").replace(",", "{,}")), put("led.mema", need(r"190 ms, (\d+) MB", t, "memory"))
    c = read("docs/CACHE.md")
    rows = re.findall(r"^\| (\d+) \| ([\d,]+) ms \| ([\d,]+) ms \|", c, re.M)

    for n, a, b in rows:
        put(f"share.{n}.alone", a.replace(",", "{,}")), put(f"share.{n}.with", b.replace(",", "{,}"))


# ---------------------------------------------------------------- the project itself
EVENTS = [("a93b5b7", "JSON reader tested before any language exists"), ("fe62152", "First programs run"), ("cb11c13", "First of the found faults is filed"), ("583be36", "Agents, round 1: usable from one page"),
          ("46372f3", "Round 2: Python is better on small files"), ("a2ac44d", "No-go: running agents' own Python"), ("96f0394", "New target: big raw files"), ("9b97d6d", "Round 3: level on big files"),
          ("822d41d", "Fields shared between programs"), ("d55b9c1", "No-go: big files in coding runs"), ("55d0d27", "35 questions against DuckDB"), ("2b0354a", "No-go: remembering repeated steps"), ("202c459", "Round 4: passes its mark"),
          ("daf18a7", "Programs written as in Python"), ("1b9a336", "First wrong stored answers fixed"), ("b43676f", "Corrected: DuckDB in memory draws level"), ("9b117fa", "The last of five wrong stored answers fixed"), ("f0c4b64", "Round 5: level with DuckDB"), ("f7e6963", "Round 6: the long guide stays")]


def project():
    log = [l.split("\t") for l in git("log", "--reverse", "--format=%h\t%ct\t%s", "--", ".", ":!paper", ":!site").splitlines()]
    t0 = int(log[0][1])
    last = next(i for i, l in enumerate(log) if l[0].startswith(EVENTS[-1][0][:7]))
    log = log[: max(last + 1, 0) + 2]
    # Commit times aren't always in order after a rebase; the curve counts by time.
    ts = sorted((int(l[1]) - t0) / 60 for l in log)
    pts = {}
    for i, t in enumerate(ts):
        pts[round(t, 2)] = i + 1
    write("commits.dat", "min n\n" + "".join(f"{t} {n}\n" for t, n in pts.items()))
    at = {l[0][:7]: (int(l[1]) - t0) / 60 for l in log}
    ev, keys = "min n i\n", ""
    for i, (h, what) in enumerate(EVENTS):
        m = at[h[:7]]
        n = sum(t <= m for t in ts)
        ev += f"{m:.2f} {n} {i + 1}\n"
        keys += f"\\evkey{{{i + 1}}}{{{what}}}{{{h[:7]}}}\n"
        put(f"ev.{i + 1}", f"\\texttt{{{h[:7]}}}")
    write("events.dat", ev), write("events.tex", keys)
    put("proj.first", git("log", "--reverse", "--format=%cd", "--date=format:%H:%M").split()[0])
    put("proj.minutes", num(max(ts), 0))
    put("proj.commits", len(log))
    put("proj.transcripts", sum("transcript" in l[2].lower() for l in log))
    put("proj.found", len(set(git("log", "--diff-filter=A", "--name-only", "--format=", "--", "tests/found").split())))
    put("proj.foundleft", len(git("ls-files", "tests/found").split()))
    n = sum(len(read(p).splitlines()) for p in git("ls-files", "src").split() if p.endswith(".rs"))
    put("proj.loc", num(round(n, -2), 0))
    put("proj.head", git("log", "-1", "--format=%h", "--", "src", "bench", "experiments", "docs").strip())
    c = json.load(open(f"{HERE}/data/compile.json"))
    ms = [st.median(x["ms"]) for x in c["programs"].values()]
    put("comp.n", len(ms)), put("comp.med", num(st.median(ms))), put("comp.lo", num(min(ms))), put("comp.hi", num(max(ms))), put("comp.reps", c["repeats"]), put("comp.commit", c["compiler"])
    c = json.load(open(f"{HERE}/data/store.json"))
    put("store.compiler", c["compiler"])
    for k, x in c["cases"].items():
        put(f"store.{k}", "fixed" if x["right"] else r"\emph{open}")
    x = [k for k, x in c["cases"].items() if not x["right"]]
    put("store.open", {0: "none", 1: "one", 2: "two", 3: "three", 4: "four", 5: "five"}[len(x)])


for f in (followups, harder, jobs, swarm, agents, traces, ledger, project):
    f()
write("numbers.tex", "\\makeatletter\n" + "".join(f"\\expandafter\\def\\csname v@{k}\\endcsname{{{v}}}\n" for k, v in V.items()) + "\\makeatother\n")
print(len(V), "numbers")

#!/usr/bin/env python3
"""35 different questions about one real file, one after another, repeated, in a new order each time.

    python3 bench/followups.py [--set followups|harder] [--files crates,covid] [--rounds 6] [--save experiments/followups/results.jsonl]

The questions are those of experiments/followups/run.py, or with `--set harder` those of experiments/harder, and each repeat adds one line to its result file, with the
same fields and a few more. In each repeat every contender gets the questions in the same order (the first two
repeats keep the original order, the others shuffle it), and the contenders take turns in a new order too:

  sangam                 starts with an empty store and reads the raw file; a new process for each question
  duckdb                 loads the file into a table first, which counts; then a new Python process for each question
  duckdb_kept_open       the same table in one process that stays open: only the queries count
  duckdb_cli             the same table, and a new process of DuckDB's own command line for each question
  duckdb_columns         loads only the columns that the 35 questions use, with their types, which someone has to know beforehand;
                         then its command line for each question
  duckdb_columns_open    that smaller table in one process that stays open
  duckdb_memory          loads the file into memory in one process that stays open, and writes nothing to disk
  duckdb_columns_memory  the same with only the needed columns: the fastest way for someone who knows them and keeps a session open
  duckdb_raw             never loads: its command line reads the raw file for each question, with the types given

Lists of times are in the order in which the questions were asked. Answers are compared in every repeat.
"""
import argparse, importlib.util, json, os, random, re, shutil, statistics, subprocess, sys, tempfile, time

import duckdb

from run import ENV, HERE, ROOT, SGM, machine, quiet

SETS = {"followups": "experiments/followups/run.py", "harder": "experiments/harder/questions.py"}
SET = next((a.split("=")[-1] if "=" in a else sys.argv[i + 1] for i, a in enumerate(sys.argv) if a.startswith("--set")), "followups")
spec = importlib.util.spec_from_file_location("questions", f"{ROOT}/{SETS[SET]}")
Q = importlib.util.module_from_spec(spec)
spec.loader.exec_module(Q)
DATA = f"{HERE}/data/real"
FILES = {"crates": (f"{DATA}/crates.jsonl", "read_json", Q.crates), "covid": (f"{DATA}/covid.csv", "read_csv", Q.covid)}
DEPS = getattr(Q, "DEPS", "STRUCT(name VARCHAR)[]")  # only the parts of this field that the questions use


def clock(cmd, env=ENV):
    t = time.perf_counter()
    o = subprocess.run(cmd, env=env, capture_output=True, text=True, stdin=subprocess.DEVNULL)
    t = time.perf_counter() - t
    if o.returncode:
        sys.exit(f"{cmd}\n{o.stderr[-1500:]}")
    return round(t, 6), o.stdout


def source(path, reader, sql):
    """The raw file as DuckDB reads it fastest: with the types given, as a Sangam program gives them, so it needn't
    guess. For JSON only the fields that the query uses; a CSV's columns can only be given all together."""
    if path not in TYPES:
        TYPES[path] = [r[:2] for r in duckdb.sql(f"describe from {reader}('{path}')").fetchall()]
    used = set(re.findall(r"\w+", sql))
    names = [n for n, _ in TYPES[path] if n in used]
    if reader == "read_json":
        cols = {n: DEPS if n == "deps" else t for n, t in TYPES[path] if n in used}
        more = "format='newline_delimited', records=true"  # without it, a query of one field takes three times as long
    else:
        cols, more = dict(TYPES[path]), "auto_detect=false, header=true, delim=',', quote='\"', escape='\"'"
    return names, f"{reader}('{path}', {more}, columns={{{', '.join(f"'{n}': '{t}'" for n, t in cols.items())}}})"


TYPES = {}


def raw_sql(q, src):
    """The query with the file in place of the table, which it may name several times."""
    return re.sub(r"\bfrom t\b", lambda _: f"from {src}", q)


def ask(who, qs, path, reader, tmp):
    """-> (seconds to load, seconds for each question, answers, questions answered from kept fields)"""
    db, times, outs, load, kept = f"{tmp}/{who}.db", [], [], 0.0, 0
    cli = ["duckdb", "-batch", "-noheader", "-list", "-separator", " "]
    if who == "sangam":
        env = dict(ENV, SANGAM_CACHE=f"{tmp}/store")
        for p, _ in qs:
            open(f"{tmp}/q.sgm", "w").write(p)
            t = time.perf_counter()
            o = subprocess.run([SGM, "--time", "run", f"{tmp}/q.sgm"], env=env, capture_output=True, text=True, stdin=subprocess.DEVNULL)
            times.append(time.perf_counter() - t)
            if o.returncode:
                sys.exit(p + o.stderr)
            outs.append(o.stdout)
            kept += " 0 from kept" not in o.stderr
        return load, times, outs, kept
    if who == "duckdb_raw":
        for _, q in qs:
            t, o = clock([*cli, "-c", raw_sql(q, source(path, reader, q)[1])])
            times.append(t)
            outs.append(o)
        return load, times, outs, kept
    what = f"from {reader}('{path}')"
    if "columns" in who:
        names, raw = source(path, reader, " ".join(q for _, q in qs))
        what = f"select {', '.join(names)} from {raw}"
    if who.endswith("memory"):
        t = time.perf_counter()
        c = duckdb.connect()
        c.execute(f"create table t as {what}")
        load = time.perf_counter() - t
    else:
        load, _ = clock(["duckdb", "-batch", db, "-c", f"create table t as {what}"])
    if who.endswith(("open", "memory")):
        if who.endswith("open"):
            c = duckdb.connect(db, read_only=True)
        for _, q in qs:
            t = time.perf_counter()
            r = c.execute(q).fetchall()
            times.append(time.perf_counter() - t)
            outs.append("".join(" ".join(map(str, x)) + "\n" for x in r))
        c.close()
        return load, times, outs, kept
    for _, q in qs:
        cmd = [sys.executable, "-c", f"import duckdb\nfor r in duckdb.connect({db!r}, read_only=True).execute({q!r}).fetchall(): print(*r)"] if who == "duckdb" else [*cli, "-readonly", db, "-c", q]
        t, o = clock(cmd)
        times.append(t)
        outs.append(o)
    return load, times, outs, kept


WHO = ("sangam", "duckdb", "duckdb_kept_open", "duckdb_cli", "duckdb_columns", "duckdb_columns_open", "duckdb_memory", "duckdb_columns_memory", "duckdb_raw")


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--set", choices=SETS, default="followups", help="the 35 questions of one kind, or the 20 harder ones")
    a.add_argument("--files", default="crates,covid")
    a.add_argument("--rounds", type=int, default=6)
    a.add_argument("--save", default="")
    a = a.parse_args()
    m = machine("followups")
    ms = lambda x: round(x * 1000, 1)
    for name in a.files.split(","):
        path, reader, make = FILES[name]
        qs = [q[-2:] for q in make(path)]
        with open(path, "rb") as f:  # into the page cache
            while f.read(1 << 24):
                pass
        source(path, reader, "")  # finds the types once, untimed
        lines = []
        for i in range(a.rounds):
            rnd = random.Random(i + 1)
            order = list(range(len(qs))) if i < 2 else rnd.sample(range(len(qs)), len(qs))
            turns = rnd.sample(WHO, len(WHO))
            tmp = tempfile.mkdtemp(prefix="followups-")
            state = {}
            quiet(state)
            R = {w: ask(w, [qs[j] for j in order], path, reader, tmp) for w in turns}
            differ = 0
            for w in WHO[1:]:
                for j, x, y in zip(order, R["sangam"][2], R[w][2]):
                    if not Q.same(x, y):
                        differ += 1
                        print("differs from", w, qs[j][0], x, y, sep="\n", flush=True)
            alone = []
            for j in order[:5]:
                open(f"{tmp}/q.sgm", "w").write(qs[j][0])
                alone.append(clock([SGM, "--no-cache", "run", f"{tmp}/q.sgm"])[0])
            size = lambda p: round(os.path.getsize(p) / 1e6, 1)
            store = sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(f"{tmp}/store") for f in fs)
            each = lambda w: [ms(x) for x in R[w][1]]
            r = {"file": name, "bytes": os.path.getsize(path), "questions": SET, "answers_that_differ": differ, "questions_from_kept_fields": R["sangam"][3], "sangam_disk_mb": round(store / 1e6, 1), "duckdb_disk_mb": size(f"{tmp}/duckdb.db"),
                 "duckdb_load_ms": ms(R["duckdb"][0]), "sangam_each_ms": each("sangam"), "sangam_no_cache_first_5_ms": [ms(x) for x in alone], "duckdb_process_each_ms": each("duckdb"), "duckdb_query_each_ms": each("duckdb_kept_open"),
                 "total_ms": {n: {w: ms(R[w][0] + sum(R[w][1][:n])) for w in WHO} for n in Q.MARKS},
                 "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "compiler": m["compiler"], "machine": m["machine"], "cores": m["cores"], "busy_before": state["busy_before"], "repeat": i + 1, "question_order": order, "contender_order": turns,
                 "duckdb_columns_disk_mb": size(f"{tmp}/duckdb_columns.db"), "duckdb_columns_load_ms": ms(R["duckdb_columns"][0]), "duckdb_cli_each_ms": each("duckdb_cli"), "duckdb_columns_each_ms": each("duckdb_columns"),
                 "duckdb_columns_query_each_ms": each("duckdb_columns_open"), "duckdb_raw_each_ms": each("duckdb_raw"),
                 "duckdb_memory_load_ms": ms(R["duckdb_memory"][0]), "duckdb_memory_query_each_ms": each("duckdb_memory"), "duckdb_columns_memory_load_ms": ms(R["duckdb_columns_memory"][0]), "duckdb_columns_memory_query_each_ms": each("duckdb_columns_memory")}
            shutil.rmtree(tmp)
            lines.append(r)
            print(name, "repeat", i + 1, "done", flush=True)
            if a.save:
                with open(a.save, "a") as f:
                    f.write(json.dumps(r) + "\n")
        print(f"\n{name}: seconds until question n is answered, load included; median of {a.rounds} repeats (fastest to slowest)")
        print("  " + " ".join(f"{n:>20}" for n in ("", *Q.MARKS)))
        for w in WHO:
            v = [[x["total_ms"][n][w] / 1000 for x in lines] for n in Q.MARKS]
            print("  " + " ".join(f"{c:>20}" for c in (w, *(f"{statistics.median(x):.2f} ({min(x):.2f}-{max(x):.2f})" for x in v))), flush=True)


main()

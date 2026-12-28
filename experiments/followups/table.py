"""Prints the README's tables from results.jsonl: the repeats of the newest compiler in it.

    python3 experiments/followups/table.py            # the 35 questions
    python3 experiments/followups/table.py harder     # the 20 harder ones, and each by itself
"""
import json, os, statistics, sys

HERE = os.path.dirname(os.path.abspath(__file__))
WHICH = sys.argv[1] if len(sys.argv) > 1 else "followups"

rows = [json.loads(l) for l in open(f"{HERE}/../{WHICH}/results.jsonl")]
rows = [r for r in rows if "repeat" in r and "duckdb_memory_load_ms" in r]
rows = [r for r in rows if r["compiler"] == rows[-1]["compiler"]]
NAMES = {"crates": "crates.io index, 936 MB JSON", "covid": "Our World in Data COVID, 98 MB CSV"}
WHO = {"sangam": "**Sangam**, a process each", "duckdb_columns_memory": "DuckDB, only the needed columns, in memory, kept open", "duckdb_memory": "DuckDB, in memory, kept open", "duckdb_columns_open": "DuckDB, only the needed columns, kept open", "duckdb_kept_open": "DuckDB, kept open", "duckdb_columns": "DuckDB, only the needed columns, a process each",
       "duckdb_cli": "DuckDB, a process each", "duckdb": "DuckDB from Python, a process each", "duckdb_raw": "DuckDB on the raw file, no load"}
for f, title in NAMES.items():
    rs = [r for r in rows if r["file"] == f]
    if not rs:
        continue
    marks = list(rs[0]["total_ms"])
    print(f"**{title}**, {len(rs)} repeats, {sum(r['answers_that_differ'] for r in rs)} answers differ\n")
    print("| | " + " | ".join(f"{n} question{'s' * (n != '1')}" for n in marks) + " |\n|---|" + "--:|" * len(marks))
    for w, name in WHO.items():
        v = [[r["total_ms"][n][w] / 1000 for r in rs] for n in marks]
        print(f"| {name} | " + " | ".join(f"{statistics.median(x):.2f} ({min(x):.2f}–{max(x):.2f})" for x in v) + " |")
    med = lambda k: statistics.median(r[k] for r in rs)
    each = lambda k: statistics.median(x for r in rs for x in r[k])
    print(f"\nMedian question: Sangam {each('sangam_each_ms'):.1f} ms, DuckDB kept open {each('duckdb_query_each_ms'):.1f} ms, its command line {each('duckdb_cli_each_ms'):.0f} ms, on the raw file {each('duckdb_raw_each_ms'):.0f} ms.")
    print(f"Loading: {med('duckdb_load_ms') / 1000:.2f} s, only the needed columns {med('duckdb_columns_load_ms') / 1000:.2f} s. On disk: Sangam {med('sangam_disk_mb'):.0f} MB, DuckDB {med('duckdb_disk_mb'):.0f} MB, only the needed columns {med('duckdb_columns_disk_mb'):.0f} MB.\n")
    if WHICH == "harder":
        sys.path.insert(0, f"{HERE}/../harder")
        import questions
        names = [q[0] for q in getattr(questions, f)("")]
        def at(k, j):  # question j's times, wherever it came in the order
            return statistics.median(r[k][r["question_order"].index(j)] for r in rs)
        print("Each question by itself, median ms:\n\n| Question | Sangam | DuckDB in memory, needed columns, loading left out | DuckDB on the raw file |\n|---|--:|--:|--:|")
        for j, n in enumerate(names):
            print(f"| {j + 1}. {n} | {at('sangam_each_ms', j):,.0f} | {at('duckdb_columns_memory_query_each_ms', j):,.0f} | {at('duckdb_raw_each_ms', j):,.0f} |")
        print()

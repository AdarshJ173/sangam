"""Prints the README's table from results.jsonl: the repeats of the newest compiler in it.

    python3 experiments/followups/table.py
"""
import json, os, statistics

rows = [json.loads(l) for l in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "results.jsonl"))]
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

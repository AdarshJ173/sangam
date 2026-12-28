# Follow-up questions without a load step

A database answers quickly once the file is loaded. Can a program that reads the raw file, and leaves the fields
it met on disk, be ahead at every point of a long series of questions?

`run.py` has 35 different questions about each of two **real** files, asked one after another. `bench/followups.py`
repeats them, in the original order twice and shuffled after that, and adds one line per repeat to `results.jsonl`.
Every contender answers the same questions in the same order, and the contenders take turns in a random order.

- **Sangam** starts with an empty store and reads the raw file; each question is a new process.
- **DuckDB 2.0.1** first loads the file into a table, which counts. After that it answers from a new process for
  each question (its own command line, or Python and its `duckdb` package), or from one process that stays open, where only
  the query counts.
- **DuckDB, only the needed columns** loads just the fields that the 35 questions use, with their types given. Someone
  has to know all the questions beforehand. Its raw reads also get the types, and options that make them about three times faster
  on the JSON file than its defaults.

Seconds until question n is answered, load included: the median, with the fastest and slowest repeat in brackets.
Compiler 484e065, 2026-12-28, 4 cores, both files in the page cache.

**crates.io index, 936 MB JSON**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions | 20 questions | 35 questions |
|---|--:|--:|--:|--:|--:|--:|
| **Sangam**, a process each | 0.15 (0.13–0.30) | 0.27 (0.24–0.37) | 0.41 (0.27–0.63) | 0.52 (0.42–0.73) | 0.86 (0.57–0.98) | 1.13 (0.99–1.23) |
| DuckDB, only the needed columns, kept open | 1.42 (1.35–1.49) | 1.43 (1.35–1.49) | 1.46 (1.36–1.52) | 1.49 (1.42–1.58) | 1.57 (1.51–1.66) | 1.67 (1.61–1.75) |
| DuckDB, kept open | 4.50 (3.76–5.53) | 4.51 (3.77–5.54) | 4.55 (3.78–5.58) | 4.59 (3.85–5.59) | 4.69 (3.93–5.67) | 4.81 (4.01–5.79) |
| DuckDB, only the needed columns, a process each | 1.56 (1.44–1.72) | 1.64 (1.51–1.79) | 1.85 (1.73–1.99) | 2.20 (2.15–2.34) | 2.94 (2.88–3.01) | 4.01 (3.92–4.11) |
| DuckDB, a process each | 5.00 (3.93–6.39) | 5.07 (4.01–6.46) | 5.27 (4.24–6.67) | 5.63 (4.63–7.09) | 6.48 (5.44–7.83) | 7.54 (6.57–9.00) |
| DuckDB from Python, a process each | 5.08 (3.96–6.71) | 5.21 (4.10–6.87) | 5.63 (4.56–7.32) | 6.32 (5.32–8.21) | 7.86 (6.72–9.90) | 10.21 (8.88–12.17) |
| DuckDB on the raw file, no load | 0.43 (0.38–0.72) | 0.87 (0.79–1.10) | 2.24 (2.04–2.49) | 4.46 (3.82–4.79) | 8.54 (7.91–9.95) | 15.04 (14.33–17.59) |

Median question: Sangam 14.1 ms, DuckDB kept open 4.0 ms, its command line 72 ms, on the raw file 444 ms.
Loading: 4.93 s, only the needed columns 1.48 s. On disk: Sangam 86 MB, DuckDB 78 MB, only the needed columns 37 MB.

**Our World in Data COVID, 98 MB CSV**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions | 20 questions | 35 questions |
|---|--:|--:|--:|--:|--:|--:|
| **Sangam**, a process each | 0.02 (0.01–0.02) | 0.03 (0.03–0.03) | 0.08 (0.07–0.08) | 0.16 (0.15–0.17) | 0.30 (0.27–0.33) | 0.51 (0.44–0.57) |
| DuckDB, only the needed columns, kept open | 0.65 (0.59–0.82) | 0.65 (0.59–0.83) | 0.67 (0.60–0.83) | 0.68 (0.61–0.85) | 0.70 (0.63–0.88) | 0.74 (0.66–0.91) |
| DuckDB, kept open | 1.22 (1.10–1.33) | 1.22 (1.10–1.33) | 1.23 (1.11–1.34) | 1.25 (1.12–1.35) | 1.28 (1.14–1.38) | 1.32 (1.18–1.41) |
| DuckDB, only the needed columns, a process each | 0.68 (0.65–0.72) | 0.75 (0.71–0.79) | 0.95 (0.89–1.00) | 1.28 (1.20–1.35) | 1.93 (1.85–2.10) | 2.90 (2.82–3.18) |
| DuckDB, a process each | 1.27 (1.24–1.34) | 1.33 (1.30–1.41) | 1.53 (1.49–1.65) | 1.85 (1.80–1.99) | 2.50 (2.44–2.76) | 3.48 (3.40–3.92) |
| DuckDB from Python, a process each | 1.28 (1.26–1.40) | 1.41 (1.38–1.53) | 1.84 (1.78–2.01) | 2.48 (2.41–2.66) | 3.80 (3.70–4.06) | 5.87 (5.66–6.05) |
| DuckDB on the raw file, no load | 0.20 (0.18–0.23) | 0.39 (0.37–0.45) | 0.99 (0.93–1.07) | 1.95 (1.87–2.06) | 3.93 (3.85–4.12) | 6.93 (6.76–7.10) |

Median question: Sangam 14.6 ms, DuckDB kept open 2.3 ms, its command line 65 ms, on the raw file 196 ms.
Loading: 1.15 s, only the needed columns 0.62 s. On disk: Sangam 0 MB, DuckDB 29 MB, only the needed columns 11 MB.


- **JSON:** the first two to four questions read the file, in about 0.1 to 0.15 s each, and keep its fields. In every repeat 31 of the 35 came
  from kept fields, most of them in 9 to 17 ms. A question about a rare field or a list reads the file again.
- **CSV:** nothing is kept at this size. Every question reads the raw file, most of them in 12 to 18 ms.
- **The closest rival** is an open DuckDB that loaded only the needed columns. After 35 questions Sangam is ahead of it by 0.55 s on the
  JSON file and 0.24 s on the CSV, and it was ahead in every repeat, but a query alone is faster there. At the pace of the last 15 questions DuckDB would
  catch up after about 94 questions on the JSON file and 56 on the CSV; with all columns loaded, after about 440 and 109. Those four numbers are estimates, not runs.
- **Disk:** Sangam's kept fields of the JSON file take 87 MB, more than DuckDB's table with all fields (78 MB) or only the needed ones (37 MB).

We wrote the questions; none has a join, which DuckDB is made for. `results.jsonl` also has single runs of `run.py` with an older compiler and
six repeats with compiler 80a560c, which the tables above leave out.

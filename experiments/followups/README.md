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
Compiler 80a560c, 2026-12-28, 4 cores, both files in the page cache.

**crates.io index, 936 MB JSON**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions | 20 questions | 35 questions |
|---|--:|--:|--:|--:|--:|--:|
| **Sangam**, a process each | 0.25 (0.22–0.27) | 0.47 (0.44–0.50) | 0.71 (0.49–0.91) | 0.82 (0.73–1.04) | 1.11 (0.91–1.30) | 1.43 (1.25–1.52) |
| DuckDB, only the needed columns, kept open | 1.49 (1.33–1.62) | 1.50 (1.34–1.62) | 1.52 (1.34–1.63) | 1.55 (1.40–1.69) | 1.64 (1.48–1.79) | 1.74 (1.58–1.91) |
| DuckDB, kept open | 4.12 (3.68–6.01) | 4.13 (3.69–6.02) | 4.16 (3.70–6.03) | 4.20 (3.75–6.08) | 4.33 (3.87–6.23) | 4.44 (3.99–6.35) |
| DuckDB, only the needed columns, a process each | 1.52 (1.29–1.59) | 1.61 (1.35–1.66) | 1.82 (1.56–1.90) | 2.21 (1.91–2.30) | 2.92 (2.66–3.23) | 4.03 (3.71–4.46) |
| DuckDB, a process each | 4.58 (4.08–5.52) | 4.65 (4.17–5.59) | 4.89 (4.44–5.78) | 5.27 (4.91–6.13) | 6.07 (5.62–6.91) | 7.25 (6.66–7.95) |
| DuckDB from Python, a process each | 4.96 (4.16–6.06) | 5.10 (4.30–6.22) | 5.60 (4.70–6.66) | 6.36 (5.48–7.45) | 7.95 (7.13–9.10) | 10.15 (9.14–11.29) |
| DuckDB on the raw file, no load | 0.46 (0.44–0.75) | 0.94 (0.83–1.19) | 2.34 (1.85–2.54) | 4.50 (3.78–4.87) | 9.16 (7.82–9.43) | 15.85 (13.25–16.34) |

Median question: Sangam 14.1 ms, DuckDB kept open 4.3 ms, its command line 74 ms, on the raw file 445 ms.
Loading: 4.80 s, only the needed columns 1.44 s. On disk: Sangam 86 MB, DuckDB 78 MB, only the needed columns 37 MB.

**Our World in Data COVID, 98 MB CSV**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions | 20 questions | 35 questions |
|---|--:|--:|--:|--:|--:|--:|
| **Sangam**, a process each | 0.02 (0.02–0.02) | 0.04 (0.03–0.04) | 0.09 (0.08–0.10) | 0.16 (0.14–0.17) | 0.29 (0.26–0.32) | 0.48 (0.44–0.53) |
| DuckDB, only the needed columns, kept open | 0.62 (0.59–0.66) | 0.63 (0.59–0.66) | 0.64 (0.60–0.67) | 0.65 (0.61–0.68) | 0.67 (0.64–0.71) | 0.71 (0.68–0.74) |
| DuckDB, kept open | 1.16 (1.12–1.28) | 1.17 (1.12–1.28) | 1.18 (1.13–1.29) | 1.19 (1.14–1.30) | 1.22 (1.17–1.33) | 1.26 (1.21–1.37) |
| DuckDB, only the needed columns, a process each | 0.69 (0.68–0.76) | 0.75 (0.74–0.82) | 0.95 (0.93–1.02) | 1.26 (1.23–1.33) | 1.91 (1.87–1.96) | 2.86 (2.84–2.96) |
| DuckDB, a process each | 1.22 (1.21–1.34) | 1.29 (1.27–1.41) | 1.48 (1.46–1.60) | 1.80 (1.78–1.91) | 2.43 (2.43–2.54) | 3.39 (3.37–3.49) |
| DuckDB from Python, a process each | 1.27 (1.23–1.53) | 1.39 (1.34–1.67) | 1.77 (1.73–2.07) | 2.42 (2.35–2.75) | 3.69 (3.62–4.02) | 5.58 (5.52–6.03) |
| DuckDB on the raw file, no load | 0.20 (0.18–0.22) | 0.38 (0.37–0.41) | 0.96 (0.93–0.99) | 1.93 (1.85–2.00) | 3.90 (3.77–3.98) | 6.82 (6.62–6.94) |

Median question: Sangam 12.8 ms, DuckDB kept open 2.3 ms, its command line 63 ms, on the raw file 193 ms.
Loading: 1.14 s, only the needed columns 0.63 s. On disk: Sangam 0 MB, DuckDB 29 MB, only the needed columns 11 MB.


- **JSON:** the first two or three questions each read the file, in about 0.2 s, and keep its fields. In every repeat 31 of the 35 came from kept
  fields, most of them in 9 to 20 ms. A question about a rare field or a list reads the file again.
- **CSV:** nothing is kept at this size. Every question reads the raw file, in 11 to 25 ms.
- **The closest rival** is an open DuckDB that loaded only the needed columns. After 35 questions Sangam is ahead of it by 0.31 s on the
  JSON file and 0.23 s on the CSV, in every repeat, but a query alone is faster there. At the pace of the last 15 questions it would
  catch up after about 67 questions on the JSON file and 59 on the CSV; with all columns loaded, after about 370 and 114. Those four numbers are estimates, not runs.
- **Disk:** Sangam's kept fields of the JSON file take 86 MB, more than DuckDB's table with all fields (78 MB) or only the needed ones (37 MB).

We wrote the questions; none has a join, which DuckDB is made for. The first two lines of `results.jsonl` are single runs of
`run.py` with an earlier compiler, and are left out here.

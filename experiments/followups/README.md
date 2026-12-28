# Follow-up questions without a load step

A database answers quickly once the file is loaded. Can a program that reads the raw file, and leaves the fields
it met on disk, be ahead at every point of a long series of questions?

**Short answer:** no, not at every point. It is ahead for the first 20 questions. At 35 it is level with the fastest form of DuckDB on the
JSON file and slightly behind it on the CSV. That form loads only the needed columns into memory and stays open. Sangam stays ahead of a DuckDB that loads everything.

`run.py` has 35 questions about each of two **real** files, asked one after another. They are **all of one kind**: group by one
field, one count, sum or maximum, print the top five. That suits kept fields well. Joins, distinct counts and percentiles aren't tried here. `bench/followups.py`
repeats them, in the original order twice and shuffled after that, and adds one line per repeat to `results.jsonl`.
Every contender answers the same questions in the same order, and the contenders take turns in a random order.

- **Sangam** starts with an empty store and reads the raw file; each question is a new process.
- **DuckDB 2.0.1** first loads the file into a table, which counts. After that it answers from a new process for
  each question (its own command line, or Python and its `duckdb` package), or from one process that stays open, where only
  the query counts.
- **DuckDB in memory** loads and answers in one process and writes nothing to disk, as in an open session. Its start isn't counted. We left this form
  out at first; [an automated review that we asked for](https://github.com/AdarshJ173/sangam/issues/6) pointed at it, and it is the fastest.
- **DuckDB, only the needed columns** loads just the fields that the 35 questions use, with their types given. Someone
  has to know all the questions beforehand. Its raw reads also get the types, and options that make them about three times faster
  on the JSON file than its defaults.

Seconds until question n is answered, load included: the median, with the fastest and slowest repeat in brackets.
Compiler 484e065, 2026-12-28, 4 cores, both files in the page cache.

**crates.io index, 936 MB JSON**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions | 20 questions | 35 questions |
|---|--:|--:|--:|--:|--:|--:|
| **Sangam**, a process each | 0.15 (0.14–0.27) | 0.29 (0.26–0.34) | 0.47 (0.30–0.60) | 0.58 (0.46–0.73) | 0.90 (0.65–0.98) | 1.17 (1.14–1.23) |
| DuckDB, only the needed columns, in memory, kept open | 0.90 (0.81–0.93) | 0.92 (0.82–0.94) | 0.94 (0.84–0.98) | 1.00 (0.86–1.02) | 1.09 (1.01–1.10) | 1.21 (1.14–1.24) |
| DuckDB, in memory, kept open | 3.09 (2.99–3.45) | 3.10 (3.00–3.46) | 3.12 (3.03–3.58) | 3.17 (3.06–3.62) | 3.33 (3.16–3.70) | 3.45 (3.35–3.85) |
| DuckDB, only the needed columns, kept open | 1.53 (1.46–1.65) | 1.54 (1.47–1.67) | 1.55 (1.48–1.70) | 1.61 (1.54–1.73) | 1.71 (1.65–1.82) | 1.82 (1.76–1.92) |
| DuckDB, kept open | 4.92 (4.07–6.86) | 4.93 (4.07–6.86) | 4.99 (4.08–6.87) | 5.02 (4.14–6.93) | 5.11 (4.28–7.06) | 5.27 (4.40–7.16) |
| DuckDB, only the needed columns, a process each | 1.59 (1.44–1.74) | 1.68 (1.51–1.82) | 1.93 (1.75–2.07) | 2.38 (2.18–2.49) | 3.24 (3.08–3.39) | 4.49 (4.31–4.62) |
| DuckDB, a process each | 4.77 (4.32–6.05) | 4.84 (4.42–6.15) | 5.08 (4.63–6.52) | 5.52 (5.03–7.07) | 6.36 (5.92–8.01) | 7.59 (7.18–9.41) |
| DuckDB from Python, a process each | 5.06 (4.28–6.98) | 5.20 (4.47–7.13) | 5.67 (5.05–7.70) | 6.45 (5.94–8.46) | 8.13 (7.57–10.09) | 10.65 (10.11–12.65) |
| DuckDB on the raw file, no load | 0.47 (0.43–0.67) | 0.94 (0.89–1.11) | 2.40 (2.28–2.58) | 4.61 (4.44–5.04) | 9.48 (8.93–9.66) | 16.21 (15.32–16.69) |

Median question: Sangam 15.9 ms, DuckDB kept open 4.5 ms, its command line 82 ms, on the raw file 459 ms.
Loading: 4.91 s, only the needed columns 1.50 s. On disk: Sangam 87 MB, DuckDB 78 MB, only the needed columns 37 MB.

**Our World in Data COVID, 98 MB CSV**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions | 20 questions | 35 questions |
|---|--:|--:|--:|--:|--:|--:|
| **Sangam**, a process each | 0.02 (0.02–0.03) | 0.03 (0.03–0.04) | 0.08 (0.08–0.09) | 0.16 (0.15–0.17) | 0.30 (0.28–0.33) | 0.50 (0.48–0.58) |
| DuckDB, only the needed columns, in memory, kept open | 0.33 (0.28–0.35) | 0.33 (0.29–0.37) | 0.35 (0.30–0.38) | 0.37 (0.32–0.40) | 0.40 (0.36–0.46) | 0.46 (0.41–0.51) |
| DuckDB, in memory, kept open | 0.63 (0.59–0.76) | 0.63 (0.60–0.76) | 0.65 (0.61–0.77) | 0.67 (0.63–0.79) | 0.71 (0.67–0.85) | 0.77 (0.73–0.91) |
| DuckDB, only the needed columns, kept open | 0.68 (0.65–0.76) | 0.68 (0.65–0.77) | 0.69 (0.67–0.77) | 0.70 (0.69–0.79) | 0.74 (0.71–0.82) | 0.78 (0.74–0.86) |
| DuckDB, kept open | 1.26 (1.18–1.51) | 1.27 (1.18–1.52) | 1.28 (1.20–1.53) | 1.29 (1.22–1.54) | 1.32 (1.24–1.58) | 1.35 (1.27–1.61) |
| DuckDB, only the needed columns, a process each | 0.72 (0.68–0.78) | 0.79 (0.75–0.84) | 0.98 (0.95–1.03) | 1.30 (1.27–1.40) | 1.95 (1.92–2.16) | 2.99 (2.87–3.23) |
| DuckDB, a process each | 1.34 (1.23–1.56) | 1.41 (1.30–1.66) | 1.62 (1.50–1.92) | 1.96 (1.80–2.34) | 2.63 (2.43–3.15) | 3.67 (3.38–4.37) |
| DuckDB from Python, a process each | 1.33 (1.25–1.68) | 1.46 (1.38–1.86) | 1.85 (1.77–2.36) | 2.50 (2.44–3.21) | 3.84 (3.76–4.73) | 5.86 (5.70–7.12) |
| DuckDB on the raw file, no load | 0.20 (0.19–0.27) | 0.41 (0.38–0.51) | 1.04 (0.98–1.15) | 2.09 (1.99–2.18) | 4.22 (3.95–4.41) | 7.34 (7.05–7.64) |

Median question: Sangam 13.9 ms, DuckDB kept open 2.3 ms, its command line 67 ms, on the raw file 206 ms.
Loading: 1.21 s, only the needed columns 0.66 s. On disk: Sangam 0 MB, DuckDB 29 MB, only the needed columns 11 MB.

- **The closest rival** has only the needed columns in memory. On the JSON file Sangam was ahead of it at 20 questions in every repeat, and at 35 in
  4 of 6: 1.17 s against 1.21, a tie. On the CSV it was ahead at 20 in every repeat and at 35 in 2 of 6: 0.50 s against 0.46.
- **After that DuckDB pulls away.** Each further question costs it 4 to 9 ms and Sangam, which starts a new process, 13 to 19. At the pace of the last
  15 questions the two meet at about question 40 on the JSON file and 31 on the CSV. With all columns loaded into memory they would meet at about
  270 and 64. Where the number is above 35 it is an estimate, not a run.
- **JSON:** the first two to four questions read the file, in about 0.1 to 0.15 s each, and keep its fields. In every repeat 31 of the 35 came
  from kept fields. A question about a rare field or a list reads the file again.
- **CSV:** nothing is kept at this size. Every question reads the raw file.
- **Disk:** Sangam's kept fields of the JSON file take 86 MB, more than DuckDB's table with all fields (78 MB) or only the needed ones (37 MB).

What Sangam has left here: it needs no session that stays open, no loading step and no list of the columns that will be needed.

We wrote the questions ourselves. `results.jsonl` also has older lines, without DuckDB in memory: single runs of `run.py`, and six repeats
each with compilers 80a560c and 484e065. The tables above leave them out.

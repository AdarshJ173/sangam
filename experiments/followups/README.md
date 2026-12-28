# Follow-up questions without a load step

A database answers quickly once the file is loaded. Can a program that reads the raw file, and leaves the fields
it met on disk, be ahead at every point of a long series of questions?

`run.py` asks 35 different questions one after another about each of two **real** files. Sangam starts with an
empty store and runs each question as a new process. DuckDB 2.0.1 loads the file into a table first, which counts,
and then answers from a new process each time (Python and its `duckdb` package; most of that time is their start)
or from one process that stays open, where only the query counts. Every answer is compared: 0 differ.

Total time so far, load included. One run, 2026-12-28, 4 cores, both files in the page cache:

| File | Questions | Sangam | DuckDB, a process each | DuckDB, kept open |
|---|---:|---:|---:|---:|
| crates.io index, 936 MB JSON | 1 | 0.27 s | 3.29 s | 3.18 s |
| crates.io index, 936 MB JSON | 2 | 0.48 s | 3.42 s | 3.18 s |
| crates.io index, 936 MB JSON | 5 | 0.74 s | 3.77 s | 3.19 s |
| crates.io index, 936 MB JSON | 10 | 0.82 s | 4.39 s | 3.24 s |
| crates.io index, 936 MB JSON | 20 | 1.10 s | 5.67 s | 3.37 s |
| crates.io index, 936 MB JSON | 35 | 1.29 s | 7.59 s | 3.46 s |
| Our World in Data COVID, 98 MB CSV | 1 | 0.02 s | 1.19 s | 1.07 s |
| Our World in Data COVID, 98 MB CSV | 2 | 0.03 s | 1.30 s | 1.07 s |
| Our World in Data COVID, 98 MB CSV | 5 | 0.07 s | 1.72 s | 1.08 s |
| Our World in Data COVID, 98 MB CSV | 10 | 0.14 s | 2.32 s | 1.09 s |
| Our World in Data COVID, 98 MB CSV | 20 | 0.29 s | 3.50 s | 1.11 s |
| Our World in Data COVID, 98 MB CSV | 35 | 0.49 s | 5.26 s | 1.14 s |

- **JSON:** the first question takes 271 ms and the second, which also keeps the fields, 212 ms. 31 of the 35 came from kept
  fields, most of them in 8 to 14 ms. The third and the seventeenth read the file again, for a rare field and for a list.
- **Disk:** 81 MB for Sangam's kept fields of the JSON file, 78 MB for DuckDB's table with all fields.
- **CSV:** nothing is kept at this size. Reading the raw file takes 9 to 29 ms a question.

What this doesn't say: a query alone is faster in an open DuckDB (about 2 to 5 ms for most of these) than a new
Sangam process, so an open DuckDB catches up: at this pace after roughly 350 questions on the JSON file and 95 on the CSV. Loading only the needed columns would
shorten its load, for someone who knows the questions beforehand. We wrote the questions; none has a join.

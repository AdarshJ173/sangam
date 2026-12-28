# Round 4: Sangam, DuckDB and Python on files of several GB, with follow-up questions

Written before any run, on 2026-12-28. Results will be added below the line, whatever they are.

**Question.** Sangam's purpose is now answering questions over big raw files. Is an agent better off with it than
with DuckDB, which it already knows, or with Python?

**Pass mark.** Sangam passes if both hold:
1. at least as many right answers as the better of the other two;
2. a lower median time from start to finish of a run than each of the other two.

Anything else is a fail, and will be called one. Results are also given per file, but the mark is on all runs.

**Data.** `crates.jsonl`, 7.2 GB, 4,277,250 lines: Rust's whole package index
([rust-lang/crates.io-index](https://github.com/rust-lang/crates.io-index) at `e53b016d028a`, every file joined in path order).
`gitlog.txt`, 1.3 GB, 30,199,944 lines: `git log --date=iso` of the Linux kernel at `a79543c10b20`. Both are real and public.

**Sessions.** One run is a fresh agent with one file and five questions (`questions/H` for the index, `questions/I`
for the log), each building on the one before, as a person would ask them. The agent opens a question only
after it has saved the answer to the one before; transcripts are checked for that. `answers/` comes from
`reference.py` (Python), and `second.sh` gets the same ten with DuckDB (index) and awk (log), byte for byte.

**Runs.** 2 files x 3 tools x 3 repeats = 18 fresh agents, 30 answers for each tool. Two run at a time, on
different files: a Sangam run beside a DuckDB run, and a Python run beside a Python run, because Python on all
cores would slow the others. 4 cores, 15 GB of memory, files already in memory where they fit.

**Tools.** Sangam with its skill file, at the commit named in the results. DuckDB 2.0.1, its own command line, no
extra instructions; it may keep a database file, which suits follow-up questions. Sangam's store of earlier
results is its own for each run and empty at the start, as is DuckDB's folder. Python 3.13, standard library.
The same wording and rules for all three.

**Measures.** Right answers (line for line), time per run, turns, tokens as the harness reports them, failed
program runs, seconds spent in programs.

**Limits known now.** Two files, ten questions, three repeats, one Claude model. The log is free text with records over
several lines, which SQL isn't made for; the index is regular JSON, which DuckDB reads natively. The questions
were written by the people who make Sangam, after seeing the files and before trying any of the three on them,
apart from the two methods that made the answers.

---

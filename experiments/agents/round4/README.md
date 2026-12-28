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
# Results: passed

| | Pass mark | Sangam | DuckDB | Python |
|---|---|---|---|---|
| right answers | at least the better rival's | **30 of 30** | 30 of 30 | 30 of 30 |
| median time of a run | lower than each rival's | **66 s** | 130 s | 130 s |

Both conditions hold. This was Sangam at commit `d9f70f8`, before fields were kept on disk and before the shorter
forms; round 5 repeats the test with the newer one, on new questions. `results.csv` has every run, `runs/` every transcript.

| median per run | Sangam | DuckDB | Python |
|---|---|---|---|
| package index, 7.2 GB | 75 s | 96 s | 311 s |
| kernel log, 1.3 GB | 60 s | 159 s | 95 s |
| all, mean instead of median | 84 s | 129 s | 176 s |
| seconds spent in programs | 15 | 60 | 70 |
| turns | 8.5 | 11 | 8.5 |
| tokens | 157k | 158k | 152k |
| failed program runs, all together | 0 of 35 | 12 of 53 | 1 of 37 |

**Where the gap comes from.** On the index all three needed about the same number of turns; what differs is how long
the programs took. On the log, DuckDB lost to its reader: the log has 235 lines that aren't valid UTF-8, and all 12 failed runs
were attempts to load it. After that its follow-ups were quick. On the index alone, DuckDB is close: 96 s against 75 s.

**What speaks against reading too much into this**
- Three runs per tool and file. On the index the ranges overlap (Sangam 60, 75, 187; DuckDB 75, 96, 105), and Sangam's
  *mean* there is worse, 107 s against 92 s. The 187 s run holds 120 s of a stray `cat` that the agent typed by itself
  and that waited for input until the time limit. The run counts as it is.
- The log is free text, a poor fit for SQL. That was said before the runs, and it is half the test.
- The Sangam agents had a guide written by us. DuckDB's and Python's had none, since the model knows both.
- Tokens don't improve. The guide itself costs about as much as the shorter programs save.

**Slips, all kept in**
- One Sangam agent opened question 3 before it noticed and corrected its answer to question 2.
- One Python agent listed the questions folder first (names only). In the other runs each question was opened in order.
- One DuckDB agent piped the log through `grep` first, another ran `tail` once.
- `program_seconds_alone` is empty: replaying DuckDB's calls against databases that already exist wouldn't time the same work.
  The seconds in the run were taken while a second agent worked on the other file.

**Found in Sangam.** In a regex, `.` doesn't match a byte that isn't valid UTF-8, so 97 of 1.5 million authors went missing
without an error for two of three agents. They noticed and used `split`. Fixed since (`odd_bytes` in `tests/suite.rs`).

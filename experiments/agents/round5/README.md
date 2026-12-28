# Round 5: a harder test, meant to be trusted either way

Written before any run, on 2026-12-28. Results will be added below the line, whatever they are.

Round 4 passed, with weak spots: three runs per cell, half of it on free text where SQL is out of place, a guide for
Sangam and none for DuckDB, and questions written by Sangam's makers. This round removes each of those.

**Question.** Is an agent that has follow-up questions about big raw files better off with today's Sangam than with
DuckDB or Python?

**Pass mark.** Sangam passes if, over all runs, all three hold against *each* of the other two:
1. at least as many right answers;
2. a lower **median** time from start to finish of a run;
3. a lower **mean** time from start to finish of a run.

The same three are also judged on the two structured files alone (J and K), as a verdict of its own: that is SQL's home
ground. A miss in any of them is reported as a fail of that verdict, in the first lines of the results.

**Data**, new to this test, real and public, named in no guide:
- J: `cve.jsonl`, 1.7 GB, 454,812 lines: every record of the CVE list
  ([CVEProject/cvelistV5](https://github.com/CVEProject/cvelistV5) at `e56c2c18a842`), one per line, content unchanged. Nested JSON.
- K: 740 MB of CSV, 18.8 million pickups: Uber in New York 2014 and 2015, and the zone table, as released
  ([fivethirtyeight/uber-tlc-foil-response](https://github.com/fivethirtyeight/uber-tlc-foil-response) at `63bb878b76f4`).
  Two layouts, two date formats, and a zone table whose lines end in a bare carriage return.
- L: `chromium-log.txt`, 1.9 GB, 42.7 million lines: `git log --date=iso` of Chromium at `001644291770`. Free text.

**Questions.** Five per data set, `questions/`, each following from the one before. A fresh agent wrote them. It was told only that
the tools were unknown to it and saw nothing but the files. It answered them with Python (`writer/`). Three
other fresh agents, who saw the questions but not the answers, answered them with DuckDB and awk (`second/`).
All 15 answers agree byte for byte. After that, one sentence of K1 was made plainer (how the weekend is averaged); its answer
stayed the same. In `answers/L5.txt` the reviewers' addresses are hashed.

**Guides.** Sangam's skill file is the general one, as it stood at the commit below; it wasn't changed after the questions were seen, and
no question was tried in Sangam. DuckDB gets a guide of the same kind and size (14,442 bytes against 15,817), written by a fresh agent told to do
its best for DuckDB, who tried every example on data of its own and saw none of the files. Python gets no
guide, as before: the model knows it best of all.

**Runs.** 3 files x 3 tools x 5 repeats = 45 fresh agents, 75 answers for each tool, all of the same Claude model. Two at a time on
4 cores and 15 GB: a Sangam run beside a DuckDB run on another file, Python beside Python. The files are in memory. Each run has its own
folder, an empty store for Sangam and may keep a database for DuckDB. Questions are opened one at a time; transcripts are
checked for that and for the use of other tools. DuckDB agents may also use `tr`, as their guide suggests for odd bytes.

**Versions.** Sangam at commit `f54366f`, DuckDB 2.0.1, Python 3.13 with its standard library.

**What counts.** A run counts as it ends, slow or wrong. Only a run that the harness itself breaks off is repeated, and that will
be said. Measured as before: right answers line for line, time, turns, tokens, program runs, failed ones, seconds in programs.

**Limits known now.** Three files, one Claude model, one machine. Sangam is new to the model while it has seen a great deal of
DuckDB and Python. A person at a keyboard may fare differently.

---
# Results: level with DuckDB, ahead of Python

**Verdict on all files: passed, by a margin that means little.** Sangam's median and mean are the lowest, but its lead in the mean
(82 s against 85) exists only because one DuckDB agent lost about 120 s to a stray `cat` that waited for input. Without those 120 s DuckDB's mean is
77 s, and Sangam would have failed. We count the run as it is, as the plan says, and don't claim a win over DuckDB from it.

**Verdict on the two structured files (J and K): failed.** DuckDB's median is 52 s and Sangam's is 69 s.

| all 45 runs | Sangam | DuckDB | Python |
|---|---:|---:|---:|
| right answers | 75 of 75 | 74 of 75 | 75 of 75 |
| median time of a run | 70 s | 83 s | 109 s |
| mean time of a run | 82 s | 85 s | 101 s |
| mean without the 120 s of the stray `cat` | 82 s | 77 s | 101 s |

| median (mean) by file, 5 runs each | Sangam | DuckDB | Python |
|---|---:|---:|---:|
| J, vulnerabilities, 1.7 GB of JSON | **70 s** (73) | 83 s (102; 78 without the `cat`) | 132 s (121) |
| K, Uber pickups, 740 MB of CSV | 61 s (63) | **41 s** (43) | 83 s (81) |
| L, Chromium's log, 1.9 GB of text | 127 s (110) | 107 s (111) | 109 s (**101**) |

| median per run | Sangam | DuckDB | Python |
|---|---:|---:|---:|
| seconds in programs | 7 | 13 | 49 |
| everything else: reading, thinking, writing | 61 | 54 | 51 |
| turns | 11 | 9 | 8 |
| tokens | 177k | 170k | 160k |
| failed program runs, all together | 22 of 159 | 18 of 115 | 0 of 98 |

**How sure is this?** Shuffling the labels within each file (20,000 times): the difference between Sangam and DuckDB over all files
could easily be chance (p = 0.14 for medians, 0.87 for means). DuckDB's lead on the CSV is real (p = 0.05 and 0.01), and so is Sangam's lead over Python on
the two structured files (0.01 and 0.01). Over all three files it is borderline (0.04 and 0.05), and on the log Python is no slower.

**What this says about round 4.** Its 66 s against 130 s didn't hold up. DuckDB's agents had no guide then, and all of their 12 failed runs
were attempts to load a log. With a guide, and on other files, DuckDB is about as quick.

**What decides the time now.** The agents, not the programs. Sangam's programs need half of DuckDB's time and a seventh of Python's, and the
agents give it back in turns: more failed runs, more looking around, longer programs. Faster programs won't change much here;
fewer surprises in the language will.

**What cost the Sangam agents time**
- `(a) // (b)` was silently read as a comment. It hit 5 of 15 runs: four printed wrong numbers first, one got a confusing error. All five
  noticed, so all answers came out right. That is luck as much as merit. (Issue 1; whole division has one meaning in newer versions.)
- `sangam look` took 45 to 53 s on the log in three of the five runs. Without it, all five would have taken 70 to 90 s.
- The column `Date/Time` could not be read by its name in any of the five runs on K, and the zone table, with its bare carriage returns, not at all.
  Agents fell back to `scan`, `lines` and `split`.
- `time()` doesn't know git's own date format (all five runs on L), and `{h: h, a: a}` with text only became a map (two runs).
- Each is a small program in `tests/found/`, or was until it was fixed.

**The one wrong answer.** J-duckdb-3 listed two vulnerabilities too many in question 5.

**Slips, all kept in**
- In seven runs a command printed the next question although the program for the current one had just failed: J-duckdb-3 and -4, K-duckdb-2 and -3,
  L-duckdb-2 and -4, L-sangam-5. All say so themselves, and the answers don't use it.
- J-duckdb-2 is the run with the stray `cat`, 218 s in all.
- Agents of all three used `cut`, `sed` or `grep` to shorten what a program had printed or to edit a program. L-sangam-4 once used `sort` and `uniq` to
  see which lines its program had skipped. No answer was computed with another tool.
- The last Python run (K-python-5) had the machine to itself, since 45 is odd.
- `program_seconds_alone` is empty, as in round 4.

In the transcripts, people's names and addresses from the data are masked by `mask.py`.

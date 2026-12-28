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

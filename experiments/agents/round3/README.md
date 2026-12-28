# Round 3: the same comparison on big files

Written before any run, on 2026-12-28. Results will be added below the line, whatever they are.

**Question.** Round 2 used files up to 14 MB, and the Sangam agents took nearly twice as long, because they wrote
more code. Does that change when the files are large enough for the running time to matter?

**Data.** `crates.jsonl`, 936 MB: Rust's package index, every eighth crate. `linux/`, 1.6 GB: the Linux kernel's
source, about 60,000 .c and .h files, with symbolic links and git's own folder taken out. `covid.csv`, 98 MB: Our World in
Data. Exact versions are in `bench/real/README.md`, and `bench/real/fetch.py` gets them.

**Tasks.** Nine in three sets (`tasks/E.md`, `F.md`, `G.md`), new for this round. Two contain a change of the
question after the first answer. `answers/` comes from `reference.py`; `second.sh` gets the same with awk, jq, grep and
SQLite, and they agree byte for byte.

**Runs.** 3 sets x 2 languages x 3 repeats = 18 fresh agents, six at a time, on a machine with 4 cores. Everything
else is as in round 2: same model, same wording, same rules. The skill file has changed since: it now says when
Python is the better choice, and shows whole JSON documents and dates. The compiler has changed too.

**Measures.** As in round 2, and the seconds each agent spent waiting for its programs, from the call log. Six agents
share four cores, so afterwards each run's final programs are timed again alone, three times.

**Limits known now.** 27 answers for each language, one model. These three files suit a tool that reads files
fast; round 2 is the other half of the picture and should be read beside it.

---

# Results

2026-12-28, 18 runs. Sangam and its skill file at commit b163c2c. Numbers per run: [results.csv](results.csv).
Full transcripts: [runs/](runs/).

| | Sangam | Python |
|---|---|---|
| Right answers, line for line | 27 of 27 | 27 of 27 |
| Seconds per run, median (range) | 38 (20-49) | 37 (27-104) |
| Turns per run, mean | 3.9 | 3.8 |
| Program runs that failed | 0 of 45 | 0 of 37 |
| Tokens per run, mean, as the harness reports them | 154,000 | 148,000 |
| The final programs alone, seconds per run, median | 1.9 | 9.3 |

| Median seconds per run | Sangam | Python | Programs alone, Sangam | Programs alone, Python |
|---|---|---|---|---|
| E, 936 MB of JSON | 38 | 65 | 1.9 | 33.0 |
| F, 65,549 source files | 45 | 31 | 2.3 | 2.1 |
| G, 98 MB CSV | 26 | 37 | 0.7 | 10.8 |

**What it says.** Overall the two are level: 38 seconds against 37. Sangam's programs ran several times faster,
and most of that never reached the total, because an agent spends its time thinking and writing. Sangam was
ahead where Python needs ten seconds or more (E and G), and behind on the source tree, where every Python agent
answered all three tasks with one program and one pass, on all cores.

**A fault of ours that hurt Python.** Our call recorder numbered calls by counting files, so programs started at
the same moment could take the same number. E-python-3 ran its four programs side by side, met this, and ran
them again one by one: its 104 seconds are too high. The run is kept; without it, Python's median is 36. The
recorder is fixed.

**A correction.** The first version of this page said 1.2 seconds for Sangam's programs alone. Sangam stores
results between runs, and that store answered part of the repeats. The figures above are without it. The
store was also shared between the agents' own runs; that can have saved a repeat at most about a second.

**What broke or was missing**
- `files("dir/**/*.[ch]")` matches nothing and says nothing (F-sangam-3).
- The skill file didn't say that a JSON null takes the field's default. All three E agents tested it.

**Not shown.** Nine tasks with one model. The files were already in memory, so a cold disk isn't measured. The
Python agents used several cores in some runs and one in others, by their own choice.

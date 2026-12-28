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

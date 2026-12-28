# Sangam

A small language for asking several questions of a big raw file, without loading it anywhere first: logs, JSON, CSV,
source trees, gzipped or not. It is for data work, by people and by AI agents who would otherwise write a throwaway script.

*Sangam* (संगम, సంగమం) is the place where rivers merge.

**Website: [adarshj173.github.io/sangam](https://adarshj173.github.io/sangam/)**, with interactive charts, a short guide and the whole story.

```python
by = {}
flow r in json("crates.jsonl", {name, yanked = false}):
    by[r.name].versions += 1
    if r.yanked:
        by[r.name].yanked += 1
for name, v in sorted(by.items(), key=lambda kv: (-kv[1].yanked, kv[0]))[:10]:
    print(name, v.yanked, v.versions)
```

**Who it is for.** Someone with a file of hundreds of megabytes or more, and questions that come one after
another, who doesn't want to load it or keep a session open first.

**Who it isn't for.** Everyday coding: of 423 published runs of coding agents, [1 read a file of 50 MB or
more](experiments/agent-time/RESULTS.md). Take DuckDB for joins, when you know which columns you need, or when a session
stays open anyway. Take Python for small files and for anything that needs a library.

`flow` runs its body on all cores. It may only *merge* into what is outside (`+=`, `max=`, `push`, `m[key].n += 1`),
and the compiler rejects anything else. So the answer is the same on any number of threads, and results can be kept
and used again piece by piece.

- **It reads like Python**, so that people and agents can write it at once. Braces work too.
- **An unknown file takes one command.** `sangam look FILE` reads all of it and shows its fields, types, gaps and values,
  and the loop that reads it: 936 MB of JSON in about a second. It is itself [written in Sangam](tools/look_json.sgm).
- **Nothing to build or load.** Our own compiler turns a program into x86-64 code in about a millisecond.
- **Follow-up questions are quick.** From the second question on, the fields that were read are kept on disk, along
  with small ones that nobody has asked for yet. Later programs, by other agents too, start from those.
- **Unchanged work isn't done twice.** Run a program again after a file has grown, and only the new part is read.
- **Mistakes are cheap.** Types are checked before anything runs, and most errors come with an edit that
  `sangam fix` can apply.
- **No surprises.** A program can't use the network or start other programs. It writes only to paths it names.

## Numbers

All on real public files, on 4 cores of a virtual machine, with the files already in memory.

| 35 questions of one kind in a row, load included | crates.io index, 936 MB of JSON | COVID table, 98 MB of CSV |
|---|---:|---:|
| Sangam, a new process for each | 1.17 s | 0.50 s |
| DuckDB kept open, only the columns that the questions need, in memory | 1.21 s | 0.46 s |
| DuckDB kept open, all columns, in memory | 3.45 s | 0.77 s |
| DuckDB, table on disk, a new process for each | 7.59 s | 3.67 s |
| DuckDB on the raw file, no load | 16.21 s | 7.34 s |

At 35 questions Sangam is level with the fastest DuckDB on the JSON file and slightly behind it on the CSV; at 20 it was ahead of it on both
(0.90 s against 1.09, 0.30 against 0.40). All 35 group by one field, count, add up or take the largest, and print the top five.
[Ten harder ones](experiments/harder/README.md) for each file, with joins, distinct counts and percentiles, were written down before anything was timed.
On the JSON file that DuckDB wins, 1.92 s against 2.65 after ten questions, having passed Sangam at the third to sixth. On the CSV the two are level, 0.30 s.
Medians of 6 runs on 2026-12-28, compiler 484e065; [method, spread and limits](experiments/followups/README.md). [bench/RESULTS.md](bench/RESULTS.md)
compares single jobs with twelve or so other tools, wins and losses alike.

| Fresh AI agents, five questions in a row on one file: median time of a run | Sangam | DuckDB | Python |
|---|---:|---:|---:|
| vulnerability list, 1.7 GB of JSON | 70 s | 83 s | 132 s |
| Uber pickups, 740 MB of CSV | 61 s | **41 s** | 83 s |
| Chromium's commit log, 1.9 GB of text | 127 s | 107 s | 109 s |
| all three: median, mean | 70 s, 82 s | 83 s, 85 s | 109 s, 101 s |
| right answers | 75 of 75 | 74 of 75 | 75 of 75 |

**For an agent, Sangam is level with DuckDB and ahead of Python.** On all three files its lead over DuckDB is within chance; on the CSV DuckDB is clearly
quicker, and it won on the two structured files together, 52 s against 69. Five runs for each tool and file, one model, Sangam `f54366f`. Sangam and DuckDB
each had a guide of the same size, Python none. An agent that saw only the files wrote the questions, and the pass mark was written down first.
[Every run, and what went wrong](experiments/agents/round5/README.md).

An [earlier test](experiments/agents/round4/README.md) looked better for Sangam: 75 s against DuckDB's 96 and Python's 311 on 7.2 GB of JSON, and
60 s against 159 and 95 on the Linux log. That was 3 runs each, one model, an older version, and only Sangam had a guide.

**Where it isn't better**

- A query in a DuckDB session that is already open takes 2 to 4 ms, a new Sangam program about 13. If you know which columns
  you will need and keep the session open, DuckDB passes Sangam at about question 40 on the JSON file and 31 on the CSV; if you load
  them all, at about 270 and 64. The numbers above 35 are estimates.
- On [small files](experiments/agents/round2/README.md) agents with Python finished sooner, 25 seconds against 46, and on one
  question about [large ones](experiments/agents/round3/README.md) the two were level.
- Blood, once compiled, ran the small web log faster, and ripgrep searches a source tree as fast with one short command.
  [All tools, all times](bench/RESULTS.md).
- Only Linux on x86-64 (any such processor; newer ones are faster). No libraries, no network, no charts, no windows. For those, use Python.

## Try it

Needs Rust to build, and nothing else.

```sh
cargo build --release
target/release/sangam run - <<'EOF'
words = {}
flow line in lines("README.md"):
    for w in line.split():
        words[w.lower()] += 1
for w, n in words.top(5):
    print(n, w)
EOF
```

`skill/install.sh` puts the command and a guide for agents where Claude Code and Codex look for them. That guide,
[skill/sangam/SKILL.md](skill/sangam/SKILL.md), is also the shortest full description of the language.

## Known problems

Development has paused, and these are open:

- [#21](https://github.com/AdarshJ173/sangam/issues/21): small points about the language, such as a list that mixes whole numbers and fractions.
- [#19](https://github.com/AdarshJ173/sangam/issues/19): what the name of a saved result covers. A random test now compares saved answers with fresh ones.
- There is no `None` and no `setdefault`; both stop with an error.
- Records in two lists or maps: some changes that Python allows stop with an error here.

[All open issues](https://github.com/AdarshJ173/sangam/issues)

## Licence

[MIT](LICENSE). The website's fonts, pieces of other projects quoted in the agents' transcripts, and the paper are [not covered by it](NOTICE.md).

## In this repository

- `src/`: the compiler and runtime. No dependencies.
- `docs/`: [why it is the way it is](docs/DESIGN.md), [what is kept on disk](docs/CACHE.md), [what came before](docs/PRIOR_ART.md).
- `bench/`: jobs, rivals and results. `experiments/`: what we tried, whether it worked or not.
- `tests/`: `cargo test`.

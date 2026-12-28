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

**Who it is for.** Someone with a file of hundreds of megabytes or more, and questions that come one after another: a log
that SQL can't read, or JSON whose fields nobody knows yet.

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
Medians of 6 runs on 2026-12-28, compiler 484e065; [method, spread and limits](experiments/followups/README.md). [bench/RESULTS.md](bench/RESULTS.md)
compares single jobs with twelve or so other tools, wins and losses alike.

| Fresh AI agents, five questions in a row on one file | Sangam | DuckDB | Python |
|---|---:|---:|---:|
| right answers | 30 of 30 | 30 of 30 | 30 of 30 |
| median time of a run | 66 s | 130 s | 130 s |
| … package index, 7.2 GB of JSON | 75 s | 96 s | 311 s |
| … Linux commit log, 1.3 GB of text | 60 s | 159 s | 95 s |

18 agents of one model, with the pass mark written down first; [every run](experiments/agents/round4/README.md). On the package
index Sangam's mean was worse than DuckDB's, 107 seconds against 92. The log is free text, which SQL isn't made for. The agents
with Sangam had its guide, and it saved time but no tokens.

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

## Licence

[MIT](LICENSE). The website's fonts, pieces of other projects quoted in the agents' transcripts, and the paper are [not covered by it](NOTICE.md).

## In this repository

- `src/`: the compiler and runtime. No dependencies.
- `docs/`: [why it is the way it is](docs/DESIGN.md), [what is kept on disk](docs/CACHE.md), [what came before](docs/PRIOR_ART.md).
- `bench/`: jobs, rivals and results. `experiments/`: what we tried, whether it worked or not.
- `tests/`: `cargo test`.

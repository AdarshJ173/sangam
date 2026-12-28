# Sangam

A small language for asking questions about big raw files: JSON, CSV, logs, source trees, gzipped or not. It is
made for coding agents, and for people who would otherwise write a throwaway script.

*Sangam* (संगम, సంగమం) is the place where rivers merge.

```rust
var by = {}
flow r in json("crates.jsonl", {name, yanked = false}) {
    by[r.name].versions += 1
    if r.yanked { by[r.name].yanked += 1 }
}
for name, v in by.sorted(by: -it.yanked, key).first(10) { print(name, v.yanked, v.versions) }
```

`flow` runs its body on all cores. It may only *merge* into what is outside (`+=`, `max=`, `push`, `m[key].n += 1`),
and the compiler rejects anything else. So the answer is the same on any number of threads, and results can be kept
and used again piece by piece.

- **Nothing to build or load.** Our own compiler turns a program into x86-64 code in about a millisecond.
- **Follow-up questions are quick.** From the second question on, the fields that were read are kept on disk, along
  with small ones that nobody has asked for yet. Later programs, by other agents too, start from those.
- **Unchanged work isn't done twice.** Run a program again after a file has grown, and only the new part is read.
- **Mistakes are cheap.** Types are checked before anything runs, and most errors come with an edit that
  `sangam fix` can apply.
- **No surprises.** A program can't use the network or start other programs. It writes only to paths it names.

## Numbers

All on real public files, on 4 cores of a virtual machine, with the files already in memory.

| 35 different questions in a row, each a new process | Sangam | DuckDB, with its load | DuckDB, one open session |
|---|---:|---:|---:|
| crates.io index, 936 MB of JSON | 1.3 s | 7.6 s | 3.5 s |
| Our World in Data COVID, 98 MB of CSV | 0.5 s | 5.3 s | 1.1 s |

One run, 2026-12-28; [method and limits](experiments/followups/README.md). [bench/RESULTS.md](bench/RESULTS.md)
compares single jobs with twelve or so other tools, wins and losses alike.

**Where it isn't better**

- A query in a DuckDB session that is already open takes 2 to 5 ms, a new Sangam program about 10. After enough
  questions (about 350 on the JSON file, 95 on the CSV) DuckDB is ahead.
- In our tests with real agents, Sangam wasn't faster overall. On [small files](experiments/agents/round2/README.md) the agents with
  Python finished sooner, 25 seconds against 46. On [large ones](experiments/agents/round3/README.md) the two were level. The language has become
  shorter since; that hasn't been tested with agents yet.
- Ripgrep was faster at searching a source tree when we last compared all tools, and Blood, once compiled, at reading CSV.
- Only Linux on x86-64. No libraries, no network, no charts, no windows. For those, use Python.

## Try it

Needs Rust to build, and nothing else.

```sh
cargo build --release
target/release/sangam run - <<'EOF'
var words = {}
flow line in lines("README.md") { for w in line.words() { words[w.lower()] += 1 } }
for w, n in words.top(5) { print(n, w) }
EOF
```

`skill/install.sh` puts the command and a guide for agents where Claude Code and Codex look for them. That guide,
[skill/sangam/SKILL.md](skill/sangam/SKILL.md), is also the shortest full description of the language.

## In this repository

- `src/`: the compiler and runtime. No dependencies.
- `docs/`: [why it is the way it is](docs/DESIGN.md), [what is kept on disk](docs/CACHE.md), [what came before](docs/PRIOR_ART.md).
- `bench/`: jobs, rivals and results. `experiments/`: what we tried, whether it worked or not.
- `tests/`: `cargo test`.

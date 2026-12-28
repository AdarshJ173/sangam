# What exists, and where the gap is

Read on 2026-12-28 from each project's own repository or paper. Numbers in this file are the
authors' claims unless a line says that we ran them.

## Languages built with agents in mind

**Blood** (github.com/anomalyco/blood, MIT, pre-alpha). Native code through LLVM/Clang, plus
WebAssembly. Functions list the services they use (`needs { std.sys.Fs }`) and tests swap them with
`provide`. `blood check` reuses earlier results and `blood test` skips tests whose results can't have
changed. Large standard library, and command-line tools such as `bjq` and `bgrep` written in it.
*What it gets right:* the edit-check-test loop is the product.
*What it leaves:* it reuses **checks and tests**, not **runs**. Change the last line of a script that
scans 2 GB and the 2 GB are scanned again.

**Rattle** (github.com/anthropics/rattle, Apache 2.0, research preview). Rust-like with contracts whose
proofs go down to x86 bytes. *What it gets right:* a wrong program doesn't build. *What it leaves:* the
cost of proof only pays for code that lives a long time. Most programs an agent writes don't.

**ilo** (crates.io `ilo`). Very terse prefix syntax to save tokens, Cranelift back end.
*What it leaves:* run-time work and data are out of its focus.

## Languages whose ideas we take

| From | Idea | What we change |
|---|---|---|
| Rust | immutability by default, precise errors with a suggested edit | no ownership rules to learn; values never alias |
| Sawzall (Pike et al., 2005) | per-record code that can only *emit to aggregators* | an ordinary loop with ordinary `+=`, in a general language |
| Dex (Paszke et al., 2021) | an `Accum` effect: state you can only add to makes a loop parallel | no effect types to write; the compiler finds the merges |
| Cilk reducers, OpenMP and Chapel reductions | per-worker views merged in order | the compiler rejects a loop that isn't safe instead of trusting an annotation |
| ISPC (Pharr and Mark, 2012) | one program, many lanes | applied to loops the merge rule has already proved independent |
| HyPer / Umbra, copy-and-patch, TCC | compile in microseconds so that compile time stops mattering | |

## Reusing earlier runs

This part is **not** a new idea, and we don't claim it is.

- **IncPy** (Guo and Engler, ISSTA 2011) memoises Python functions on disk automatically.
- **DryadInc / Incoop / Nectar** reuse map-reduce stages when input grows.
- **Incr** (OSDI 2026) does it for unmodified shell scripts, by tracing effects.
- **Chordata** (arXiv 2603.19560) does it for an interpreter in live programming.
- **Unison** caches test results by content hash.

They have to *discover* at run time what a piece of work depends on, or they work at the size of a whole
command, function or stage.

## Sharing work between agents

Also old, inside databases:

- **QPipe** (SIGMOD 2005), **shared and cooperative scans** (VLDB 2007, 2008), **SharedDB** (2012) and
  **GraftDB** (arXiv 2606.04303) let concurrent queries share one pass or one hash table.
- **NoDB** (SIGMOD 2012) and **ReCache** (VLDB 2017) query raw CSV and JSON files and keep the parsed
  columns that earlier queries needed.

All of them are one server that every query is sent to. Agents don't share a server: each one starts
its own short process, often in its own language. What we want to test is whether the same sharing works
between **separate processes that never talk to each other**, through files alone, with no server to
start and nothing for the agent to know about.

## The gap

An agent's typical program is written, run once or a few times with small edits, and thrown away. For
that program:

- Rust, C, Blood and Go run fast but the compiler often takes longer than the job.
- Python, jq and awk start at once and then run slowly on one core.
- None of them remember the last run when one line changes or the log grows.

We found no language that removes all three costs with one rule. If you know one, open an issue and
this page will be corrected.

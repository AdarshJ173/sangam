# Result: no-go

2026-12-28. The bar is in [PROTOCOL.md](PROTOCOL.md), written before the data was read. Raw output is in
[results/](results/), with the exact version of every source.

**Running agents' own Python on Sangam's engine isn't worth building.** Many scripts would fit, but they take
almost no time. If every one of them became free, the user would wait less than half a percent less.

| | Bar | Measured | |
|---|---|---|---|
| G1, scripts that could fit | at least 30% in every source with 50 or more scripts | 25.5%, 34.5%, 52.0%, 57.0% | **missed** in one of four |
| G2, wait saved if they took no time | at least 5% in real people's sessions | 0.39% and 0.00% | **missed** by more than 10 times |

Both are upper bounds, so a real version would do worse.

## G1: what the scripts are

5,209 inline Python scripts, in 540 whole runs and 14 session pieces.

| Source | Runs | Scripts | Imports the project or a package | Other programs, network, rarer modules, `exec` | Could fit | of which edit files |
|---|---:|---:|---:|---:|---:|---:|
| B, people's Claude Code sessions (pieces) | 14 | 3 | 0 | 0 | 3 | 1 |
| C, OpenHands, Sonnet 4, Terminal-Bench | 66 | 139 | 60.4% | 2.2% | 34.5% | 5.0% |
| D, one developer's Claude Code sessions | 41 | 24 | 83.3% | 16.7% | 0.0% | 0.0% |
| E1, Codex, GPT-6.3, 12 large repositories | 84 | 1,074 | 31.0% | 16.8% | 52.0% | 48.2% |
| E2, mini-swe-agent, SWE-bench | 232 | 2,032 | 71.3% | 3.0% | 25.5% | 20.4% |
| E3, Kimi K3 | 9 | 8 | 0.0% | 0.0% | 100% | 100% |
| E4, many agents, Terminal-Bench | 108 | 1,929 | 24.1% | 17.1% | 57.0% | 8.7% |

The rest of each row doesn't parse. Over all sources 2,236 scripts (42.9%) could fit. On repository work the
usual fitting script opens one source file, replaces some text and writes it back. The usual script that doesn't
fit imports the project to try something out, which only CPython can do.

## G2: the time

| Source | Wait | Model | Tools | Commands with fitting scripts | Each would have to take, to reach 5% |
|---|---:|---:|---:|---:|---:|
| B | 0.33 h | 70.7% | 29.3% | 0.39% | 29.4 s |
| C | 6.04 h | 67.0% | 33.0% | 0.09% | 22.7 s |
| D | 5.48 h | 44.9% | 55.1% | 0.00% | |
| E1 | 35.68 h | 74.7% | 25.3% | 5.27%, see below | 12.8 s |

They take nowhere near that long. In C, where a command held only the script, the median was 0.14 s and nine in ten
took under 0.66 s, the agent's own overhead included. We also ran the 76 different scripts that need no file from
outside, in a sandbox: 59 ran, one took more than 100 ms longer than an empty Python program, none took a second. The
other 17 stopped with an error.

**E1's 5.27% isn't the scripts.** It is the whole time of commands that hold a script and then run tests or a build:
6,253 of the 6,769 seconds are in those. At one full second per script, E1 would save 0.4%.

So the engine's strengths don't matter here. Starting 15 ms sooner, using every core and remembering a scan all need
work that lasts, and these scripts have none.

## What takes the time instead

In E1, which has the best clock, **tests are 52% and builds 31% of tool time**, together 21% of the whole wait. If they
took no time, a run would be 1.27 times as fast. That is the most any tool could gain there without touching the model.

**Saving the output of whole commands wouldn't help one agent.** Commands repeated word for word with no file changed
in between were at most 0.08% of the wait. Agents do rerun tests, but after an edit, so the reuse has to be finer: which
tests can this edit affect? That's a crowded field (pytest-testmon, `vitest --changed`, Blood for its own
language). TomasuLLM ([2609.38201](https://arxiv.org/abs/2609.38201)) starts likely tool calls early instead and reports runs 1.27
to 1.35 times as fast, for about twice the GPU time. We claim nothing new here.

This also bears on Sangam itself. The rerun of an unchanged command, one of its strong points, is rare in these runs. We
didn't measure how often agents read the same large file with *different* commands, or how several agents on one checkout
overlap.

## How far to trust this

- **High confidence** in G2's miss. It would take scripts 20 times slower than the slow ones we saw.
- **Moderate** in the exact shares of G1. The upper bound accepts modules that would take months to copy exactly.
- **People's sessions are thin:** 14 pieces and one developer's 41 sessions, 26 of them with a clock. Tool time there
  includes waiting for the person to allow a command, so D's shares by kind aren't reliable (one test command "took" 69
  minutes).
- **The big dataset wasn't used.** nvidia/Open-SWE-Traces (CC BY 4.0, 1.14 million rows) can't be opened from this machine,
  and its preview refused us for too many requests. We got 1 row, not 30. E2 is the same kind of task. B got 16 of its
  30 pieces, in the order drawn, and we stopped there.
- **E1's clock** gives 0 ms for most commands that finish at once. That's why the bound uses seconds per script.
- **The extractor** misses about 2% of scripts, nearly all of them wrapped in JavaScript by one agent. We read a random 14
  by hand and all were in the right class.
- **Other work could differ.** These are coding runs. Data analysis on large files is where Sangam's engine is fast, and it
  isn't in this sample.
- Of the related systems, we opened Monty's page and TomasuLLM. Incr, IncPy and Codon weren't checked again, because a
  no-go claims nothing against them.

## Doing it again

`extract.py` turns each archive into one line per tool call; `classify.py`, `timing.py`, `repeats.py` and `runtime.py` print
the files in `results/`. Nothing from the archives is copied here: some have no licence and some ask to be kept out
of training data.

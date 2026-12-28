# Where an agent's machine time could be saved

2026-12-28. Marks in [PROTOCOL.md](PROTOCOL.md), set first. Raw output in [results/](results/). Nothing was built.

| Question | Mark | Measured | |
|---|---|---|---|
| 1. Tests rerun for nothing | 5% of the wait left over after existing tools | at most about 9%, more likely about 5%, for a perfect tool | **borderline, not worth it** |
| 2. Big files in coding runs | 10% of runs, or 5% of the wait | 1 of 423 runs; at most 1.8% of the wait | **missed** |
| 3. Big files in data analysis runs | the same | 128 of 237 gene data runs; 12 of 30 Kaggle runs | **met**, but mostly not text |

The surprise is in question 3: **61% of data analysis scripts begin with the same steps as an earlier script in the same run**,
loading the data included.

## 1. Tests

In the 84 Codex sessions (E1), commands that run tests are 14.4% of the wait: 10.3% whole-suite runs, 4.1% runs that the
agent had already narrowed to some tests.

We measured one repository exactly, SQLAlchemy, the one with the most test time. We ran its 29,000 tests at the matching version
(2.1.10), recorded which lines each one runs, and took 304 different changes from the diffs the agents printed.

| Changes since the last run | Suite time a perfect selector must run | By pytest-testmon's rule (whole functions) |
|---:|---:|---:|
| 1 | 7% on average | 38% |
| 3 | 22% | 67% |
| 10 | 29% | 93% |
| 23, about what lay between two whole-suite runs | 49% | 100% |

So a perfect selector would halve the whole-suite runs, and today's rule would save nothing on them. Carried over to all 12 repositories,
which is a guess, that is about 5% of the wait. Counting every narrowed run as wasted too, the most generous reading, gives
about 9%. A perfect selector can't be built: a line that runs at import, or a new line, can change tests that never ran it.

On paper that touches the mark. In practice a real tool lands below it, in a field that has several already.

Limits: `testmon` itself wasn't run; its rule was applied to our recording. A change outside any function counts as touching
every test under that rule and none for the perfect selector. Test commands often build first, and that time is in the 14.4%.

## 2. Big files in coding runs

Files of 50 MB or more that a command read:

| Source | Runs | Runs with a big file | Tasks | Wait in commands that search, read or name data files |
|---|---:|---:|---:|---:|
| C, OpenHands, Terminal-Bench | 66 | 1 (a 144 MB tar archive) | 1 of 57 | at most 1.0% |
| D, one developer | 41 | 0 | 0 | at most 0.1% |
| E1, Codex, large repositories | 84 | 0 | 0 of 12 | at most 1.8% |
| E2, SWE-bench | 232 | 0 | 0 | at most 1.3% |
| E4, Terminal-Bench, many agents | 108 | 51 | 3 of 26 | no clock |

E4 looks high because 56 of its runs are one task, which supplies CSV files of up to 160 MB. 49 of them read those, nearly all with three or more
commands. Counted by task it is 3 of 26, and that task is data work, not coding.

**A faster scan has no use in coding runs.** (High confidence.) Sizes are known only where the run printed them, so a few big files may be missed.

## 3. Data analysis runs

- **F**, [latchbio/scbench](https://github.com/latchbio/scbench) (Apache 2.0): every published run, 237, by 14 models on
  6 single-cell gene tasks, with a clock. All of them, so no draw was needed.
- **G**, [ispras/blackboard-swarm-automl](https://github.com/ispras/blackboard-swarm-automl): 30 runs on 10 Kaggle tasks, three agents working at once
  on the same files. No licence file and no clock.

In F, **tools are half the wait** (49.6%), and 94% of that is Python. 128 runs (54%) read a file of 77 MB to 1.6 GB, and 113 of them
did so with three or more different commands. But the files are binary (`.h5ad`) and the work is done by scipy and anndata, so
Sangam can't read the first and wouldn't replace the second.

In G, 12 of 30 runs (4 of 10 tasks) read text files of 275 MB to 5.7 GB, and in each case all three agents read the same one.
That fits Sangam best. How much of the time it is, nobody recorded, and training models probably takes far more.

### The same steps, again and again

Agents keep starting over. Over the 3,188 scripts in F that parse:

- 42% of statements already stood, word for word, in an earlier script of the same run.
- 61% of scripts open with the same steps as an earlier one, loading the data included.
- Those repeated steps cost **between 3.7% and 19.2%** of script and model time. The low figure prices each reload at the run's quickest
  loading script. The high one prices the steps at the faster of the two scripts that share them.
- It holds in five of the six tasks: at most 8%, 18%, 20%, 27% and 43%. In the sixth it is under 1%.

A tool that remembers those steps would leave the agent writing plain Python. It isn't a new idea: IncPy did it for people in 2011, and an open
Python session (Jupyter) avoids most of it. The claim to test is that agents don't use such sessions, so it has to work between separate
scripts. We don't know yet that the true figure is near the top of the range, or that it holds outside gene data.

**Next test, if any:** take those runs' own scripts, with their public data, and time the repeated opening steps directly. Go only if they are at least 10% of
the wait, and in a second field too.

## Doing it again

`bigfiles.py`, `repeated_steps.py`, `hunks.py` (changes from printed diffs), `ctxcov.py` (records which lines each test runs) and `impact.py`. They use
`../python/extract.py`. Versions: scbench `106726f`, blackboard-swarm-automl `ee876f7`, SQLAlchemy `rel_2_1_10`.

# Result: no-go. Remembering repeated steps would save about 1%, not 10%

Measured on 2026-12-28 against the mark in [PROTOCOL.md](PROTOCOL.md), which was pushed first. The mark was 10% of the wait
in both fields. Payments data misses it by a wide margin, so nothing gets built.

| | Payments, Sonnet | Payments, Haiku | Gene data |
|---|---|---|---|
| Sessions in the logs | 449 | 450 | 237 |
| Scripts that open with an earlier script's steps | 57% | 63% | 68% |
| The most those steps can have cost, from the logs | 6.8% | 6.8% | 19.9% |
| Repeated steps, timed in 40 rerun sessions | 1.7% | 2.3% | not possible |
| **Saved, after bringing the state back** | **1.3%** | **1.5%** | not possible |
| Saved by keeping one Python process alive | 5.1% | 5.6% | not possible |

"Of the wait" means the model's time plus the tools' time. The log rows divide by scripts plus model, slightly less, so they err high.

## Why so little

The agents do repeat themselves: more than half of their scripts. But reading 24 MB takes a fraction of a second, and the rest of the wait is
the model writing. A kept Python process saves more than a store does, because the imports (pandas mostly) cost more than the repeated
steps, and a store can't save those.

## What is weak here

- **The gene data could still pass.** Its ceiling is 19.9%, its floor 3.7%, and the truth can't be measured without the data. By task the ceiling runs from 0.8% to 42.6%. The mark asked for both fields, so this doesn't change the verdict.
- **A third of the payments scripts couldn't be rerun** (152 of 515): nearly all import a helper that needs the authors' own catalogue, and 2 passed 60 s.
  They are counted as if they saved what the others do. The 6.8% ceiling comes from the logs and includes them all.
- Some rerun scripts stopped with an error, such as a wrong column name. They were timed up to there. Whether they failed the same way in the
  original session wasn't checked.
- Up to four scripts ran at once on 4 cores. Shares of a script's own time are used, not seconds, which softens that.
- One data set of 24 MB. Bigger files repeat at a higher cost, but the logs with big text files (12 of 30 Kaggle runs) carry no clock.
- **One check differs from the protocol:** the logs alone had already failed this field, so the replay wasn't needed. It was run anyway, to have a real timing beside the estimate.

## What exists already

Read on their own pages, not tried. "No change" means the agent goes on writing separate plain scripts.

| Tool | Keeps | With no change by the agent |
|---|---|---|
| [joblib.Memory](https://joblib.readthedocs.io/en/stable/memory.html) | results of functions you decorate, on disk | nothing |
| [IncPy](https://www.usenix.org/legacy/event/tapp10/tech/full_papers/guo.pdf) (2010) | results of slow pure functions, unmodified scripts | functions only, and it is a changed Python 2.6 |
| [rote](https://pypi.org/project/rote/) (May 2026) | IncPy's idea on Python 3.12 and later, run as `rote run script.py` | functions only, over 1 s by default |
| [marimo](https://docs.marimo.io/api/caching/) | blocks you mark, or every cell with an experimental setting; [marimo pair](https://marimo.io/blog/marimo-pair) lets an agent work in a live notebook | nothing: the agent must work in a notebook |
| Jupyter kernels, through [agentnb](https://pypi.org/project/agentnb/0.1.0/) or [an MCP server](https://github.com/datalayer/jupyter-mcp-server) | everything in memory | nothing: the agent must send code to the kernel |
| [Incr](https://www.usenix.org/node/318456) (OSDI 2026) | results of steps in unmodified shell programs | whole commands; an edited inline script is a new command |

**What would be left for us:** agents load data in top-level lines, not in functions: 96% of payments scripts and 93% of gene data scripts do,
and only 11%, 17% and 6% define any function or class. From their pages, no tool above speeds that up unless the agent changes how it works. So the gap is real. It is
also small: about 1% here. And a kept kernel, which already exists, would save more for the price of one instruction to the agent.

## Run it again

`replay.py`, then `saved.py` on its output; `where.py` for top-level loading; `../agent-time/repeated_steps.py` for the logs. Sources: xorq-labs/bench-dabstep `8772161`
(baseline sessions), latchbio/scbench `106726f`, data files from EnvCommons/DABStep. Only counts are kept here. Python 3.13, pandas 3.1.2,
numpy 2.5.5, duckdb 2.0.1. Outputs: [results/from_logs.txt](results/from_logs.txt), [results/where.txt](results/where.txt), [results/replay.txt](results/replay.txt).

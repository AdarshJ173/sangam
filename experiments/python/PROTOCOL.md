# Can Sangam's engine run the Python that coding agents already write?

Written on 2026-12-28, **before** any script or timing was looked at. Later changes go under
"Changes", with the reason, and never move a threshold.

## The question

Agents write short Python and run it once. Suppose they keep doing exactly that, and a front end runs
the scripts it fully understands on Sangam's engine and passes everything else to CPython untouched.
Would enough scripts fit, and would a person running agents notice?

## Data

| | Source | Licence | Why | How it is sampled |
|---|---|---|---|---|
| A | [nvidia/Open-SWE-Traces](https://huggingface.co/datasets/nvidia/Open-SWE-Traces), 1.1 M runs | CC BY 4.0 | large, five agent harnesses, but benchmark tasks and no clock | rows drawn by a seeded generator (`sample.py`) from v1.2 and v2.0, the same number per harness |
| B | [trace-commons/agent-traces](https://huggingface.co/datasets/trace-commons/agent-traces), Claude Code sessions | CC BY 4.0 | real people's work, with a time on every event | every session, no selection |

The machine this runs on can't open huggingface.co directly, so rows are read through the Hugging Face
connector. It returns about the first 66,000 characters of a row in A. So **A is the opening part of each
run**, not whole runs, and nothing about whole runs or repeats is claimed from it.

All of it is untrusted text. It is parsed. Nothing from it runs outside a folder with no network and no
credentials.

## What is counted

A **script** is Python passed with `-c` or on standard input (`python - <<EOF`). Files the agent writes and
then runs are counted separately. `python -m pytest` and the like are commands, not scripts.

Each script gets the first class that applies:

1. **broken**: doesn't parse as Python 3.
2. **project**: imports the code being worked on, or any package outside the standard library.
3. **process**: starts other programs, uses the network, threads, signals.
4. **stdlib-other**: imports standard modules outside the common set below.
5. **dynamic**: `eval`, `exec`, `__import__`, `getattr` with a computed name, `globals`, metaclasses,
   decorators other than the standard ones, `async`.
6. **fits-write**: none of the above, and changes files.
7. **fits-read**: none of the above, and changes nothing.

Common set: `re json sys os os.path pathlib glob collections itertools functools math csv time datetime
string textwrap random statistics hashlib shutil io typing dataclasses operator bisect heapq base64
struct difflib fnmatch`. That is generous on purpose. Building all of it exactly is months of work.

So **fits = 6 + 7 is an upper bound**: no first version would reach it.

## Go or no-go

Go only if **both** hold, on the upper bound:

- **G1, coverage:** at least 30% of scripts fit, in A and in B.
- **G2, time:** if every script that fits took no time at all, the time the user waits (model time plus
  tool time, without the gaps where the agent waits for a person) would fall by at least 5% over all
  sessions of B together.

If an upper bound misses, a real version misses by more, so a miss is final. A pass isn't final: it only
earns a build, which must then show the same with real runs.

Why 5%: agents' waits vary by more than that from one run to the next, so less can't be noticed.

## Also measured, for what to do instead

For every shell command in B: the tool time by kind (tests, builds, search, file reads, git, installs,
Python scripts, waiting), how often a command is repeated exactly, and how often with no edit in between.

## Changes

- 2026-12-28, still before any script was read. The connector returns about 80,000 bytes per call, so the
  whole of B (57 MB) can't be fetched. B becomes 30 random 80,000-byte pieces of it (`SAMPLE.txt`),
  drawn so that each byte is equally likely. Two sources of **whole** runs with a clock are added, found
  on GitHub:
  - **C**, [li-boxuan/Terminal-bench-OpenHands-trajectories](https://github.com/li-boxuan/Terminal-bench-OpenHands-trajectories):
    every saved run, OpenHands with Claude Sonnet 4 on Terminal-Bench, July 2025. No licence file, so it
    is measured here and not copied.
  - **D**, the real Claude Code sessions kept as test data in
    [daaain/claude-code-log](https://github.com/daaain/claude-code-log) (MIT): one developer.

  G1 has to hold in A and in B, as before. G2 is now taken over B's pieces, C and D separately, and has to
  hold in **B or D** (real people's work); C, being a benchmark, can't pass it alone.
- 2026-12-28, after seeing how many scripts each source holds but none of their contents. B's 30 pieces
  hold only a handful of scripts (3 in the first 16), too few for a share. So whole, recent runs are added
  from every archive we could find on GitHub in a readable format, listed before counting:
  - **E1** [vulcanbench-gpt63-astra-frontier-v5-traces](https://github.com/morganlinton/vulcanbench-gpt63-astra-frontier-v5-traces):
    84 Codex CLI sessions, December 2026, start and end of each command in milliseconds.
  - **E2** mini-swe-agent on SWE-bench tasks: [deepseek-swebench-trajectories](https://github.com/Xiaoyue0808/deepseek-swebench-trajectories),
    [clb-72-deepseek-v4-flash-0731](https://github.com/Alex-cpu0814/clb-72-deepseek-v4-flash-0731),
    [clb-72-glm-5-high-bailian](https://github.com/Alex-cpu0814/clb-72-glm-5-high-bailian).
  - **E3** [TuChong-SWE-bench-Multilingual](https://github.com/tuchong-ai/TuChong-SWE-bench-Multilingual): 9 runs, Kimi K3.
  - **E4** Terminal-Bench runs of many agents and models: [traj-visualizer-site](https://github.com/crystalxyz/traj-visualizer-site),
    [critic-agent-eval](https://github.com/TusharBajaj07/critic-agent-eval).

  Left out: a chat persona's SWE-bench runs (Yuki), and archives that hold scores but no commands.
  Several of these ask to be kept out of training data, so nothing from them is copied into this repository;
  only counts are.

  G1 now has to hold in **every source with at least 50 scripts**. G2 is unchanged: benchmarks are reported
  beside real people's work and can't pass it alone.

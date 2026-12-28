# How long the programs are

Agents spend most of a run thinking and writing, not waiting for the program (`experiments/agents/round3`), so the
length of a program matters more than its speed. This compares the programs that agents wrote in round 3 with the
same answers in Sangam as it is now: types come from use (`var by = {}`), records need no declaration, a script
needs no `main`, maps sort themselves.

Characters per program; for the agents, the median of three runs:

| Task | Python, by agents | Sangam, by agents | Sangam now, by us |
|---|---:|---:|---:|
| E1 | 392 | 403 | 256 |
| E2a | 512 | 503 | 310 |
| E2b | 527 | 661 | 400 |
| E3 | 362 | 402 | 231 |
| G1 | 353 | 679 | 396 |
| G2a | 363 | 313 | 214 |
| G2b | 470 | 660 | 330 |
| G3 | 672 | 760 | 447 |
| Sum | 3651 | 4381 | 2584 |

All eight print the same bytes as round 3's reference answers.

**What this doesn't show.** We wrote the last column, knowing the language and the answers, and trying to be short;
the agents did neither. Whether agents write programs this short, and finish sooner, needs another round with them.
Python can be written shorter too. Run them from a folder where `data/` holds `crates.jsonl` and `covid.csv`.

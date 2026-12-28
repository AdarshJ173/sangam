# Raw results

One file for each run of a benchmark script, never edited by hand. Its name has the date, the kind of run and the
compiler's commit. `../table.py` builds `../RESULTS.md` from the files it is given; nothing in that table comes from elsewhere.
The 35 follow-up questions keep their raw results in `experiments/followups/results.jsonl`.

Every file starts with the same header:

| Field | |
|---|---|
| `kind` | `run` (one program at a time) or `swarm` (many at once) |
| `when`, `commit`, `compiler` | UTC time of the start, the repository's commit, and the commit that the Sangam binary was built from |
| `machine`, `cpu`, `cores`, `memory_mb`, `kernel` | our name for the machine, and what it is |
| `versions` | of every tool |

Files from before 80a560c lack `kind`, `machine`, `memory_mb` and `kernel`; they come from the same machine, `bench-1`.

**`run`** (`run.py`): `jobs.<job>.rows.<tool>.<what>` is a list with one entry for each repeat. `s` is seconds of wall time,
`cpu` processor seconds, `mb` peak memory, `failed` the reason if it failed.

| `what` | |
|---|---|
| `cold` | building with every cache empty |
| `rebuild` | building after a real edit |
| `run` | running what was built, or the script |
| `loop`, `report` | building and running after an edit of the part that reads the file, or of the part that prints |
| `again` | running unchanged once more |
| `series` | the program, then five edits one after another |
| `disk` | running with the input dropped from memory first (files named `disk` have little else) |
| `load` | loading the file into DuckDB (`ducktab` only) |

`disagree` lists each input for which tools printed different answers. `busy_before` is the share of the processor that
other work used just before the job, and `stolen` the time that the host gave to other virtual machines.

**`swarm`** (`swarm.py`): `rows` has one entry for each job, number of processes `n`, limit `cores` (0 is no limit) and `tool`.
Each of its `samples` has `total` seconds until the last process ended, the `median` process, `cpu` seconds of all together,
the largest `mb`, `read_mb` of all together, how many answers agree with most tools (`agrees`), and `failed` with `why`.
A tool that needs over 10 seconds, or fails, is run once.

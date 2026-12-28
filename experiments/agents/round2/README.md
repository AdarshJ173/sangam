# Round 2: the same tasks in Sangam and in Python

Written before any run, on 2026-12-28. Results will be added below the line, whatever they are.

**Question.** Does a coding agent that has never seen Sangam, given one skill file, solve everyday data tasks
as correctly and in as few turns as it does in Python, which it knows well?

**Tasks.** Twelve, in four sets of three (`tasks/A.md` logs, `B.md` CSV, `C.md` source code, `D.md` JSON), on real
public files. None was used in round 1. They were chosen to be ordinary and not to suit Sangam: they
include regular-expression work, clock arithmetic, a source-code question where Python has a parser in its
library, and a nested JSON file. The compiler and the skill file get no change that comes from these tasks
before the runs are done.

**Answers.** `answers/` comes from `reference.py`, and `second.sh` gets the same twelve with awk, jq, SQLite and
grep. They agree byte for byte.

**Runs.** One run is a fresh agent with one set. 4 sets x 2 languages x 3 repeats = 24 runs, 36 answers for each
language. Both languages run at the same time in each batch, and the order in which they start alternates. The agents are the same Claude model, started as helpers in Claude Code. The Sangam agents get the
skill file. The Python agents get no file, and only the standard library. Both may look at the data with ls,
head and wc, and compute only in their language.

**Measures.** An answer is right when the saved output equals `answers/` line for line, spaces at line ends
aside. Turns are the agent's model replies, tool calls are counted by the harness, and a failed run is a
program call that ends with an exit code other than 0. Time is the whole run by the clock. Also recorded:
the agents' tokens as the harness reports them. A run that breaks the rules is marked and kept.

**Limits known now.** One model, 12 tasks, 3 repeats. This can show a large difference and not a small one.
The person who built the tasks also works on Sangam. Python's training advantage is part of the
question and isn't corrected for.

**Data.** nginx logs: elastic/examples. `openstack.log`, `ssh2k.log`: logpai/loghub. `airports.csv`,
`countries.csv`: github.com/datasets. `vacc.csv`: Our World in Data. `npm-lock.json`: npm/cli, branch
`latest`, taken 2026-12-28. Flask 3.0.3 and Django 5.1.4 from PyPI, express 4.21.2 from npm.

---

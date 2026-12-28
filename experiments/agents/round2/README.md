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

# Results

2026-12-28, 24 runs. Sangam and its skill file at commit 4c078bb. Numbers per run: [results.csv](results.csv).
Full transcripts: [runs/](runs/). Scoring: `../score.py`.

| | Sangam | Python |
|---|---|---|
| Right answers, line for line | 35 of 36 | 34 of 36 |
| Turns per run, mean (range) | 4.8 (4-7) | 3.9 (3-5) |
| Program runs that failed | 4 of 61 | 0 of 43 |
| Seconds per run, median (range) | 46 (27-181) | 25 (21-36) |
| Tokens per run, mean, as the harness reports them | 158,000 | 150,000 |
| Program text per run, characters, mean | 4,900 | 2,200 |

Turns count the closing report. By set, mean turns Sangam / Python: logs 5.0 / 4.3, CSV 4.3 / 4.0, source
code 4.3 / 3.0, JSON 5.7 / 4.3.

**What it says.** Agents that had never seen Sangam got as many answers right as in Python. It cost them about
one more turn per three tasks and nearly twice the time, because they wrote about twice as much program.
**Python was the better choice for the agent on these tasks.** The files are small (the largest is 14 MB), so
running time hardly counts here: this says nothing about large files, where Sangam's case is.

**The three wrong answers are one flaw of ours.** Task D3 says "Order: day". Three agents, two of them in
Python, sorted the day as text, so 01/Jun comes before 17/May. All their lines are right. The wording allows
both readings; the scoring was fixed before the runs, so they stay marked wrong. Without D3, both languages
have 33 of 33.

**Where Sangam costs more**
- Source code (C1): Python has `ast` and needs about ten lines. The Sangam agents wrote a small tokenizer
  each time, up to a hundred lines, and got it right all three times.
- Patterns (A2): replacing hex ids and UUIDs is one regular expression in Python and three functions here.
- Dates (A3, D3): a helper for the clock and for month names every time.
- The four failed runs: a struct value without all its fields (twice, the same program), a read of a missing
  map key, a value computed and dropped.

**Rules.** D-sangam-2 looked at a file's layout with grep once, after its programs had run. D-sangam-1 started
the machine's own Python once with an empty program. Neither gave an answer; both runs are kept. In A-sangam-2
and D-sangam-3 a stray `cat` in the agent's own shell command waited 120 seconds, which is the top of the range
above; the median isn't moved by it.

**Not shown.** Three repeats of twelve tasks with one model can't tell 35 from 34, and other models may do worse
in a language they haven't seen.

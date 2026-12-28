# Round 6: the short guide against the long one

Written before any run, on 2026-12-28. Results will be added below the line, whatever they are.

Sangam now reads most of Python's own syntax. So its guide can be short: "write Python, with five differences"
(`skill/short/SKILL.md`, 5589 bytes). The long one shows eleven programs (`skill/sangam/SKILL.md`, 16951 bytes).

**Question.** Which guide should an agent get?

**Mark.** The short guide replaces the long one if, over all 15 runs of each, all of this holds:
1. at least as many right answers;
2. a median and a mean time of a run at most 5% above the long one's;
3. no more failed program runs, all together.

Otherwise the long one stays, and the results say which condition failed. Turns and tokens are reported beside it.

**Second question.** On small files agents with Sangam were slower than with Python in round 2, 46 s against 25. So Python
answers set M too. "As good as Python on small files" means at least as many right answers and a median no higher, for the guide that wins above.

**Data**, real and public, new to these tests:
- M, small files, five separate jobs: airports, airlines and routes of [OpenFlights](https://github.com/jpatokal/openflights) at `2e38b7b630b1`,
  [mledoze/countries](https://github.com/mledoze/countries) at `70e237449951`, a BlueGene/L log from [Loghub](https://github.com/logpai/loghub) at `dd61d0952749`,
  the source of [click](https://github.com/pallets/click) at `fb0a8e1a6283`. The largest is 2.3 MB.
- N, 198 MB of text, five questions in a row: `git log --date=iso` of [homebrew-core](https://github.com/Homebrew/homebrew-core) at `ce5207c77b0c`.
- P, 181 MB of JSON, five questions in a row: San Francisco's [land parcels](https://github.com/zemirco/sf-city-lots-json) as one GeoJSON document.

**Questions.** Written by a fresh agent that was told only that the tools were unknown to it. It answered them in Python (`writer/`); three others
answered them again without seeing the answers (`second/`). All 15 agree byte for byte. Two sentences were made plainer after their remarks
(M2: a language goes by its name; P3: one lot in all). No question was tried in Sangam, and neither guide was changed after the questions were seen
except for one point: that changing a copy is an error, which had just become true.

**Runs.** 3 sets x 2 guides x 5 repeats, and 5 Python runs on M: 35 fresh agents of the same Claude model. Up to four at a time, always
as many with the long guide as with the short one, on different sets. The files are small enough for that: a program needs a second or two at most.
For N and P a question is opened only after the one before is answered. For M the same rule holds, to keep the runs alike.

**Versions.** Sangam and both guides at commit `93d60fa`, Python 3.13 with its standard library.

**Limits known now.** Five runs per cell, one model. The guides are by the makers of Sangam. No DuckDB here: that was round 5.

---
# Results: the long guide stays

| all runs, 15 each | Mark for the short guide | Long | Short | |
|---|---|---:|---:|---|
| right answers | at least as many | 75 of 75 | 75 of 75 | holds |
| median time of a run | at most 5% more | 62 s | 65 s | holds, by a hair (4.7%) |
| mean time of a run | at most 5% more | 67 s | 64 s | holds |
| failed program runs | no more | **5 of 126** | **28 of 173** | **fails** |

The long guide's mean contains one run of 182 s, in which the agent's own stray `cat` waited 120 s for input. Without that it would be 59 s, and the short
guide would fail on the mean too. So the short guide saves nothing: 162k tokens against 166k, 13 turns against 11.

| median by set, 5 runs each | Long | Short | Python |
|---|---:|---:|---:|
| M, small files, five separate jobs | 57 s | 65 s | **40 s** |
| N, 198 MB of text | 62 s | **55 s** | |
| P, 181 MB of JSON | **62 s** | 68 s | |

**Small files: failed.** All three were right 25 times out of 25, but Python is quicker, 40 s against 57 with the better guide. Its programs ran at the first try
in all 27 runs. For small files use Python. That is what the guide has said since round 2, and it stays.

**Why the short guide fails more.** It says "write the Python you would write", and the agents did. What Sangam then refused:
- the first entry of a sorted map, `m.top(1)[0][0]` or `sorted(m.items(), ..)[0]`: 7 errors, five of the ten agents on M and P;
- a typed variable without `var`, `xs: [float] = []`: 5 errors, four agents;
- `csv(..., header: false)`, an argument that doesn't exist, for files without a header line: 5 errors;
- an empty map or array that nothing below fills, or fills where the compiler can't see it: 3 errors;
- `m.pop(k)` as a statement: 2 errors.

The long guide shows complete programs, and agents copied their forms. So the better way forward is to accept these forms, not to describe them. All are in
`tests/found/`. A later short guide for a language that takes them may do better; this test says nothing about that.

**Slips, all kept in.** N-long-2 is the run with the stray `cat`. In N-short-2, P-short-1 and P-long-3 the next question was printed although the program for the
current one had just failed. M-short-5 once counted files with `grep -c` to check an answer.
`program_seconds_alone` is empty; programs took 2 s of a run in the median, so there is nothing to win there.

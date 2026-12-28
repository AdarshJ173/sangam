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

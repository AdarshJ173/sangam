# Where could an agent's machine time be saved?

Written on 2026-12-28 before measuring. It follows the no-go in [../python/RESULTS.md](../python/RESULTS.md), uses the
same runs, and builds nothing. Later changes go under "Changes" and never move a mark.

"Wait" is the model's time plus the tools' time, as before.

## 1. Tests rerun for nothing

After an edit, how much test and build time goes to tests that the edit couldn't have affected?

- Source: E1, the 84 Codex sessions with a clock per command, on 12 public repositories.
- **Ceiling:** the time of every test command, less the time its affected tests need. An affected test is one
  whose code, or any project file it loads, changed since that test last passed. Where the affected share can't be worked
  out, the command counts as fully saved, so the ceiling is never too low.
- **What exists:** what the best free tool for that language already gets on the same command (pytest-testmon,
  `vitest --changed`, Gradle and Bazel caching, cargo's own rebuild rules), from running it where we can and
  from its documentation where we can't, marked as such.
- **Mark:** worth pursuing only if ceiling minus existing tools is **at least 5% of the wait**.

## 2. Big files

Do agents read data or log files big enough for speed to matter?

- Sources: all of them (B, C, D, E1 to E4).
- A file counts as **big** at 50 MB. Python reads and parses that in roughly a second, grep in a few hundredths.
- Sizes come from what the run itself shows (`ls -l`, `du`, `wc -c`, `stat`), since the files are gone. Files whose
  size never shows are counted apart as unknown.
- **Mark:** Sangam's strength is useful in agent work only if, in some source with 20 or more runs, **at least 10% of runs**
  scan a big file, **or** commands that scan data take **at least 5% of the wait**.
- **Read again:** of the files that count, how many are read by three or more different commands in one run.

## 3. Data analysis runs

The same measurements on a published set of agents doing data analysis, if one can be read from here: at least 20 runs, drawn
with a seed. Same marks.

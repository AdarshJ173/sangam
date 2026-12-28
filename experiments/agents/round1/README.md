# Round 1: can agents use Sangam from the skill file alone?

2026-12-28. Three agents, three tasks each, on real files. Each agent had the skill file and its tasks and
nothing else, and could compute only with Sangam. The purpose was to find what breaks, so there is no
comparison here. All three were the same Claude model, started as helpers in Claude Code.

| Run | Tasks | Right | Turns | Tool calls |
|---|---|---|---|---|
| [a](a.md) | sshd log, exceptions in Python source, Titanic CSV | 3 of 3 | 8 | 8 |
| [b](b.md) | nginx JSON log, package.json, nginx user agents | 3 of 3 | 4 | 4 |
| [c](c.md) | vaccination CSV, Apache errors, `unsafe` in Rust source | 3 of 3 | 8 | 10 |

The answers were checked afterwards with Python (`ast`, `csv`, `json` and `re`), and all nine agree. In run c,
two busiest hours are ties, which the agent said. The shell made the file list for its last task, because this
version could not list a directory tree.

Nine tasks and one try each say that it can be done, not how often.

## What broke

Each has a program in `tests/found/`.

1. Comparing an empty string with `""` crashed without a message. Runs a and c hit it, and most of their
   extra turns went there.
2. Under `src/*.rs`, line numbers ran on from file to file: 8076 in place of 231.
3. No `**`, no way to list files, no file name beside a match, no list as an argument.
4. JSON with unknown keys can't be read into a map.
5. Smaller: two statements on a line without `;`, `last()` without a number, `reads` before `->`.

## Data

`ssh2k.log`, `apache2k.log`: [loghub](https://github.com/logpai/loghub). `nginx.log`, `nginx.jsonl`:
[elastic/examples](https://github.com/elastic/examples). `vacc.csv`:
[Our World in Data](https://github.com/owid/covid-19-data). `titanic.csv`: datasciencedojo/datasets. Source
code: requests 2.32.3 from PyPI, express 4.21.2 from npm, ripgrep 14.1.1 from crates.io.

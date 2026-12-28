# What the licence doesn't cover

Sangam is under the [MIT licence](LICENSE). These parts of the repository are not, because they are someone else's or are kept apart:

| Where | What | Terms |
|---|---|---|
| `site/static/fonts/` | the website's fonts: Newsreader, Anek Latin, Commit Mono, Tiro Devanagari Hindi, Tiro Telugu | SIL Open Font License 1.1, each licence beside its font |
| `experiments/agents/*/runs/`, `experiments/agents/round1/` | transcripts of test agents. They quote pieces of the files that the agents read: the Linux kernel's source and history, Flask, Django, express, npm's lock file, public logs and tables | each piece keeps the terms of its project, for the kernel GPL-2.0 |
| `experiments/agents/*/answers/` and other results | figures worked out from public data. For the COVID table: Our World in Data | the source's terms; Our World in Data is CC BY 4.0 |
| `paper/` | the text, the figures and the PDF of the paper, with the fonts inside it | not licensed yet, all rights reserved. The scripts there are MIT |

The large input files of the benchmarks aren't in the repository. [bench/real/README.md](bench/real/README.md) names their sources and licences.

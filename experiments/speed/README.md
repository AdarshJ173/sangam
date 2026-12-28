# Speed: one line per try

Whole-process time of `sangam run`, compile included, cache off. Median, before and after on the same
machine in the same minutes: 4 virtual cores of an Intel Xeon (Sapphire Rapids) at 2.1 GHz. Inputs are
the ones `bench/run.py` uses. Rivals, where given, are optimised builds without their compile time.

| | Job | Try | Before | After | Kept |
|---|---|---|---|---|---|
| 1 | text search | The reader skips lines that can't match: when a loop over lines only acts on `line.contains("text")`, look for the text in the whole chunk, then find the line around it | 92 ms | 24 ms (Rust 40) | yes |

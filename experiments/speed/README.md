# Speed: one line per try

Whole-process time of `sangam run`, compile included, cache off. Median, before and after on the same
machine in the same minutes: 4 virtual cores of an Intel Xeon (Sapphire Rapids) at 2.1 GHz. Inputs are
the ones `bench/run.py` uses. Rivals, where given, are optimised builds without their compile time.

| | Job | Try | Before | After | Kept |
|---|---|---|---|---|---|
| 1 | text search | The reader skips lines that can't match: when a loop over lines only acts on `line.contains("text")`, look for the text in the whole chunk, then find the line around it | 92 ms | 24 ms (Rust 40) | yes |
| 2 | matrix product | Run `flow` bodies on up to 32 iterations at once (AVX-512): branches become masks, inner loops go on until no lane wants more. Anything odd, like an overflow or a bad index, drops the chunk and the scalar code redoes it. `p / n` and `p % n` of the loop's index are taken as row and column, so whole row pieces are read at once | 147 ms | 43 ms (C 51, Rust 61) | yes |
| 3 | Mandelbrot | the same | 124 ms | 24 ms (C 104, Rust 130) | yes |
| 4 | Collatz | the same | 244 ms | 109 ms (Rust 144, C 175) | yes |

Vector and scalar code must agree on every bit and every error message. `tests/fuzz_flows.py` checks
that with random programs; 11,000 ran without a difference before 2 to 4 went in, and the vector version
did all the work in about half of them.

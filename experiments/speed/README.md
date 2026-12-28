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
| 5 | log.csv | Find commas and line ends 64 bytes at a time as bit masks, with quotes taken into account, and step from bit to bit. Columns nobody asked for are jumped over by counting bits. Digits are read eight at a time. A row with anything odd in it goes to the old byte-by-byte reader | 186 ms | 118 ms (Rust 320) | yes |
| 6 | covid.csv, 67 columns | the same | 72 ms | 14 ms | yes |
| 7 | the same two without AVX-512, and without AVX2 | the same, in 32 and 16-byte steps | | 118 and 13 ms; 128 and 15 ms | yes |

Vector and scalar code must agree on every bit and every error message. `tests/fuzz_flows.py` checks
that with random programs; 11,000 ran without a difference before 2 to 4 went in, and the vector version
did all the work in about half of them.

`tests/fuzz_csv.py` does the same for CSV files, many of them broken: 1,500 files, all kinds of
processor, the same values and the same errors as the byte-by-byte reader. Its first run found 33
differences, all from one mistake: after a stray quote the index went on with the next block.

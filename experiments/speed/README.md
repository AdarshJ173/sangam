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
| 8 | access.log | `scan`: read numbers where they stand and look for the text after them, instead of finding the line end and then every text | 139 ms | 121 ms (Rust 61) | yes |
| 9 | access.log | `scan`: masks of the bytes that end fields, 64 bytes at a time, refilled along the way | 121 ms | 112 ms | no |
| 10 | access.log | the same with 128 bytes, so that no branch depends on a field's length | 121 ms | 112 ms | no |
| 11 | access.log | the wait was the chain from one field to the next (find, turn into an address, load, compare): 20 cycles a field. Stay in the masks and offsets, and check the text on the side | 121 ms | 97 ms (without AVX-512 96 ms, SSE only 128 ms) | yes |
| 12 | IP totals, 60,000 keys | Each 4 MB chunk had its own map and the 128 maps were combined one after the other. Where the order of merging can't show (int sums, max, min, flags), a thread's chunks now share one map, and it is written down in which chunk each key first came up, so the keys still end up in file order. Additions are watched: near an overflow, which could depend on the order, everything is redone chunk by chunk | 306 ms | 146 ms (Rust 226) | yes |
| 13 | Listing the 97,787 files of the Linux source | `**` read every directory twice and on one thread, and full paths were sorted at the end. Now each is read once, straight from the kernel's listing call, by any free thread, and sorted where it is read: names inside one directory are short, and walking the tree in that order gives the order of the full paths. From ripgrep comes the idea of threads taking directories from a shared pile | 154 ms | 41 ms (`rg --files` 76) | yes |
| 14 | One word in the Linux source, 1.6 GB | Every file got memory of its own, which the kernel had to clear page by page, and all threads queued for one lock per file. The compiler knows when a loop keeps no text of its records; then, once 16 MB of files are held, a thread reads each next file into the same 256 KB, and bigger files are unmapped after use. ripgrep's searcher does the same with one buffer for each thread | 673 ms, 1,737 MB | 190 ms, 72 MB (ripgrep 230, Rust 212) | yes |
| 15a | Access-log fields: one 64-byte comparison per field | From each field, compare the next 64 bytes with the byte that ends it, instead of masks of the whole line | 100 ms | 106 ms | no |
| 15b | The same as machine code made for the pattern | No looking up what kind of step comes next. 20% better, but one more instruction could cost 20 ms: each field waits for the load of the one before, and the processor's window held less than two lines | 100 ms | 79 ms | no |
| 15c | Fetch memory 2 KB ahead | The processor's own fetching is late when a line takes only some 10 ns: finding line ends alone went from 48 to 27 ms | 93 ms | 80 ms | yes |
| 15 | Machine code with one window for three fields | Three fields are found in bit masks of one 64-byte load, so only every third field waits for memory. Rivals leave such things to the compiler, which doesn't know the pattern | 93 ms | 59 ms (AVX2 61, Rust 61); IP totals 120 to 92 ms (Rust 221) | yes |
| 16 | Fetch memory 2 KB ahead in the CSV and JSON readers too | As in 15c, one line of cache for each block of 64 bytes read | CSV 122, COVID 11.9, errors 101, crates 189 ms | 105, 10.9, 93, 185 ms | yes |
| 17 | Maps with int keys (`memo`) | When the keys lie close together (their range is under four times the room for entries), the index is a plain table by key: no hash, no comparison, and half the memory. Checked each time the map grows, back to hashing when a key lies far away | 770 ms | 173 to 240 ms (Rust 500) | yes |
| 18 | Sorting 5 million ints | One thread compared elements. Now a counting pass on all threads deals them out by their highest eight bits into 256 pieces, and each piece is sorted in cache by further counting passes. Text goes by eight bytes at a time and several keys one after the other, with comparisons only for small groups of equals | 168 ms; a million structs by text 470, by two keys 595 ms | 90 ms (Rust with rayon 158); 205, 220 ms | yes |
| 19 | Recursion (`fib`) | Small functions were meant to be unrolled into themselves, but any call counted as making a function too large, so it never happened. Now calls of itself don't count, and four levels are unrolled | 480 ms | 209 to 236 ms (C 156, Rust 235) | yes |
| 20 | Real JSON lines, 936 MB, two fields of thirteen | 74% of the time went into stepping over nested values byte by byte. Now quotes, backslashes and brackets are found 64 bytes at a time, text is masked out by a carry-less multiplication (a method made known by simdjson; the code is ours), and brackets are only counted: a block is looked at closely when the count could reach zero in it | 186 ms | 96 ms (AVX2 98, SSE 122) | yes |
| 21 | Starting up (`hello`) | A third of the time went into loading shared libraries. The compiler is now one static file | 2.4 ms | 1.8 ms (C 1.3, Rust 1.6) | yes |
| 22 | Dates: `time(ts)` and `format_time(t, "%Y-%m-%d %H")` on 5.7 million rows | Found by trying ten everyday log questions. Each call went through a general format and Rust's text formatting. The two commonest ways of writing a time are now read directly, and digits are written directly; anything unusual still takes the general way, and 200,000 random texts agree | 1,125 ms | 360 ms | yes |
| 23 | A regular expression with two groups on each of 5 million lines | Each search looked up its first state in a hash table; now it is remembered. `\w` was four or more instructions tried one after another; now one with a bit table. Finding the groups cleared a table to never try a place twice; now it first tries without, for a limited number of steps | 1,014 ms | 458 ms | yes |
| 24 | Counting every word of 534 MB (60 million words) | The chunks of a thread already share one map when the order can't show (row 12), but only if the additions per line could be counted beforehand, so not with a loop inside. Now each addition is watched as it happens, and `flow`s over ranges share too | 1,592 ms, 2,084 MB | 1,050 ms, 654 MB | yes |
| 25 | `split` and `words` | Each made a list of pieces and copied it into the array. Now the places to cut come from comparing 16 bytes at a time, and the pieces go straight into the array | words 1,050 ms; `split` on each line 430 ms | 800 ms (575 when the machine is quiet); 200 to 237 ms | yes |
| 26 | Pages of 2 MB for a thread's memory beyond its first 4 MB | Fewer page faults and fewer address lookups | filling an array with 60 million ints 230 ms, sort 93, 95th percentiles per path 419 | 148, 85, 321 ms; the word count and `sieve` don't change beyond the noise | yes |
| 27 | Programs that test agents wrote for source code (round 3), on the Linux source | Their loops keep something from each file: a count under its directory, or its licence line. That was enough to keep every file in memory. Now what goes into a flow's results doesn't count, as it is copied anyway, and a single text that is stored outside its loop is copied then. A flow of `lines` over a whole pattern still holds all files (617 ms, 1.7 GB); left alone, because no agent wrote one | exports per directory 463 ms, 753 MB; licences 529 ms, 1,382 MB | 340 ms, 32 MB; 275 ms, 501 MB | yes |

Vector and scalar code must agree on every bit and every error message. `tests/fuzz_flows.py` checks
that with random programs; 11,000 ran without a difference before 2 to 4 went in, and the vector version
did all the work in about half of them.

`tests/fuzz_csv.py` does the same for CSV files, many of them broken: 1,500 files, all kinds of
processor, the same values and the same errors as the byte-by-byte reader. Its first run found 33
differences, all from one mistake: after a stray quote the index went on with the next block.

`tests/fuzz_scan.py`: 1,500 random patterns with 120,000 matching lines. It found that a number followed
by text that could belong to it (`{a:float}e{b}`) was read past its end; the text now decides.

`tests/fuzz_json.py`: 1,000 files of random records with nested values, text full of brackets, quotes and
rows of backslashes, and damaged lines. All agree with the byte-by-byte reader and, where every line is
sound, with Python. With one planted mistake in the handling of backslashes, 4 of 200 files differ.

`tests/fuzz_regex.py`: random patterns against Python's `re`. In 60,000 searches 3 differed, all because `\B`
matched between the two bytes of an `é`; since that is fixed, none does.

A test for row 27 passed at first with its two copying steps taken out: it compared a wrong answer with
itself. It now reads another file in between and compares with text that stays, and fails without either.

A file that is cut while it is mapped used to end the program with a bus error, as it does in every tool that
maps files. Now zeros are put where the text was, the program comes to its next stop and says which file it was.
Asking costs one load at the end of each loop over a file.

`tests/fuzz_judge.py` turns the random loops into Python, whose numbers are made to stop where 64 bits end.
Comparing Sangam only with itself can't show a mistake that both versions share. In 1,500 programs (1,277
judged, the rest too long or not compiled) it found one: `round(1e300) + 2.5` stopped with an error and
`2.5 + round(1e300)` didn't. Fixed; the rest agree to the last bit.

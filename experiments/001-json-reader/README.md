# 001: can our own JSON reader beat the best tools before there is a language around it?

**Why first.** If a hand-written loop over our reader can't beat DuckDB, no compiler on top of it will,
and the thesis is dead for the job agents do most: scanning logs.

**Job.** 501 MB of JSON Lines, 2,100,000 records of 13 keys (`bench/gen.py`). Keep `status >= 500`,
group by `path`, count and take the largest `ms`. All tools returned 942 paths and 45,325 records.
The file was in the page cache. Times are wall clock; three runs each.

| | 4 threads | 1 thread |
|---|---|---|
| prototype, AVX-512 with 64-byte steps | 142, 143, 143 ms | 537, 511, 551 ms |
| prototype, 16-byte steps with early exit | **90, 92, 97 ms** | 508, 294, 292 ms |
| DuckDB 2.0.1, typed `read_json`, called from Python | 437, 311, 304 ms | |
| Polars 2.2.0, typed `scan_ndjson` | 613, 583, 557 ms | |

jq 1.7 took 0.68 s for a tenth of the file (one core), which would be roughly 7 s for all of it.

**Result: passed.** About 3x DuckDB on this job. This is a best case for us: few fields wanted, same key
order in every record. Compile time isn't in it yet.

**What failed.** AVX-512 for string search. Strings here are 3 to 40 bytes long, so loading 64 bytes
at a time costs more than it saves. The reader now uses 16-byte steps and needs no special CPU.

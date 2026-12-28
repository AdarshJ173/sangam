# Results

Measured on 4 cores of a virtual machine (Intel(R) Xeon(R) Processor @ 2.30GHz). Each job names the compiler commit it ran with.
All tools ran on that machine, with the same input, and printed the same answer unless it says otherwise. Times are medians in milliseconds, with the fastest and slowest run in brackets.
"Answer after an edit" is what someone waits for after changing the program: building it again, where the language needs that, and running it. "Run" leaves building out.
Peak memory counts the parts of a file that a tool maps into memory, so tools that map files (Sangam, Rust, Go, Blood) look larger than tools that read them.
`run.py` has the details. Losses and failures stay in.

**Partial:** not in this round: hello, errors, csv, access, ips, grep, nbody, mandel, matmul, sieve, fib, sort, collatz, memo.

## Where Sangam stands

Against the fastest other tool that starts from the raw file, on each job. Level means that some of either's runs overlap and the medians are within a quarter.

| Job | Data | Answer after an edit | Run time only |
|---|---|---|---|
| Yanked versions by crate, 936 MB of JSON lines | real | wins, 1.7x faster than DuckDB | **loses**, 1.4x slower than Blood |
| Cases by place, 98 MB CSV with 67 columns | real | wins, 12.2x faster than DuckDB | **loses**, 1.2x slower than Blood |
| Status codes and missing pages, 2.4 MB web log | real | wins, 4.0x faster than mawk | **loses**, 1.5x slower than Blood |
| Lines with one word in the Linux kernel, 98,264 files | real | level with ripgrep, 226 against 244 ms | level with Rust, 219 against 237 ms |

## Real data

### Yanked versions by crate, 936 MB of JSON lines

Compiler `80a560c`, 2026-12-28 13:27 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| DuckDB, loaded first | 74.5 | 73.3 | 75.3 (70.9–79.3) |  |  | 0.10 | 56 |
| **Sangam** | 216 | 30.5 | 279 (244–296) |  |  | 0.99 | 923 |
| DuckDB | 375 | 331 | 330 (310–445) |  |  | 1.07 | 258 |
| DuckDB from Python | 514 | 388 | 449 (381–531) |  |  | 1.36 | 285 |
| Polars | 884 | 937 | 1,004 (870–1,225) |  |  | 3.15 | 987 |
| Go | 956 | 928 | 743 (672–1,045) | 166 | 170 | 2.78 | 909 |
| Rust | 1,002 | 1,070 | 336 (330–460) | 793 | 674 | 1.27 | 901 |
| Blood, dev build | 1,373 | 1,232 | 1,193 (975–1,300) | 1,123 | 330 | 4.58 | 907 |
| Blood | 1,433 | 1,463 | 203 (176–225) | 1,974 | 1,239 | 0.73 | 906 |
| Bun | 2,500 | 2,576 | 2,595 (2,355–2,733) |  |  | 2.90 | 105 |
| Node | 3,995 | 3,774 | 4,247 (3,766–4,728) |  |  | 4.35 | 165 |
| Python | 6,489 | 5,808 | 6,023 (5,880–6,166) |  |  | 6.01 | ≤ 35 |
| jq | 14,985 | 17,414 | 14,762 (14,427–15,097) |  |  | 14.70 | 40 |

Sangam, run again unchanged: 30.2 (28.5–31.9) ms. The program and then five edits of its reading part, one after another: 271, 239, 46.8, 48.8, 47.8, 46.3 ms. They left 94.1 MB on disk.

Loading the file into DuckDB first took 4,497 ms and 9.8 CPU s, and the database is 78 MB. The row above leaves that out.

### Cases by place, 98 MB CSV with 67 columns

Compiler `80a560c`, 2026-12-28 13:27 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 15.0 | 15.9 | 15.9 (14.7–23.7) |  |  | 0.05 | 98 |
| DuckDB, loaded first | 62.7 | 63.3 | 63.4 (61.7–65.6) |  |  | 0.07 | 45 |
| DuckDB | 182 | 175 | 187 (164–229) |  |  | 0.39 | 143 |
| Go | 203 | 203 | 72.4 (62.1–76.1) | 149 | 142 | 0.26 | 98 |
| Polars | 209 | 209 | 225 (207–245) |  |  | 0.32 | 167 |
| DuckDB from Python | 269 | 273 | 271 (259–284) |  |  | 0.51 | 168 |
| mawk | 344 | 340 | 341 (339–344) |  |  | 0.34 | ≤ 35 |
| Blood, dev build | 356 | 400 | 46.2 (39.2–49.2) | 937 | 335 | 0.13 | 96 |
| Rust | 534 | 531 | 50.5 (39.1–64.8) | 650 | 491 | 0.18 | 96 |
| Bun | 535 | 548 | 540 (533–568) |  |  | 0.58 | 154 |
| pandas | 685 | 685 | 690 (673–922) |  |  | 1.04 | 86 |
| Node | 695 | 698 | 693 (684–757) |  |  | 0.72 | 169 |
| Blood | 1,151 | 1,202 | 13.4 (10.3–14.2) | 1,739 | 1,187 | 0.03 | 96 |
| Python | 1,223 | 1,211 | 1,195 (1,183–1,204) |  |  | 1.19 | ≤ 35 |

Sangam, run again unchanged: 15.1 (3.0–15.6) ms. The program and then five edits of its reading part, one after another: 15.7, 14.6, 14.5, 15.3, 15.8, 15.7 ms.

Loading the file into DuckDB first took 1,207 ms and 2.0 CPU s, and the database is 29 MB. The row above leaves that out.

### Status codes and missing pages, 2.4 MB web log

Compiler `80a560c`, 2026-12-28 13:27 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 3.1 | 3.3 | 3.5 (3.2–3.9) |  |  | 0.00 | ≤ 35 |
| mawk | 12.4 | 12.4 | 11.9 (11.2–12.2) |  |  | 0.01 | ≤ 35 |
| Bun | 16.7 | 17.8 | 17.7 (17.2–18.8) |  |  | 0.02 | 41 |
| Python | 19.7 | 20.4 | 19.8 (18.7–20.2) |  |  | 0.02 | ≤ 35 |
| Node | 41.4 | 43.1 | 40.8 (39.8–41.5) |  |  | 0.04 | 49 |
| DuckDB | 75.4 | 75.1 | 74.9 (73.2–77.2) |  |  | 0.08 | 54 |
| DuckDB from Python | 134 | 137 | 137 (132–141) |  |  | 0.14 | 80 |
| Go | 145 | 148 | 2.9 (2.5–2.9) | 152 | 144 | 0.00 | ≤ 35 |
| Blood, dev build | 258 | 261 | 4.0 (3.7–4.0) | 620 | 256 | 0.00 | ≤ 35 |
| Rust | 289 | 319 | 4.0 (3.7–4.1) | 402 | 301 | 0.00 | ≤ 35 |
| Blood | 850 | 868 | 2.4 (2.1–2.5) | 1,194 | 851 | 0.00 | ≤ 35 |

Sangam, run again unchanged: 3.1 (2.9–3.4) ms. The program and then five edits of its reading part, one after another: 3.2, 3.3, 3.1, 3.0, 3.2, 3.1 ms.

### Lines with one word in the Linux kernel, 98,264 files

Compiler `80a560c`, 2026-12-28 13:39 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 226 | 204 | 219 (192–239) |  |  | 0.80 | 60 |
| ripgrep | 244 | 206 | 248 (242–274) |  |  | 0.97 | ≤ 19 |
| git grep | 551 | 474 | 585 (538–635) |  |  | 1.39 | 101 |
| Rust | 583 | 550 | 237 (198–255) | 518 | 363 | 0.91 | 74 |
| GNU grep | 756 | 722 | 730 (710–862) |  |  | 0.74 | ≤ 19 |
| Go | 1,047 | 999 | 955 (910–1,007) | 152 | 134 | 2.74 | 137 |
| Node | 1,507 | 1,439 | 1,569 (1,471–1,631) |  |  | 1.65 | 126 |
| Bun | 1,636 | 1,553 | 1,527 (1,483–1,749) |  |  | 1.82 | 149 |
| Python | 3,377 | 2,319 | 2,348 (2,259–2,422) |  |  | 2.34 | 57 |

Sangam, run again unchanged: 227 (224–237) ms. The program and then five edits of its reading part, one after another: 192, 201, 202, 193, 193, 196 ms.

## Many agents at once

Compiler at commit `80a560c`, on the real data. `swarm.py` has the questions and programs.

### Each process asks for the ten highest places by a different column of the 98 MB CSV, all 4 cores

Seconds until the last answer, and in brackets the processor seconds of all processes together.

| Tool | 1 at once | 4 at once | 16 at once | 64 at once |
|---|--:|--:|--:|--:|
| **Sangam** | 0.02 (0.0) | 0.06 (0.2) | 0.17 (0.7) | 0.83 (3.5) |
| DuckDB, loaded first | 0.06 (0.1) | 0.09 (0.3) | 0.27 (1.0) | 1.10 (5.2) |
| Polars | 0.22 (0.3) | 0.41 (1.4) | 1.31 (5.2) | 7.38 (29.5) |
| DuckDB | 0.20 (0.5) | 0.41 (1.6) | 1.50 (6.0) | 7.81 (31.2) |
| mawk | 0.32 (0.3) | 0.48 (1.6) | 1.32 (5.3) | 7.10 (28.1) |
| Python | 2.36 (2.3) | 2.59 (9.6) | 9.00 (35.7) | 40.39 (161.4) |
| Blood, dev build | 1.05 (1.8) | 1.58 (6.0) | 7.36 (29.2) |  |
| Blood | 1.87 (3.0) | 3.26 (12.1) | 14.47 (57.4) |  |

## Versions

rustc 1.100.1 (20ddd0171 2026-11-25), gcc 13.3.0, go version go1.27.5 linux/amd64, blood 0.0.25 (store vintage #e480e909), Python 3.13.18, node v22.24.0, bun 1.4.5, duckdb, polars, numpy, pandas 2.0.1 2.2.0 2.5.3 3.0.5, jq-1.7, ripgrep 14.1.0, grep (GNU grep) 3.11, git version 2.43.0.

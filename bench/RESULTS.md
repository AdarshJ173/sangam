# Results

Measured on 4 cores of a virtual machine (Intel(R) Xeon(R) Processor @ 2.30GHz). Each job names the compiler commit it ran with.
All tools ran on that machine, with the same input, and printed the same answer unless it says otherwise. Times are medians in milliseconds, with the fastest and slowest run in brackets.
"Answer after an edit" is what someone waits for after changing the program: building it again, where the language needs that, and running it. "First run" leaves building out.
Before an edit every program has run once. Sangam keeps results and fields from that run on disk and uses them again; no other tool here keeps anything. Its first run starts with nothing kept, compiling included.
The input is in memory already, except in the column that says otherwise.
Peak memory counts the parts of a file that a tool maps into memory, so tools that map files (Sangam, Rust, Go, Blood) look larger than tools that read them.
`run.py` has the details. Losses and failures stay in.

**Partial:** not in this round: hello, errors, csv, access, ips, grep, nbody, mandel, matmul, sieve, fib, sort, collatz, memo.

## Where Sangam stands

Against the fastest other tool that starts from the raw file, on each job. Level means that some of either's runs overlap and the medians are within a quarter. "After an edit" is Sangam's best case: it still has what the first run of the program left on disk. The last column is without that.

| Job | Data | Answer after an edit | First run, building left out |
|---|---|---|---|
| Yanked versions by crate, 936 MB of JSON lines | real | wins, 2.7x faster than DuckDB | wins, 1.4x faster than Blood |
| Cases by place, 98 MB CSV with 67 columns | real | wins, 14.1x faster than DuckDB | level with Blood, 18 against 17 ms |
| Status codes and missing pages, 2.4 MB web log | real | wins, 4.1x faster than mawk | **loses**, 1.3x slower than Blood |
| Lines with one word in the Linux kernel, 97,787 files | real | level with ripgrep, 243 against 269 ms | level with Rust, 247 against 255 ms |

## Real data

### Yanked versions by crate, 936 MB of JSON lines

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| DuckDB, loaded first | 80.0 | 80.4 | 72.9 (72.5–85.6) |  |  | 0.09 | 56 |
| **Sangam** | 147 | 35.1 | 179 (154–193) |  |  | 0.58 | 923 |
| DuckDB | 400 | 451 | 367 (332–447) |  |  | 1.22 | 258 |
| DuckDB from Python | 496 | 512 | 431 (410–549) |  |  | 1.30 | 298 |
| Go | 1,077 | 1,140 | 861 (684–1,013) | 180 | 183 | 3.28 | 909 |
| Polars | 1,156 | 1,138 | 1,009 (860–1,095) |  |  | 3.17 | 986 |
| Rust | 1,201 | 1,245 | 394 (329–408) | 801 | 789 | 1.49 | 903 |
| Blood | 1,585 | 1,774 | 254 (200–260) | 2,128 | 1,480 | 0.94 | 906 |
| Blood, dev build | 1,710 | 1,583 | 1,385 (865–1,396) | 1,157 | 375 | 5.31 | 907 |
| Bun | 2,819 | 2,887 | 2,565 (2,395–2,926) |  |  | 2.88 | 105 |
| Node | 4,070 | 4,004 | 4,109 (4,036–4,182) |  |  | 4.22 | 174 |
| Python | 9,315 | 7,698 | 6,362 (5,966–6,758) |  |  | 6.34 | ≤ 34 |
| jq | 14,416 | 18,941 | 14,873 (14,511–15,235) |  |  | 14.81 | 40 |

Sangam, run again unchanged: 25.2 (23.8–28.1) ms. The program and then five edits of its reading part, one after another: 175, 151, 42.4, 51.7, 47.5, 45.2 ms. They left 94.1 MB on disk.

Loading the file into DuckDB first took 3,626 ms and 9.3 CPU s, and the database is 78 MB. The row above leaves that out.

### Cases by place, 98 MB CSV with 67 columns

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 14.4 | 15.0 | 18.5 (17.0–29.0) |  |  | 0.06 | 98 |
| DuckDB, loaded first | 66.8 | 67.3 | 66.1 (65.7–71.9) |  |  | 0.08 | 45 |
| DuckDB | 203 | 235 | 248 (237–255) |  |  | 0.58 | 141 |
| Go | 227 | 244 | 73.1 (68.6–74.0) | 171 | 162 | 0.26 | 98 |
| Polars | 235 | 234 | 245 (221–267) |  |  | 0.37 | 166 |
| DuckDB from Python | 288 | 317 | 333 (306–373) |  |  | 0.65 | 170 |
| mawk | 347 | 357 | 350 (343–493) |  |  | 0.35 | ≤ 35 |
| Blood, dev build | 387 | 506 | 64.0 (49.6–68.4) | 1,112 | 358 | 0.19 | 96 |
| Bun | 570 | 584 | 579 (541–687) |  |  | 0.63 | 156 |
| Rust | 609 | 620 | 64.4 (55.5–75.8) | 707 | 564 | 0.23 | 96 |
| Node | 700 | 703 | 788 (716–994) |  |  | 0.82 | 169 |
| pandas | 748 | 736 | 811 (721–1,214) |  |  | 1.16 | 86 |
| Blood | 1,164 | 1,356 | 17.0 (13.9–18.3) | 2,046 | 1,244 | 0.04 | 96 |
| Python | 1,221 | 1,225 | 1,277 (1,214–1,750) |  |  | 1.27 | ≤ 35 |

Sangam, run again unchanged: 23.2 (2.9–26.7) ms. The program and then five edits of its reading part, one after another: 18.0, 17.6, 17.4, 23.8, 14.4, 14.8 ms.

Loading the file into DuckDB first took 1,238 ms and 2.0 CPU s, and the database is 29 MB. The row above leaves that out.

### Status codes and missing pages, 2.4 MB web log

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 3.3 | 3.5 | 4.1 (3.8–5.1) |  |  | 0.00 | ≤ 35 |
| mawk | 13.5 | 12.8 | 13.9 (13.3–18.4) |  |  | 0.01 | ≤ 35 |
| Bun | 20.9 | 19.3 | 23.6 (19.8–24.9) |  |  | 0.03 | 41 |
| Python | 23.2 | 21.2 | 21.6 (20.7–31.5) |  |  | 0.02 | ≤ 35 |
| Node | 43.3 | 44.1 | 45.4 (41.6–69.9) |  |  | 0.05 | 50 |
| DuckDB | 85.2 | 81.5 | 100 (89.1–107) |  |  | 0.11 | 53 |
| DuckDB from Python | 147 | 148 | 184 (143–202) |  |  | 0.19 | 80 |
| Go | 178 | 182 | 3.7 (3.6–4.1) | 192 | 177 | 0.00 | ≤ 35 |
| Blood, dev build | 303 | 286 | 5.5 (4.3–6.7) | 753 | 290 | 0.01 | ≤ 35 |
| Rust | 374 | 355 | 4.5 (4.2–5.8) | 532 | 355 | 0.00 | ≤ 35 |
| Blood | 950 | 924 | 3.1 (2.8–4.0) | 1,532 | 938 | 0.00 | ≤ 35 |

Sangam, run again unchanged: 3.4 (3.3–4.3) ms. The program and then five edits of its reading part, one after another: 3.9, 3.7, 3.0, 3.1, 3.1, 3.0 ms.

### Lines with one word in the Linux kernel, 97,787 files

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 243 | 221 | 247 (224–262) |  |  | 0.89 | 58 |
| ripgrep | 269 | 261 | 265 (250–305) |  |  | 1.03 | ≤ 35 |
| git grep | 657 | 624 | 659 (587–682) |  |  | 1.54 | 99 |
| Rust | 665 | 630 | 255 (251–272) | 532 | 402 | 0.96 | 73 |
| GNU grep | 855 | 756 | 760 (749–959) |  |  | 0.77 | ≤ 35 |
| Go | 1,144 | 1,120 | 970 (931–1,047) | 169 | 153 | 2.83 | 149 |
| Node | 1,663 | 1,535 | 1,581 (1,520–1,851) |  |  | 1.67 | 128 |
| Bun | 1,750 | 1,628 | 1,804 (1,558–1,900) |  |  | 2.19 | 152 |
| Python | 3,200 | 2,536 | 2,607 (2,413–2,817) |  |  | 2.60 | 57 |

Sangam, run again unchanged: 241 (230–247) ms. The program and then five edits of its reading part, one after another: 214, 213, 230, 221, 209, 227 ms.

## Many agents at once

Compiler at commit `484e065`, on the real data. `swarm.py` has the questions and programs.

### Each process asks for the ten highest places by a different column of the 98 MB CSV, all 4 cores

Seconds until the last answer, and in brackets the processor seconds of all processes together.

| Tool | 1 at once | 4 at once | 16 at once | 64 at once |
|---|--:|--:|--:|--:|
| **Sangam** | 0.02 (0.0) | 0.07 (0.2) | 0.21 (0.9) | 0.78 (3.4) |
| DuckDB, loaded first | 0.07 (0.1) | 0.10 (0.4) | 0.38 (1.5) | 1.39 (6.0) |
| mawk | 0.33 (0.3) | 0.57 (2.1) | 1.87 (7.3) | 7.52 (30.1) |
| Polars | 0.23 (0.3) | 0.45 (1.6) | 1.79 (7.1) | 7.59 (30.1) |
| DuckDB | 0.20 (0.5) | 0.56 (2.1) | 1.97 (7.9) | 8.40 (33.4) |
| Python | 2.13 (2.1) | 3.42 (12.4) | 13.39 (53.4) | 49.48 (197.6) |
| Blood, dev build | 1.09 (1.8) | 1.93 (7.3) | 9.03 (35.6) |  |
| Blood | 1.86 (3.0) | 3.62 (13.9) | 17.20 (68.4) |  |

### Each process counts a different word in the Linux kernel source, all 4 cores

Seconds until the last answer, and in brackets the processor seconds of all processes together.

| Tool | 1 at once | 4 at once | 16 at once | 64 at once |
|---|--:|--:|--:|--:|
| **Sangam** | 0.24 (0.9) | 0.77 (3.0) | 3.28 (13.2) | 13.15 (54.1) |
| ripgrep | 0.25 (1.0) | 0.90 (3.6) | 3.84 (15.3) | 14.61 (58.8) |
| GNU grep | 0.74 (0.7) | 1.23 (4.4) | 4.78 (18.9) | 19.00 (75.6) |
| git grep | 0.60 (1.4) | 1.33 (5.0) | 5.46 (21.5) | 25.69 (102.1) |
| Python | 1.92 (1.9) | 6.43 (15.3) | 14.15 (47.9) | 46.65 (179.1) |

## Versions

rustc 1.100.1 (20ddd0171 2026-11-25), gcc 13.3.0, go version go1.27.5 linux/amd64, blood 0.0.25 (store vintage #e480e909), Python 3.13.18, node v22.24.0, bun 1.4.5, duckdb, polars, numpy, pandas 2.0.1 2.2.0 2.5.3 3.0.5, jq-1.7, ripgrep 14.1.0, grep (GNU grep) 3.11, git version 2.43.0.

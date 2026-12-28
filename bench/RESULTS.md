# Results

Measured on 4 cores of a virtual machine (Intel(R) Xeon(R) Processor @ 2.30GHz). Each job names the compiler commit it ran with.
All tools ran on that machine, with the same input, and printed the same answer unless it says otherwise. Times are medians in milliseconds, with the fastest and slowest run in brackets.
"Answer after an edit" is what someone waits for after changing the program: building it again, where the language needs that, and running it. "Run" leaves building out.
Peak memory counts the parts of a file that a tool maps into memory, so tools that map files (Sangam, Rust, Go, Blood) look larger than tools that read them.
`run.py` has the details. Losses and failures stay in.

**Partial:** not in this round: hello, errors, csv, access, ips, grep, nbody, mandel, matmul, sieve, fib, sort, collatz, memo.

## Where Sangam stands

Against the fastest other tool that starts from the raw file, on each job.

| Job | Data | Answer after an edit | Run time only |
|---|---|---|---|
| Yanked versions by crate, 936 MB of JSON lines | real | wins, 1.6x faster than DuckDB from Python | **loses**, 1.3x slower than Blood |
| Cases by place, 98 MB CSV with 67 columns | real | wins, 16.5x faster than Polars | **loses**, 1.6x slower than Blood |
| Status codes and missing pages, 2.4 MB web log | real | wins, 3.4x faster than mawk | **loses**, 1.6x slower than Blood |
| Lines with one word in the Linux kernel, 98,264 files | real | **loses**, 2.7x slower than ripgrep | **loses**, 2.6x slower than ripgrep |

## Real data

### Yanked versions by crate, 936 MB of JSON lines

Compiler `9afa385`, 2026-12-28 12:53 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| DuckDB, loaded first | 74.5 | 78.5 | 74.2 (72.3–78.6) |  |  | 0.10 | 54 |
| **Sangam** | 244 | 32.1 | 263 (252–292) |  |  | 0.92 | 922 |
| DuckDB from Python | 397 | 430 | 464 (378–520) |  |  | 1.41 | 285 |
| DuckDB | 434 | 412 | 398 (313–455) |  |  | 1.32 | 258 |
| Polars | 891 | 1,075 | 924 (847–1,088) |  |  | 2.97 | 988 |
| Go | 980 | 1,122 | 755 (718–905) | 169 | 189 | 2.79 | 910 |
| Rust | 1,136 | 1,098 | 456 (330–466) | 844 | 718 | 1.76 | 901 |
| Blood, dev build | 1,413 | 1,348 | 1,052 (858–1,381) | 1,082 | 353 | 4.00 | 907 |
| Blood | 1,505 | 1,512 | 207 (178–244) | 1,993 | 1,313 | 0.75 | 906 |
| Bun | 2,671 | 2,631 | 2,556 (2,414–2,674) |  |  | 2.85 | 104 |
| Node | 4,334 | 4,001 | 3,945 (3,781–4,109) |  |  | 4.05 | 169 |
| Python | 6,201 | 7,765 | 6,752 (6,246–7,258) |  |  | 6.73 | ≤ 34 |
| jq | 13,439 | 14,047 | 13,652 (13,631–13,674) |  |  | 13.63 | 40 |

Sangam, run again unchanged: 30.7 (28.2–31.3) ms. The program and then five edits of its reading part, one after another: 314, 266, 64.5, 51.6, 50.0, 47.5 ms. They left 94.1 MB on disk.

Loading the file into DuckDB first took 4,818 ms and 8.9 CPU s, and the database is 78 MB. The row above leaves that out.

### Cases by place, 98 MB CSV with 67 columns

Compiler `9afa385`, 2026-12-28 12:53 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 14.0 | 3.1 | 24.0 (16.4–25.6) |  |  | 0.07 | 98 |
| DuckDB, loaded first | 68.8 | 67.6 | 67.1 (63.9–70.9) |  |  | 0.08 | 45 |
| Polars | 231 | 234 | 238 (222–247) |  |  | 0.35 | 167 |
| Go | 238 | 235 | 71.0 (62.7–75.9) | 159 | 166 | 0.26 | 98 |
| DuckDB | 291 | 294 | 303 (287–321) |  |  | 0.55 | 141 |
| mawk | 345 | 349 | 344 (343–383) |  |  | 0.35 | ≤ 35 |
| Blood, dev build | 408 | 461 | 49.3 (47.8–60.6) | 1,033 | 377 | 0.17 | 96 |
| DuckDB from Python | 497 | 511 | 504 (483–522) |  |  | 0.79 | 168 |
| Rust | 567 | 598 | 52.1 (51.5–62.2) | 661 | 540 | 0.19 | 96 |
| Bun | 583 | 591 | 588 (565–658) |  |  | 0.64 | 156 |
| Node | 703 | 698 | 708 (705–833) |  |  | 0.73 | 169 |
| pandas | 744 | 737 | 736 (725–748) |  |  | 1.08 | 86 |
| Blood | 1,177 | 1,308 | 14.6 (14.2–16.7) | 1,933 | 1,242 | 0.04 | 96 |
| Python | 1,220 | 1,214 | 1,217 (1,201–1,248) |  |  | 1.22 | ≤ 35 |

Sangam, run again unchanged: 3.1 (2.7–23.2) ms. The program and then five edits of its reading part, one after another: 26.5, 14.4, 14.3, 15.2, 15.9, 15.2 ms.

Loading the file into DuckDB first took 1,282 ms and 2.1 CPU s, and the database is 29 MB. The row above leaves that out.

### Status codes and missing pages, 2.4 MB web log

Compiler `9afa385`, 2026-12-28 12:53 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 3.7 | 3.6 | 4.1 (4.1–4.2) |  |  | 0.00 | ≤ 35 |
| mawk | 12.5 | 13.0 | 13.4 (12.1–15.7) |  |  | 0.01 | ≤ 35 |
| Bun | 18.7 | 20.3 | 20.3 (18.2–24.7) |  |  | 0.03 | 41 |
| Python | 21.9 | 20.7 | 21.7 (21.0–29.1) |  |  | 0.02 | ≤ 35 |
| Node | 43.4 | 42.7 | 41.7 (40.9–59.0) |  |  | 0.04 | 49 |
| DuckDB | 81.8 | 82.5 | 84.8 (82.9–93.6) |  |  | 0.09 | 53 |
| DuckDB from Python | 148 | 153 | 145 (141–170) |  |  | 0.15 | 80 |
| Go | 176 | 181 | 3.4 (3.0–3.7) | 182 | 176 | 0.00 | ≤ 35 |
| Blood, dev build | 285 | 288 | 4.3 (4.2–4.8) | 686 | 282 | 0.00 | ≤ 35 |
| Rust | 323 | 346 | 4.4 (4.2–5.1) | 468 | 338 | 0.00 | ≤ 35 |
| Blood | 974 | 953 | 2.6 (2.3–2.7) | 1,332 | 961 | 0.00 | ≤ 35 |

Sangam, run again unchanged: 3.6 (3.5–3.9) ms. The program and then five edits of its reading part, one after another: 3.3, 3.3, 3.1, 3.2, 3.0, 2.9 ms.

### Lines with one word in the Linux kernel, 98,264 files

Compiler `9afa385`, 2026-12-28 12:53 UTC.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| ripgrep | 243 | 238 | 227 (215–254) |  |  | 0.85 | ≤ 35 |
| git grep | 518 | 530 | 528 (488–587) |  |  | 1.28 | 101 |
| Rust | 596 | 592 | 233 (206–265) | 501 | 371 | 0.87 | 73 |
| **Sangam** | 660 | 592 | 591 (575–655) |  |  | 1.72 | 1,741 |
| GNU grep | 768 | 737 | 727 (712–752) |  |  | 0.74 | ≤ 35 |
| Go | 997 | 1,031 | 883 (865–916) | 143 | 141 | 2.54 | 143 |
| Node | 1,574 | 1,527 | 1,492 (1,455–1,543) |  |  | 1.57 | 128 |
| Bun | 1,679 | 1,529 | 1,636 (1,587–1,788) |  |  | 2.01 | 155 |
| Python | 3,569 | 2,397 | 2,349 (2,285–2,382) |  |  | 2.35 | 57 |

Sangam, run again unchanged: 596 (579–620) ms. The program and then five edits of its reading part, one after another: 620, 636, 680, 679, 694, 707 ms.

## Versions

rustc 1.100.1 (20ddd0171 2026-11-25), gcc 13.3.0, go version go1.27.5 linux/amd64, blood 0.0.25 (store vintage #e480e909), Python 3.13.18, node v22.24.0, bun 1.4.5, duckdb, polars, numpy, pandas 2.0.1 2.2.0 2.5.3 3.0.5, jq-1.7, ripgrep 14.1.0, grep (GNU grep) 3.11, git version 2.43.0.

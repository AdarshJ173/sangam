# Results

Compiler at commit `28b489f`, measured 2026-12-28 12:21 UTC on 4 cores of a virtual machine (Intel(R) Xeon(R) Processor @ 2.30GHz).
All tools ran on that machine, with the same input, and printed the same answer unless it says otherwise. Times are medians in milliseconds, with the fastest and slowest run in brackets.
"Answer after an edit" is what someone waits for after changing the program: building it again, where the language needs that, and running it. "Run" leaves building out.
Peak memory counts the parts of a file that a tool maps into memory, so tools that map files (Sangam, Rust, Go, Blood) look larger than tools that read them.
`run.py` has the details. Losses and failures stay in.

**Partial:** not in this round: hello, errors, csv, access, ips, grep, nbody, mandel, matmul, sieve, fib, sort, collatz, memo.

## Where Sangam stands

Against the fastest other tool that starts from the raw file, on each job.

| Job | Data | Answer after an edit | Run time only |
|---|---|---|---|
| Yanked versions by crate, 936 MB of JSON lines | real | wins, 2.2x faster than DuckDB | level with Blood |
| Cases by place, 98 MB CSV with 67 columns | real | wins, 3.6x faster than Go | **loses**, 4.3x slower than Blood |
| Status codes and missing pages, 2.4 MB web log | real | wins, 3.6x faster than mawk | **loses**, 1.3x slower than Blood |
| Lines with one word in the Linux kernel, 98,264 files | real | **loses**, 2.3x slower than ripgrep; its answer is wrong | **loses**, 2.9x slower than Rust |

## Real data

### Yanked versions by crate, 936 MB of JSON lines

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| DuckDB, loaded first | 73.8 | 81.8 | 79.6 (71.5–85.8) |  |  | 0.10 | 72 |
| **Sangam** | 210 | 44.5 | 234 (217–271) |  |  | 0.80 | 923 |
| DuckDB | 458 | 451 | 463 (421–473) |  |  | 1.60 | 273 |
| DuckDB from Python | 513 | 584 | 513 (429–532) |  |  | 1.58 | 286 |
| Polars | 1,127 | 1,172 | 1,103 (1,072–1,132) |  |  | 3.50 | 987 |
| Rust | 1,235 | 1,395 | 409 (397–490) | 901 | 808 | 1.53 | 901 |
| Go | 1,297 | 1,245 | 851 (721–1,047) | 177 | 206 | 3.18 | 910 |
| Blood | 1,568 | 2,062 | 223 (211–263) | 2,278 | 1,449 | 0.79 | 907 |
| Blood, dev build | 1,740 | 1,708 | 1,326 (1,185–1,393) | 1,162 | 370 | 5.09 | 907 |
| Bun | 2,665 | 2,821 | 2,973 (2,938–3,008) |  |  | 3.32 | 104 |
| Node | 4,069 | 4,046 | 4,055 (3,881–4,229) |  |  | 4.15 | 170 |
| Python | 7,564 | 6,730 | 6,825 (6,164–7,486) |  |  | 6.80 | ≤ 35 |
| jq | 13,777 | 15,849 | 14,833 (13,820–15,847) |  |  | 14.80 | 40 |

Sangam, run again unchanged: 31.4 (30.7–38.4) ms.

Loading the file into DuckDB first took 4,654 ms and 9.7 CPU s, and the database is 78 MB. The row above leaves that out.

### Cases by place, 98 MB CSV with 67 columns

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| DuckDB, loaded first | 65.3 | 63.9 | 64.1 (63.6–83.3) |  |  | 0.07 | 45 |
| **Sangam** | 66.5 | 3.1 | 71.2 (70.6–72.2) |  |  | 0.26 | 97 |
| Go | 238 | 229 | 72.7 (71.0–81.4) | 154 | 164 | 0.27 | 98 |
| Polars | 247 | 228 | 233 (219–274) |  |  | 0.37 | 166 |
| DuckDB | 377 | 314 | 329 (294–332) |  |  | 0.63 | 141 |
| Blood, dev build | 445 | 443 | 59.0 (53.7–65.5) | 980 | 386 | 0.18 | 96 |
| mawk | 481 | 362 | 347 (346–557) |  |  | 0.35 | ≤ 35 |
| DuckDB from Python | 523 | 517 | 528 (476–543) |  |  | 0.87 | 167 |
| Bun | 562 | 587 | 575 (554–630) |  |  | 0.62 | 156 |
| Rust | 676 | 605 | 65.9 (55.1–75.5) | 668 | 578 | 0.23 | 96 |
| pandas | 743 | 718 | 723 (688–836) |  |  | 1.07 | 86 |
| Node | 815 | 706 | 706 (696–772) |  |  | 0.73 | 169 |
| Python | 1,249 | 1,210 | 1,211 (1,199–1,247) |  |  | 1.21 | ≤ 35 |
| Blood | 1,346 | 1,283 | 16.4 (15.6–21.8) | 2,041 | 1,297 | 0.04 | 96 |

Sangam, run again unchanged: 2.9 (2.7–2.9) ms.

Loading the file into DuckDB first took 1,221 ms and 1.9 CPU s, and the database is 29 MB. The row above leaves that out.

### Status codes and missing pages, 2.4 MB web log

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 3.5 | 3.3 | 3.5 (3.4–3.6) |  |  | 0.00 | ≤ 35 |
| mawk | 12.6 | 12.3 | 12.8 (12.8–13.3) |  |  | 0.01 | ≤ 35 |
| Python | 20.4 | 20.3 | 20.8 (20.5–21.1) |  |  | 0.02 | ≤ 35 |
| Bun | 20.9 | 17.7 | 20.8 (18.9–27.3) |  |  | 0.03 | 41 |
| Node | 41.7 | 39.9 | 43.1 (41.8–43.4) |  |  | 0.04 | 49 |
| DuckDB | 79.2 | 74.5 | 85.3 (78.3–98.9) |  |  | 0.09 | 53 |
| DuckDB from Python | 142 | 141 | 152 (140–188) |  |  | 0.16 | 80 |
| Go | 186 | 165 | 3.4 (3.0–3.9) | 167 | 163 | 0.00 | ≤ 35 |
| Blood, dev build | 288 | 263 | 4.2 (4.1–4.5) | 684 | 271 | 0.00 | ≤ 35 |
| Rust | 346 | 321 | 4.2 (4.1–4.6) | 456 | 330 | 0.00 | ≤ 35 |
| Blood | 892 | 887 | 2.8 (2.6–2.8) | 1,292 | 887 | 0.00 | ≤ 35 |

Sangam, run again unchanged: 3.3 (3.1–3.6) ms.

### Lines with one word in the Linux kernel, 98,264 files

**Sangam printed a different answer** from all the others here.

| Tool | Answer after an edit | … of the report only | Run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| ripgrep | 279 | 247 | 224 (201–243) |  |  | 0.87 | ≤ 35 |
| git grep | 596 | 575 | 521 (495–623) |  |  | 1.22 | 105 |
| **Sangam** | 635 | 763 | 617 (563–680) |  |  | 1.62 | 1,721 |
| Rust | 723 | 666 | 210 (178–232) | 492 | 436 | 0.79 | 79 |
| GNU grep | 723 | 723 | 678 (668–792) |  |  | 0.69 | ≤ 35 |
| Go | 1,008 | 1,117 | 886 (836–945) | 149 | 149 | 2.54 | 137 |
| Node | 1,645 | 1,426 | 1,403 (1,356–1,456) |  |  | 1.48 | 128 |
| Bun | 1,651 | 1,609 | 1,581 (1,446–1,639) |  |  | 1.95 | 146 |
| Python | 3,807 | 2,322 | 2,251 (2,173–2,355) |  |  | 2.25 | 57 |

Sangam, run again unchanged: 615 (576–663) ms.

## Versions

rustc 1.100.1 (20ddd0171 2026-11-25), gcc 13.3.0, go version go1.27.5 linux/amd64, blood 0.0.25 (store vintage #e480e909), Python 3.13.18, node v22.24.0, bun 1.4.5, duckdb, polars, numpy, pandas 2.0.1 2.2.0 2.5.3 3.0.5, jq-1.7, ripgrep 14.1.0, grep (GNU grep) 3.11, git version 2.43.0.

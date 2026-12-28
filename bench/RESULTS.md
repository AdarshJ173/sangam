# Results

Measured on 4 cores of a virtual machine (Intel(R) Xeon(R) Processor @ 2.30GHz). Each job names the compiler commit it ran with.
All tools ran on that machine, with the same input, and printed the same answer unless it says otherwise. Times are medians in milliseconds, with the fastest and slowest run in brackets.
"Answer after an edit" is what someone waits for after changing the program: building it again, where the language needs that, and running it. "First run" leaves building out.
Before an edit every program has run once. Sangam keeps results and fields from that run on disk and uses them again; no other tool here keeps anything. Its first run starts with nothing kept, compiling included.
The input is in memory already, except under "input on disk": there it was dropped from memory first, though file names and what the virtual machine's host remembers were not.
Peak memory counts the parts of a file that a tool maps into memory, so tools that map files (Sangam, Rust, Go, Blood) look larger than tools that read them.
`run.py` has the details. Losses and failures stay in.

## Where Sangam stands

Against the fastest other tool that starts from the raw file, on each job. Level means that some of either's runs overlap and the medians are within a quarter. "After an edit" is Sangam's best case: it still has what the first run of the program left on disk. The last column is without that.

| Job | Data | Answer after an edit | First run, building left out |
|---|---|---|---|
| Yanked versions by crate, 936 MB of JSON lines | real | wins, 2.7x faster than DuckDB | wins, 1.4x faster than Blood |
| Cases by place, 98 MB CSV with 67 columns | real | wins, 14.1x faster than DuckDB | level with Blood, 18 against 17 ms |
| Status codes and missing pages, 2.4 MB web log | real | wins, 4.1x faster than mawk | **loses**, 1.3x slower than Blood |
| Lines with one word in the Linux kernel, 97,787 files | real | level with ripgrep, 243 against 269 ms | level with Rust, 247 against 255 ms |
| Print a line | generated | wins, 2.7x faster than Bun | **loses**, 1.6x slower than C, gcc -O3 |
| Server errors by path, 501 MB JSON lines | generated | wins, 2.7x faster than DuckDB from Python | wins, 1.4x faster than Blood |
| Bytes by path, 510 MB CSV | generated | wins, 138.0x faster than Go (only the report was changed) | level with Blood, 162 against 159 ms |
| Totals by status and method, 509 MB web log | generated | wins, 2.5x faster than Go | **loses**, 1.7x slower than Rust |
| Bytes by address, 509 MB web log | generated | wins, 27.9x faster than DuckDB from Python (only the report was changed) | wins, 1.3x faster than Blood |
| Lines with a word, 509 MB | generated | wins, 1.7x faster than ripgrep | **loses**, 2.3x slower than Blood |
| Planet simulation | generated | level with C, gcc -O3, 351 against 313 ms | **loses**, 1.6x slower than Blood |
| Mandelbrot set | generated | wins, 5.3x faster than C, gcc -O3 | wins, 3.2x faster than Go |
| Matrix product, 700 x 700 | generated | wins, 2.3x faster than NumPy | wins, 1.3x faster than Rust |
| Prime sieve | generated | level with Bun, 402 against 394 ms | level with C, gcc -O3, 368 against 301 ms |
| Recursion | generated | level with C, gcc -O3, 203 against 237 ms | **loses**, 1.4x slower than C, gcc -O3 |
| Sort 5 million integers | generated | wins, 5.0x faster than Rust | wins, 1.2x faster than Rust |
| Collatz lengths | generated | wins, 1.9x faster than C, gcc -O3 | level with Rust, 135 against 133 ms |
| Dependent map updates | generated | wins, 2.8x faster than Rust | wins, 1.9x faster than Rust |

## Real data

### Yanked versions by crate, 936 MB of JSON lines

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | … input on disk | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| DuckDB, loaded first | 80.0 | 80.4 | 72.9 (72.5–85.6) | 102 (89.7–112) |  |  | 0.09 | 56 |
| **Sangam** | 147 | 35.1 | 179 (154–193) | 535 (506–598) |  |  | 0.58 | 923 |
| DuckDB | 400 | 451 | 367 (332–447) | 620 (575–679) |  |  | 1.22 | 258 |
| DuckDB from Python | 496 | 512 | 431 (410–549) | 740 (671–812) |  |  | 1.30 | 298 |
| Go | 1,077 | 1,140 | 861 (684–1,013) | 1,410 (1,359–1,530) | 180 | 183 | 3.28 | 909 |
| Polars | 1,156 | 1,138 | 1,009 (860–1,095) | 1,570 (1,534–1,668) |  |  | 3.17 | 986 |
| Rust | 1,201 | 1,245 | 394 (329–408) | 872 (801–909) | 801 | 789 | 1.49 | 903 |
| Blood | 1,585 | 1,774 | 254 (200–260) | 765 (717–844) | 2,128 | 1,480 | 0.94 | 906 |
| Blood, dev build | 1,710 | 1,583 | 1,385 (865–1,396) | 1,567 (1,393–1,619) | 1,157 | 375 | 5.31 | 907 |
| Bun | 2,819 | 2,887 | 2,565 (2,395–2,926) | 3,757 (3,615–3,797) |  |  | 2.88 | 105 |
| Node | 4,070 | 4,004 | 4,109 (4,036–4,182) | 4,884 (4,249–5,449) |  |  | 4.22 | 174 |
| Python | 9,315 | 7,698 | 6,362 (5,966–6,758) | 8,882 (8,443–9,689) |  |  | 6.34 | ≤ 34 |
| jq | 14,416 | 18,941 | 14,873 (14,511–15,235) | 17,551 (16,355–18,884) |  |  | 14.81 | 40 |

Sangam, run again unchanged: 25.2 (23.8–28.1) ms. The program and then five edits of its reading part, one after another: 175, 151, 42.4, 51.7, 47.5, 45.2 ms. They left 94.1 MB on disk.

Loading the file into DuckDB first took 3,626 ms and 9.3 CPU s, and the database is 78 MB. The row above leaves that out.

### Cases by place, 98 MB CSV with 67 columns

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | … input on disk | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 14.4 | 15.0 | 18.5 (17.0–29.0) | 66.1 (58.7–73.2) |  |  | 0.06 | 98 |
| DuckDB, loaded first | 66.8 | 67.3 | 66.1 (65.7–71.9) | 102 (78.7–111) |  |  | 0.08 | 45 |
| DuckDB | 203 | 235 | 248 (237–255) | 243 (236–261) |  |  | 0.58 | 141 |
| Go | 227 | 244 | 73.1 (68.6–74.0) | 113 (106–132) | 171 | 162 | 0.26 | 98 |
| Polars | 235 | 234 | 245 (221–267) | 300 (296–366) |  |  | 0.37 | 166 |
| DuckDB from Python | 288 | 317 | 333 (306–373) | 381 (366–425) |  |  | 0.65 | 170 |
| mawk | 347 | 357 | 350 (343–493) | 393 (368–600) |  |  | 0.35 | ≤ 35 |
| Blood, dev build | 387 | 506 | 64.0 (49.6–68.4) | 99.5 (95.5–104) | 1,112 | 358 | 0.19 | 96 |
| Bun | 570 | 584 | 579 (541–687) | 769 (616–799) |  |  | 0.63 | 156 |
| Rust | 609 | 620 | 64.4 (55.5–75.8) | 102 (97.3–109) | 707 | 564 | 0.23 | 96 |
| Node | 700 | 703 | 788 (716–994) | 872 (738–966) |  |  | 0.82 | 169 |
| pandas | 748 | 736 | 811 (721–1,214) | 984 (876–1,008) |  |  | 1.16 | 86 |
| Blood | 1,164 | 1,356 | 17.0 (13.9–18.3) | 84.5 (74.2–89.9) | 2,046 | 1,244 | 0.04 | 96 |
| Python | 1,221 | 1,225 | 1,277 (1,214–1,750) | 1,663 (1,341–1,863) |  |  | 1.27 | ≤ 35 |

Sangam, run again unchanged: 23.2 (2.9–26.7) ms. The program and then five edits of its reading part, one after another: 18.0, 17.6, 17.4, 23.8, 14.4, 14.8 ms.

Loading the file into DuckDB first took 1,238 ms and 2.0 CPU s, and the database is 29 MB. The row above leaves that out.

### Status codes and missing pages, 2.4 MB web log

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | … input on disk | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 3.3 | 3.5 | 4.1 (3.8–5.1) | 4.8 (4.6–5.6) |  |  | 0.00 | ≤ 35 |
| mawk | 13.5 | 12.8 | 13.9 (13.3–18.4) | 14.2 (13.8–18.2) |  |  | 0.01 | ≤ 35 |
| Bun | 20.9 | 19.3 | 23.6 (19.8–24.9) | 25.5 (22.3–27.6) |  |  | 0.03 | 41 |
| Python | 23.2 | 21.2 | 21.6 (20.7–31.5) | 23.4 (22.5–26.8) |  |  | 0.02 | ≤ 35 |
| Node | 43.3 | 44.1 | 45.4 (41.6–69.9) | 46.7 (45.2–52.4) |  |  | 0.05 | 50 |
| DuckDB | 85.2 | 81.5 | 100 (89.1–107) | 91.2 (81.8–112) |  |  | 0.11 | 53 |
| DuckDB from Python | 147 | 148 | 184 (143–202) | 158 (156–162) |  |  | 0.19 | 80 |
| Go | 178 | 182 | 3.7 (3.6–4.1) | 4.3 (4.0–4.4) | 192 | 177 | 0.00 | ≤ 35 |
| Blood, dev build | 303 | 286 | 5.5 (4.3–6.7) | 5.5 (5.1–6.1) | 753 | 290 | 0.01 | ≤ 35 |
| Rust | 374 | 355 | 4.5 (4.2–5.8) | 6.0 (5.7–7.1) | 532 | 355 | 0.00 | ≤ 35 |
| Blood | 950 | 924 | 3.1 (2.8–4.0) | 4.7 (3.9–5.0) | 1,532 | 938 | 0.00 | ≤ 35 |

Sangam, run again unchanged: 3.4 (3.3–4.3) ms. The program and then five edits of its reading part, one after another: 3.9, 3.7, 3.0, 3.1, 3.1, 3.0 ms.

### Lines with one word in the Linux kernel, 97,787 files

Compiler `484e065`, 2026-12-28 13:50 UTC.

| Tool | Answer after an edit | … of the report only | First run | … input on disk | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 243 | 221 | 247 (224–262) | 2,874 (2,708–3,008) |  |  | 0.89 | 58 |
| ripgrep | 269 | 261 | 265 (250–305) | 3,413 (3,278–3,670) |  |  | 1.03 | ≤ 35 |
| git grep | 657 | 624 | 659 (587–682) | 3,425 (3,247–3,674) |  |  | 1.54 | 99 |
| Rust | 665 | 630 | 255 (251–272) | 2,966 (2,743–3,084) | 532 | 402 | 0.96 | 73 |
| GNU grep | 855 | 756 | 760 (749–959) | 7,882 (7,078–8,034) |  |  | 0.77 | ≤ 35 |
| Go | 1,144 | 1,120 | 970 (931–1,047) | 3,330 (3,174–3,453) | 169 | 153 | 2.83 | 149 |
| Node | 1,663 | 1,535 | 1,581 (1,520–1,851) | 8,743 (8,491–9,344) |  |  | 1.67 | 128 |
| Bun | 1,750 | 1,628 | 1,804 (1,558–1,900) | 8,738 (8,131–9,078) |  |  | 2.19 | 152 |
| Python | 3,200 | 2,536 | 2,607 (2,413–2,817) | 10,505 (9,204–10,850) |  |  | 2.60 | 57 |

Sangam, run again unchanged: 241 (230–247) ms. The program and then five edits of its reading part, one after another: 214, 213, 230, 221, 209, 227 ms.

## Many agents at once

Compiler at commit `484e065`, on the real data. `swarm.py` has the questions and programs.
Every question is a new process, as when separate agents ask. Starting DuckDB takes most of the time of its loaded rows; one open DuckDB that all agents share would be faster, and isn't tried here.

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
| Blood | 1.86 (3.0) | 3.62 (13.9) | 17.20 (68.4) |  |
| Blood, dev build | 1.09 (1.8) | 1.93 (7.3) | 9.03 (35.6) |  |

### Each process counts a different word in the Linux kernel source, all 4 cores

Seconds until the last answer, and in brackets the processor seconds of all processes together.

| Tool | 1 at once | 4 at once | 16 at once | 64 at once |
|---|--:|--:|--:|--:|
| **Sangam** | 0.24 (0.9) | 0.77 (3.0) | 3.28 (13.2) | 13.15 (54.1) |
| ripgrep | 0.25 (1.0) | 0.90 (3.6) | 3.84 (15.3) | 14.61 (58.8) |
| GNU grep | 0.74 (0.7) | 1.23 (4.4) | 4.78 (18.9) | 19.00 (75.6) |
| git grep | 0.60 (1.4) | 1.33 (5.0) | 5.46 (21.5) | 25.69 (102.1) |
| Python | 1.92 (1.9) | 6.43 (15.3) | 14.15 (47.9) | 46.65 (179.1) |

### Each process asks for the ten highest places by a different column of the 98 MB CSV, limited to 2 cores

Seconds until the last answer, and in brackets the processor seconds of all processes together.

| Tool | 1 at once | 4 at once | 16 at once |
|---|--:|--:|--:|
| **Sangam** | 0.06 (0.1) | 0.10 (0.3) | 0.44 (1.0) |
| DuckDB, loaded first | 0.11 (0.1) | 0.16 (0.4) | 0.77 (1.6) |
| Polars | 0.33 (0.4) | 0.91 (1.8) | 3.85 (7.8) |
| mawk | 0.45 (0.4) | 1.07 (2.2) | 4.23 (8.5) |
| DuckDB | 0.36 (0.6) | 1.15 (2.3) | 4.89 (9.9) |
| Python | 2.99 (3.0) | 6.67 (13.3) | 26.94 (53.9) |

### Each process asks for the ten highest places by a different column of the 98 MB CSV, limited to 1 core

Seconds until the last answer, and in brackets the processor seconds of all processes together.

| Tool | 1 at once | 4 at once | 16 at once |
|---|--:|--:|--:|
| **Sangam** | 0.09 (0.1) | 0.24 (0.3) | 0.84 (0.9) |
| DuckDB, loaded first | 0.11 (0.1) | 0.36 (0.4) | 1.51 (1.6) |
| Polars | 0.45 (0.4) | 1.83 (1.9) | 7.46 (7.5) |
| mawk | 0.50 (0.5) | 2.15 (2.2) | 8.21 (8.2) |
| DuckDB | 0.62 (0.6) | 2.39 (2.5) | 9.51 (9.5) |
| Python | 3.16 (3.1) | 13.12 (13.2) | 52.63 (52.6) |

### Each process asks for the ten highest places by a different column of the 98 MB CSV, limited to 0.25 of a core

Seconds until the last answer, and in brackets the processor seconds of all processes together.

| Tool | 1 at once | 4 at once | 16 at once |
|---|--:|--:|--:|
| **Sangam** | 0.20 (0.1) | 0.90 (0.2) | 3.52 (0.9) |
| DuckDB, loaded first | 0.32 (0.1) | 1.50 (0.4) | 6.45 (1.7) |
| Polars | 1.50 (0.4) | 7.86 (2.0) | 29.98 (7.5) |
| DuckDB | 2.15 (0.6) | 8.88 (2.2) | 30.98 (7.8) |
| mawk | 1.77 (0.5) | 7.64 (1.9) | 31.37 (7.9) |
| Python | 11.41 (2.9) | 50.75 (12.7) | 183.13 (45.8) |

## Generated data and pure computing

Made by `gen.py`, whose block of 60,000 records repeats, so these say less about real use.
The computing jobs show what each compiler makes of plain code. Sangam's uses vector instructions by itself where it can; none of the C, Rust or Go programs does so by hand, and one tuned that way could be faster.

### Print a line

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 1.8 |  | 1.9 (1.7–2.0) |  |  | 0.00 | ≤ 19 |
| Bun | 4.9 |  | 4.9 (4.3–5.0) |  |  | 0.00 | ≤ 20 |
| Python | 11.1 |  | 11.0 (10.5–11.2) |  |  | 0.01 | ≤ 19 |
| Node | 29.3 |  | 29.2 (27.5–31.0) |  |  | 0.03 | 42 |
| C, gcc -O3 | 33.7 |  | 1.2 (1.1–1.4) | 33.1 | 32.4 | 0.00 | ≤ 19 |
| Rust | 96.1 |  | 1.5 (1.4–1.5) | 207 | 94.6 | 0.00 | ≤ 19 |
| Go | 118 |  | 1.5 (1.5–1.6) | 116 | 117 | 0.00 | ≤ 19 |
| Blood, dev build | 173 |  | 1.3 (1.1–1.4) | 374 | 172 | 0.00 | ≤ 19 |
| Blood | 183 |  | 1.3 (1.1–1.5) | 394 | 182 | 0.00 | ≤ 19 |

Sangam, run again unchanged: 1.8 (1.7–2.0) ms. The program and then five edits of its reading part, one after another: 1.8, 1.6, 1.7, 1.7, 1.7, 1.7 ms.

### Server errors by path, 501 MB JSON lines

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 182 | 3.2 | 145 (127–158) |  |  | 0.54 | 512 |
| DuckDB from Python | 482 | 518 | 485 (406–544) |  |  | 1.48 | 180 |
| Polars | 758 | 763 | 787 (661–832) |  |  | 2.39 | 611 |
| Rust | 847 | 839 | 245 (233–264) | 712 | 574 | 0.93 | 506 |
| Go | 1,130 | 1,181 | 1,020 (853–1,091) | 194 | 177 | 3.98 | 511 |
| Rust, sonic-rs | 1,349 | 1,258 | 316 (303–381) | 1,097 | 962 | 1.20 | 505 |
| Blood | 1,532 | 1,610 | 207 (133–240) | 2,091 | 1,365 | 0.79 | 508 |
| Blood, dev build | 1,629 | 1,709 | 1,444 (1,074–1,620) | 1,067 | 366 | 5.66 | 509 |
| Bun | 3,112 | 2,650 | 3,188 (2,446–3,364) |  |  | 3.28 | 113 |
| Node | 3,155 | 2,678 | 2,593 (2,499–3,668) |  |  | 2.65 | 140 |
| Python | 6,933 | 7,511 | 6,722 (6,527–6,917) |  |  | 6.70 | ≤ 35 |
| jq | 13,372 | 13,005 | 11,873 (11,854–11,892) |  |  | 11.87 | ≤ 35 |

Sangam, run again unchanged: 3.4 (3.3–3.6) ms. The program and then five edits of its reading part, one after another: 153, 170, 20.8, 25.5, 28.4, 27.2 ms. They left 167.9 MB on disk.

### Bytes by path, 510 MB CSV

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** |  | 3.5 | 162 (137–195) |  |  | 0.60 | 535 |
| Go |  | 480 | 285 (239–367) | 157 | 153 | 1.04 | 539 |
| Polars |  | 556 | 545 (498–590) |  |  | 1.36 | 529 |
| DuckDB from Python |  | 611 | 676 (638–814) |  |  | 1.83 | 350 |
| Rust |  | 917 | 354 (284–455) | 685 | 566 | 1.39 | 518 |
| Blood, dev build |  | 1,039 | 608 (587–731) | 1,004 | 369 | 2.34 | 545 |
| Blood |  | 1,378 | 159 (154–193) | 1,830 | 1,211 | 0.57 | 544 |
| Bun |  | 2,905 | 3,126 (3,084–3,168) |  |  | 3.24 | 138 |
| mawk |  | 3,679 | 2,939 (2,768–3,110) |  |  | 2.94 | ≤ 35 |
| Node |  | 3,731 | 4,459 (3,813–5,105) |  |  | 4.53 | 150 |
| Python |  | 8,077 | 8,775 (8,059–9,491) |  |  | 8.75 | ≤ 35 |

Sangam, run again unchanged: 3.6 (3.5–3.6) ms. The program and then five edits of its reading part, one after another: 165, 3.6, 3.5, 3.3, 3.2, 3.2 ms. They left 0.2 MB on disk.

### Totals by status and method, 509 MB web log

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 130 |  | 110 (104–115) |  |  | 0.41 | 513 |
| Go | 325 |  | 124 (117–136) | 161 | 192 | 0.48 | 516 |
| Rust | 568 |  | 64.8 (63.3–82.9) | 610 | 498 | 0.24 | 511 |
| Blood, dev build | 637 |  | 256 (228–288) | 983 | 358 | 0.92 | 512 |
| DuckDB from Python | 739 |  | 700 (579–784) |  |  | 2.13 | 319 |
| mawk | 1,400 |  | 1,597 (1,353–1,941) |  |  | 1.60 | ≤ 35 |
| Blood | 1,790 |  | 79.7 (62.3–80.4) | 2,006 | 1,716 | 0.24 | 511 |
| Python | 3,625 |  | 3,739 (3,627–3,851) |  |  | 3.73 | ≤ 35 |

Sangam, run again unchanged: 3.0 (2.8–3.2) ms. The program and then five edits of its reading part, one after another: 113, 132, 55.4, 50.2, 54.9, 56.3 ms. They left 68.1 MB on disk.

### Bytes by address, 509 MB web log

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** |  | 23.3 | 175 (155–196) |  |  | 0.56 | 594 |
| DuckDB from Python |  | 651 | 683 (554–730) |  |  | 2.02 | 413 |
| Rust |  | 709 | 325 (283–391) | 557 | 417 | 1.15 | 577 |
| Blood, dev build |  | 1,122 | 728 (603–846) | 1,021 | 385 | 1.72 | 769 |
| Go |  | 1,130 | 934 (856–1,065) | 154 | 169 | 2.28 | 896 |
| Blood |  | 1,621 | 229 (225–252) | 2,248 | 1,409 | 0.58 | 768 |
| Python |  | 4,644 | 3,438 (3,349–3,527) |  |  | 3.43 | ≤ 35 |

Sangam, run again unchanged: 23.5 (20.7–29.0) ms. The program and then five edits of its reading part, one after another: 147, 19.7, 21.3, 21.3, 21.8, 21.5 ms. They left 3.8 MB on disk.

### Lines with a word, 509 MB

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 31.8 |  | 49.1 (45.8–54.9) |  |  | 0.17 | 513 |
| ripgrep | 54.4 |  | 44.2 (41.0–48.6) |  |  | 0.04 | 515 |
| C, gcc -O3 | 140 |  | 63.3 (57.1–69.6) | 68.7 | 71.2 | 0.25 | 511 |
| Go | 324 |  | 132 (130–137) | 144 | 181 | 0.51 | 511 |
| Blood, dev build | 444 |  | 75.9 (60.3–90.3) | 855 | 364 | 0.23 | 512 |
| Rust | 455 |  | 39.4 (36.9–43.0) | 421 | 404 | 0.14 | 511 |
| GNU grep | 582 |  | 530 (527–580) |  |  | 0.53 | ≤ 35 |
| Blood | 583 |  | 21.0 (16.8–22.1) | 1,048 | 560 | 0.06 | 511 |
| Bun | 642 |  | 522 (513–629) |  |  | 0.56 | 87 |
| Node | 1,088 |  | 973 (961–1,134) |  |  | 0.98 | 71 |
| Python | 1,694 |  | 1,368 (1,339–1,780) |  |  | 1.36 | ≤ 35 |

Sangam, run again unchanged: 3.0 (2.5–3.6) ms. The program and then five edits of its reading part, one after another: 50.4, 32.2, 30.6, 33.3, 34.0, 31.2 ms.

### Planet simulation

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| C, gcc -O3 | 313 |  | 202 (200–245) | 85.7 | 88.6 | 0.20 | ≤ 35 |
| **Sangam** | 351 |  | 256 (248–345) |  |  | 0.25 | ≤ 35 |
| Node | 383 |  | 555 (359–597) |  |  | 0.56 | 50 |
| Rust | 400 |  | 216 (206–231) | 291 | 188 | 0.22 | ≤ 35 |
| Blood | 432 |  | 165 (164–173) | 511 | 267 | 0.16 | ≤ 35 |
| Bun | 483 |  | 471 (461–481) |  |  | 0.49 | ≤ 35 |
| Go | 514 |  | 346 (344–438) | 144 | 164 | 0.35 | ≤ 35 |
| Blood, dev build | 1,398 |  | 601 (600–1,039) | 477 | 221 | 0.60 | ≤ 35 |
| Python | 22,923 |  | 22,075 (20,445–23,705) |  |  | 22.03 | ≤ 35 |

Sangam, run again unchanged: 257 (247–356) ms. The program and then five edits of its reading part, one after another: 263, 338, 265, 266, 275, 301 ms.

### Mandelbrot set

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 29.2 |  | 26.1 (21.5–27.9) |  |  | 0.09 | ≤ 35 |
| C, gcc -O3 | 155 |  | 99.2 (97.2–101) | 51.0 | 52.5 | 0.39 | ≤ 35 |
| Go | 235 |  | 84.5 (82.3–88.7) | 131 | 149 | 0.32 | ≤ 35 |
| Bun | 365 |  | 351 (348–368) |  |  | 0.36 | ≤ 35 |
| Node | 392 |  | 384 (380–404) |  |  | 0.38 | 50 |
| Rust | 420 |  | 127 (123–135) | 370 | 285 | 0.49 | ≤ 35 |
| Blood | 586 |  | 102 (101–120) | 1,103 | 486 | 0.36 | ≤ 35 |
| Blood, dev build | 610 |  | 231 (227–241) | 902 | 372 | 0.86 | ≤ 35 |
| Python | 12,221 |  | 11,110 (9,358–12,861) |  |  | 11.08 | ≤ 35 |

Sangam, run again unchanged: 2.6 (2.3–3.3) ms. The program and then five edits of its reading part, one after another: 31.9, 27.5, 36.7, 30.3, 36.4, 31.5 ms.

### Matrix product, 700 x 700

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 44.3 |  | 42.1 (39.1–49.8) |  |  | 0.13 | ≤ 35 |
| NumPy | 102 |  | 103 (98.7–129) |  |  | 0.35 | 44 |
| C, gcc -O3 | 141 |  | 59.5 (53.1–81.1) | 75.5 | 81.6 | 0.21 | ≤ 35 |
| Go | 249 |  | 102 (98.6–108) | 161 | 150 | 0.38 | ≤ 35 |
| Rust | 386 |  | 55.3 (51.9–57.2) | 468 | 327 | 0.20 | ≤ 35 |
| Blood | 577 |  | 76.6 (72.3–80.9) | 1,164 | 496 | 0.25 | ≤ 35 |
| Blood, dev build | 819 |  | 450 (444–487) | 844 | 356 | 1.71 | ≤ 35 |

Sangam, run again unchanged: 40.3 (38.8–44.8) ms. The program and then five edits of its reading part, one after another: 37.9, 40.6, 46.8, 39.1, 49.5, 43.8 ms.

### Prime sieve

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| Bun | 394 |  | 360 (350–400) |  |  | 0.38 | 79 |
| NumPy | 398 |  | 351 (341–407) |  |  | 0.70 | 73 |
| **Sangam** | 402 |  | 368 (349–465) |  |  | 0.37 | 51 |
| C, gcc -O3 | 428 |  | 301 (282–499) | 42.7 | 50.8 | 0.30 | 49 |
| Node | 483 |  | 459 (396–1,146) |  |  | 0.46 | 96 |
| Go | 567 |  | 327 (299–425) | 137 | 148 | 0.33 | 49 |
| Rust | 590 |  | 331 (297–349) | 291 | 150 | 0.33 | 49 |
| Blood | 628 |  | 348 (277–389) | 574 | 224 | 0.35 | 49 |
| Python | 666 |  | 520 (436–614) |  |  | 0.52 | 88 |
| Blood, dev build | 856 |  | 597 (524–777) | 457 | 222 | 0.59 | 49 |

Sangam, run again unchanged: 343 (328–431) ms. The program and then five edits of its reading part, one after another: 417, 425, 456, 460, 506, 546 ms.

### Recursion

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 203 |  | 207 (186–272) |  |  | 0.21 | ≤ 35 |
| C, gcc -O3 | 237 |  | 147 (138–246) | 67.4 | 76.5 | 0.15 | ≤ 35 |
| Rust | 362 |  | 213 (203–273) | 272 | 120 | 0.21 | ≤ 35 |
| Bun | 530 |  | 538 (470–790) |  |  | 0.54 | ≤ 35 |
| Blood | 628 |  | 393 (367–483) | 536 | 250 | 0.39 | ≤ 35 |
| Go | 690 |  | 492 (476–544) | 168 | 175 | 0.49 | ≤ 35 |
| Node | 915 |  | 924 (835–1,480) |  |  | 0.92 | 48 |
| Blood, dev build | 1,136 |  | 774 (745–891) | 533 | 253 | 0.77 | ≤ 35 |
| Python | 13,773 |  | 12,250 (11,491–13,008) |  |  | 12.20 | ≤ 35 |

Sangam, run again unchanged: 203 (184–275) ms. The program and then five edits of its reading part, one after another: 196, 199, 212, 192, 185, 188 ms.

### Sort 5 million integers

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 98.8 |  | 96.1 (93.2–105) |  |  | 0.19 | 80 |
| Rust | 493 |  | 115 (107–136) | 585 | 372 | 0.27 | 40 |
| C++, g++ -O3 | 729 |  | 437 (405–494) | 298 | 258 | 0.44 | 41 |
| Go | 747 |  | 607 (502–630) | 179 | 175 | 0.61 | 40 |
| Blood | 2,177 |  | 1,406 (1,336–1,636) | 1,095 | 744 | 1.40 | 77 |
| Blood, dev build | 3,282 |  | 3,344 (3,344–3,345) | 694 | 287 | 3.34 | 78 |
| Python | 4,423 |  | 5,507 (5,431–5,584) |  |  | 5.48 | 224 |

Sangam, run again unchanged: 95.9 (93.0–101) ms. The program and then five edits of its reading part, one after another: 93.6, 92.9, 95.5, 96.7, 91.7, 98.2 ms.

### Collatz lengths

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 133 |  | 135 (117–143) |  |  | 0.52 | ≤ 35 |
| C, gcc -O3 | 249 |  | 192 (179–210) | 63.2 | 64.2 | 0.76 | ≤ 35 |
| Go | 402 |  | 242 (238–244) | 166 | 166 | 0.93 | ≤ 35 |
| Rust | 510 |  | 133 (130–134) | 490 | 374 | 0.50 | ≤ 35 |
| Blood | 885 |  | 248 (226–262) | 1,279 | 633 | 0.94 | ≤ 35 |
| Blood, dev build | 1,371 |  | 990 (973–1,023) | 987 | 388 | 3.87 | ≤ 35 |
| Node | 5,062 |  | 4,670 (4,398–4,942) |  |  | 4.66 | 50 |
| Bun | 8,104 |  | 6,830 (5,737–7,923) |  |  | 6.84 | ≤ 35 |

Sangam, run again unchanged: 3.5 (2.7–3.9) ms. The program and then five edits of its reading part, one after another: 171, 143, 143, 177, 112, 105 ms.

### Dependent map updates

Compiler `484e065`, 2026-12-28 14:37 UTC.

| Tool | Answer after an edit | … of the report only | First run | First build | Rebuild | CPU s | Peak MB |
|---|--:|--:|--:|--:|--:|--:|--:|
| **Sangam** | 270 |  | 264 (173–283) |  |  | 0.26 | ≤ 35 |
| Rust | 761 |  | 489 (459–505) | 365 | 232 | 0.49 | ≤ 35 |
| Go | 1,100 |  | 842 (714–1,258) | 168 | 173 | 0.85 | ≤ 35 |
| Blood | 1,605 |  | 1,136 (1,090–1,209) | 693 | 460 | 1.13 | ≤ 35 |
| Blood, dev build | 8,711 |  | 7,767 (5,529–10,004) | 623 | 346 | 7.74 | ≤ 35 |
| Python | 9,379 |  | 8,061 (7,827–8,294) |  |  | 8.03 | ≤ 35 |

Sangam, run again unchanged: 199 (164–288) ms. The program and then five edits of its reading part, one after another: 190, 169, 195, 268, 344, 239 ms.

## Not measured

- Compilers newer than the one named above. Work on Sangam went on after this round.
- The Linux search with several processes on 2, 1 and a quarter of a core.
- For the two generated jobs marked "only the report was changed", an edit of the loop that reads the file. `edits.py` has it, but it wasn't timed.
- Any other machine. All of this comes from one virtual machine with 4 cores.

## Versions

rustc 1.100.1 (20ddd0171 2026-11-25), gcc 13.3.0, go version go1.27.5 linux/amd64, blood 0.0.25 (store vintage #e480e909), Python 3.13.18, node v22.24.0, bun 1.4.5, duckdb, polars, numpy, pandas 2.0.1 2.2.0 2.5.3 3.0.5, jq-1.7, ripgrep 14.1.0, grep (GNU grep) 3.11, git version 2.43.0.

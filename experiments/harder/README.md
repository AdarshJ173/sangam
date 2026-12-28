# Twenty harder questions

The 35 questions of [`../followups`](../followups/README.md) are of one kind, the kind that suits Sangam:
[an automated review that we asked for](https://github.com/AdarshJ173/sangam/issues/7) said so, and it is right. These have joins, distinct
counts, percentiles, text filters, order in time and several figures in one answer.

**Written first.** This list was committed before there was a program or a time for any of them, and before we knew whether Sangam can
express them. A question that it can't express counts as a loss. They were written by the same author as the rest of `bench/`, who knows both tools.

## crates.io index, 936 MB of JSON

One line is one version of a package: `name`, `vers`, `deps` (a list with `name`, `kind`, `optional` and more), `yanked`, `pubtime`, `rust_version`.

1. **Distinct:** how many different packages published something in each year?
2. **Distinct:** which 10 packages do the most different other packages depend on, in any version, leaving out `dev` dependencies?
3. **Percentiles:** the median, the 90th and the 99th percentile of the number of versions of a package.
4. **Percentiles:** for each year, the median and the 90th percentile of the number of dependencies of a version.
5. **Join:** which 10 packages have only yanked versions, and yet the most different packages that depend on them?
6. **Latest of each, and join:** taking only the latest version of each package, by time, which 10 packages do the most of them depend on?
7. **Text:** how many versions are an alpha, a beta or a release candidate, by the text after the first `-`, and of how many different packages?
8. **Text and join:** among packages whose name contains `async` or `tokio` and whose first version came in 2021 or later, which 10 have the most versions?
9. **Order in time:** which 10 packages have the longest gap between two versions that follow each other, in days?
10. **Several figures:** for each year, the versions, the different packages, the share that is yanked, and the mean number of dependencies.

## COVID table, 98 MB of CSV

One line is one place on one day, with 67 columns.

1. **Percentiles:** for each continent, the median and the 90th percentile of new cases a day, over the rows that have a number.
2. **Distinct:** on how many different days did each place report new cases above zero? The top 10.
3. **Largest of each group:** in each continent, the place with the most deaths per million, by its last value.
4. **Order in time:** the 10 places with the highest sum of new cases over any 7 rows in a row.
5. **Join:** how many places in each continent have more deaths per million, by their last value, than the median place of their continent?
6. **Join:** India's and the United States' new cases for each month, side by side, with their ratio.
7. **Correlation** between `gdp_per_capita` and the highest `people_fully_vaccinated_per_hundred`, over all places that have both.
8. **Text:** how many rows and how many different places have an `iso_code` that starts with `OWID_`, and which 10 of those places have the most rows?
9. **Order in time:** for the 10 places with the most cases in total, the first date by which half of them were counted.
10. **Several figures:** for each month, new cases, new deaths, the highest `positive_rate`, and the number of different places with new cases.

## Results

Sangam can express all twenty, and both tools gave the same answers in every repeat: [`questions.py`](questions.py). Measured like the
35 questions, with `bench/followups.py --set harder --rounds 6`: compiler 484e065, 2026-12-28, 4 cores, both files in the page cache, the first two repeats
in the order above and the others shuffled.

**On the JSON file DuckDB wins.** With only the needed columns in memory it passed Sangam at the third to sixth question in every repeat, and after ten it had
taken 1.92 s against 2.65. Sangam stayed ahead of a DuckDB that loads all columns, 2.65 s against 4.44, and of one that reads the raw file, 6.55.

**On the CSV it's a tie** after ten questions, 0.30 s each. Sangam was ahead for the first five in every repeat.

**Query against query, DuckDB is faster on all twenty** once its table is loaded, mostly 2 to 6 times.

- Sangam loses most where a question needs `deps`, a list: it doesn't keep lists, so five of the ten JSON questions read the file again. The distinct counts over
  them (2 and 5) are its slowest, about 0.6 s each.
- Question 5 on the CSV starts with the same loop as question 3. Sangam found that loop's result on its disk when 3 had been asked before, and then took about 4 ms.
- Its kept fields take 200 MB for the JSON file, DuckDB's table with the needed columns 26 MB.

Seconds until question n is answered, load included: the median, with the fastest and slowest repeat in brackets.

**crates.io index, 936 MB JSON**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions |
|---|--:|--:|--:|--:|
| **Sangam**, a process each | 0.24 (0.19–0.28) | 0.86 (0.43–0.99) | 1.73 (1.13–2.05) | 2.65 (2.30–2.95) |
| DuckDB, only the needed columns, in memory, kept open | 0.99 (0.82–1.14) | 1.13 (0.98–1.34) | 1.50 (1.17–1.58) | 1.92 (1.67–2.15) |
| DuckDB, in memory, kept open | 2.84 (2.49–3.04) | 2.99 (2.70–3.30) | 3.46 (3.11–3.97) | 4.44 (3.89–4.72) |
| DuckDB, only the needed columns, kept open | 1.53 (1.40–2.06) | 1.68 (1.44–2.19) | 2.03 (1.56–2.21) | 2.32 (2.07–2.82) |
| DuckDB, kept open | 5.22 (3.81–5.50) | 5.31 (3.98–5.68) | 5.55 (4.84–5.94) | 6.45 (4.91–6.84) |
| DuckDB, only the needed columns, a process each | 1.52 (1.39–1.74) | 1.71 (1.59–1.85) | 2.22 (1.79–2.38) | 2.93 (2.72–3.28) |
| DuckDB, a process each | 4.99 (3.48–5.43) | 5.23 (3.69–5.71) | 5.71 (4.57–6.58) | 6.96 (5.21–7.55) |
| DuckDB from Python, a process each | 5.23 (4.56–7.14) | 5.47 (4.83–7.45) | 6.15 (5.97–8.14) | 7.74 (6.82–9.77) |
| DuckDB on the raw file, no load | 0.63 (0.43–0.79) | 1.42 (1.05–1.65) | 3.33 (2.72–3.85) | 6.55 (5.18–7.22) |

Median question: Sangam 201.7 ms, DuckDB kept open 47.2 ms, its command line 128 ms, on the raw file 549 ms.
Loading: 5.05 s, only the needed columns 1.40 s. On disk: Sangam 200 MB, DuckDB 78 MB, only the needed columns 26 MB.

Each question by itself, median ms:

| Question | Sangam | DuckDB in memory, needed columns, loading left out | DuckDB on the raw file |
|---|--:|--:|--:|
| 1. different packages by year | 64 | 29 | 445 |
| 2. most different dependents | 659 | 162 | 832 |
| 3. percentiles of versions | 86 | 9 | 392 |
| 4. percentiles of dependencies by year | 251 | 74 | 716 |
| 5. yanked and still needed | 619 | 158 | 1,096 |
| 6. dependencies of the latest version | 460 | 401 | 1,051 |
| 7. alpha, beta, rc | 72 | 18 | 443 |
| 8. async and tokio since 2021 | 44 | 8 | 359 |
| 9. longest gap between versions | 123 | 46 | 450 |
| 10. year by year | 222 | 92 | 726 |

**Our World in Data COVID, 98 MB CSV**, 6 repeats, 0 answers differ

| | 1 question | 2 questions | 5 questions | 10 questions |
|---|--:|--:|--:|--:|
| **Sangam**, a process each | 0.05 (0.03–0.14) | 0.07 (0.05–0.17) | 0.21 (0.08–0.23) | 0.30 (0.29–0.32) |
| DuckDB, only the needed columns, in memory, kept open | 0.20 (0.19–0.22) | 0.21 (0.19–0.24) | 0.25 (0.22–0.26) | 0.30 (0.28–0.30) |
| DuckDB, in memory, kept open | 0.59 (0.52–0.67) | 0.61 (0.53–0.69) | 0.63 (0.55–0.71) | 0.68 (0.61–0.76) |
| DuckDB, only the needed columns, kept open | 0.35 (0.33–0.41) | 0.35 (0.34–0.42) | 0.38 (0.35–0.44) | 0.42 (0.40–0.48) |
| DuckDB, kept open | 1.22 (1.16–1.37) | 1.22 (1.16–1.38) | 1.25 (1.17–1.40) | 1.29 (1.23–1.44) |
| DuckDB, only the needed columns, a process each | 0.42 (0.39–0.47) | 0.49 (0.44–0.54) | 0.70 (0.62–0.78) | 1.04 (0.97–1.12) |
| DuckDB, a process each | 1.21 (1.17–1.47) | 1.28 (1.23–1.53) | 1.50 (1.45–1.73) | 1.85 (1.79–2.13) |
| DuckDB from Python, a process each | 1.28 (1.23–1.36) | 1.41 (1.36–1.49) | 1.81 (1.75–1.87) | 2.47 (2.39–2.60) |
| DuckDB on the raw file, no load | 0.21 (0.18–0.24) | 0.41 (0.34–0.57) | 1.01 (0.88–1.18) | 2.12 (1.89–2.21) |

Median question: Sangam 20.0 ms, DuckDB kept open 5.8 ms, its command line 67 ms, on the raw file 192 ms.
Loading: 1.13 s, only the needed columns 0.33 s. On disk: Sangam 33 MB, DuckDB 29 MB, only the needed columns 5 MB.

Each question by itself, median ms:

| Question | Sangam | DuckDB in memory, needed columns, loading left out | DuckDB on the raw file |
|---|--:|--:|--:|
| 1. percentiles of new cases by continent | 39 | 8 | 192 |
| 2. days with new cases | 27 | 4 | 179 |
| 3. most deaths per million in each continent | 19 | 8 | 202 |
| 4. highest seven rows | 123 | 36 | 214 |
| 5. places above their continent's median | 19 | 9 | 198 |
| 6. India beside the United States | 11 | 5 | 186 |
| 7. wealth and vaccination | 14 | 3 | 186 |
| 8. rows that aren't places | 10 | 3 | 176 |
| 9. half of all cases | 19 | 13 | 328 |
| 10. month by month | 23 | 21 | 206 |

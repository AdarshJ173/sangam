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

Not timed yet. Sangam can express all twenty, and both tools give the same answers: [`questions.py`](questions.py).

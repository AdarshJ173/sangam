# Real inputs

`fetch.py` downloads these at the exact versions below and checks them. The data itself isn't in this repository.

| Input | What it is | Size | Source and version | Licence |
|---|---|---|---|---|
| `crates.jsonl` | Rust's package index: every eighth crate with all its versions, one JSON object a line | 936 MB, 533,377 lines | [rust-lang/crates.io-index](https://github.com/rust-lang/crates.io-index) at `e53b016d028a` | the repository states none, so it isn't copied here |
| `covid.csv` | Our World in Data's COVID-19 table: 67 columns, most of them often empty | 98 MB, 429,436 lines | [owid/covid-19-data](https://github.com/owid/covid-19-data) at `dc00e7296b17` | CC BY 4.0 |
| `weblog.log` | A public website's access log from May 2015, with one line cut short | 2.4 MB, 10,000 lines | [elastic/examples](https://github.com/elastic/examples) at `6d86454ebb7a` | Apache 2.0 |
| `linux/` | The Linux kernel source tree | 1.9 GB on disk, 98,264 files, 477 of them hidden; the jobs search the other 97,787 | [torvalds/linux](https://github.com/torvalds/linux) at `a79543c10b20` | GPL-2.0 |

Not used, because the benchmark machine's network doesn't reach them: GitHub Archive, New York taxi trips and the
NASA web logs.

import sys
sys.path.pop(0)
import polars as pl
r = pl.scan_csv(sys.argv[1]).group_by("path").agg(pl.len(), pl.col("bytes").sum(), pl.col("ms").mean()).sort(["bytes", "path"], descending=[True, False]).head(10).collect(engine="streaming")
for p, n, b, m in r.rows():
    print(f"{p} {n} {b} {m:.2f}")

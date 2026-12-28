import sys
sys.path.pop(0)
import polars as pl
e = pl.col("status") >= 500
r = (pl.scan_ndjson(sys.argv[1], schema={"path": pl.String, "status": pl.Int64, "ms": pl.Float64}).group_by("path")
     .agg(e.sum().alias("n"), pl.col("ms").filter(e).max().alias("w"), pl.len().alias("c")).collect(engine="streaming"))
print(r["c"].sum(), "requests")
for p, n, w, _ in r.filter(pl.col("n") > 0).sort(["n", "path"], descending=[True, False]).head(10).rows():
    print(f"{n} {w:.3f} {p}")

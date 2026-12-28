import sys
sys.path.pop(0)
import polars as pl
r = pl.scan_ndjson(sys.argv[1], schema={"name": pl.String, "yanked": pl.Boolean}).group_by("name").agg(pl.len().alias("n"), pl.col("yanked").sum().alias("y")).collect(engine="streaming")
print(r["n"].sum(), "versions of", len(r), "crates")
for k, n, y in r.sort(["y", "name"], descending=[True, False]).head(10).select("name", "n", "y").rows():
    print(y, "of", n, k)

import sys
sys.path.pop(0)
import polars as pl
r = pl.scan_csv(sys.argv[1], schema_overrides={"new_cases": pl.Float64, "new_deaths": pl.Float64}, infer_schema_length=0).group_by("location").agg(pl.col("new_cases").sum(), pl.col("new_deaths").max()).sort(["new_cases", "location"], descending=[True, False]).head(10).collect(engine="streaming")
for p, c, w in r.rows():
    print(f"{c:.0f} {w:.0f} {p}")

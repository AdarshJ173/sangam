import sys
sys.path.pop(0)
import pandas as pd
d = pd.read_csv(sys.argv[1], usecols=["location", "new_cases", "new_deaths"])
r = d.groupby("location").agg(c=("new_cases", "sum"), w=("new_deaths", "max")).reset_index().sort_values(["c", "location"], ascending=[False, True]).head(10)
for p, c, w in r.itertuples(index=False):
    print(f"{c:.0f} {w:.0f} {p}")

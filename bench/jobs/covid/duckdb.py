import sys
sys.path.pop(0)
import duckdb
for p, c, w in duckdb.sql(f"select location, sum(new_cases::double) c, max(new_deaths::double) from read_csv('{sys.argv[1]}', all_varchar=true, header=true, delim=',', quote='\"', escape='\"') group by location order by c desc nulls last, location limit 10").fetchall():
    print(f"{c:.0f} {w:.0f} {p}")

import sys
sys.path.pop(0)
import duckdb
for r in duckdb.sql(f"select path, count(*), sum(bytes) b, avg(ms) from read_csv('{sys.argv[1]}') group by path order by b desc, path limit 10").fetchall():
    print(f"{r[0]} {r[1]} {r[2]} {r[3]:.2f}")

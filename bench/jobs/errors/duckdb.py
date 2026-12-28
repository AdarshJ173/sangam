import sys
sys.path.pop(0)
import duckdb
t = f"read_json('{sys.argv[1]}', format='newline_delimited', columns={{path:'VARCHAR', status:'BIGINT', ms:'DOUBLE'}})"
r = duckdb.sql(f"select path, count(*) filter (status >= 500) n, max(ms) filter (status >= 500) w, count(*) c from {t} group by path").fetchall()
print(sum(x[3] for x in r), "requests")
for p, n, w, _ in sorted((x for x in r if x[1]), key=lambda x: (-x[1], x[0]))[:10]:
    print(f"{n} {w:.3f} {p}")

import sys
sys.path.pop(0)
import duckdb
t = f"read_csv('{sys.argv[1]}', header=false, delim=' ', quote='\"', columns={{ip:'VARCHAR', a:'VARCHAR', b:'VARCHAR', t:'VARCHAR', r:'VARCHAR', s:'BIGINT', n:'BIGINT', x:'VARCHAR', u:'VARCHAR'}})"
r = duckdb.sql(f"select s, split_part(r, ' ', 1), count(*), sum(n) from {t} group by all").fetchall()
st, by = {}, {}
for s, m, n, b in r:
    st[s] = st.get(s, 0) + n
    by[m] = by.get(m, 0) + b
for d in (st, by):
    for k in sorted(d):
        print(k, d[k])

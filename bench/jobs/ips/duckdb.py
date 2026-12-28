import sys
sys.path.pop(0)
import duckdb
t = f"read_csv('{sys.argv[1]}', header=false, delim=' ', quote='\"', columns={{ip:'VARCHAR', a:'VARCHAR', b:'VARCHAR', t:'VARCHAR', r:'VARCHAR', s:'BIGINT', n:'BIGINT', x:'VARCHAR', u:'VARCHAR'}})"
duckdb.sql(f"create table q as select ip, sum(n) b from {t} group by ip")
print(duckdb.sql("select count(*) from q").fetchall()[0][0], "addresses")
for ip, b in duckdb.sql("select ip, b from q where b > 250000 order by b desc, ip limit 10").fetchall():
    print(b, ip)

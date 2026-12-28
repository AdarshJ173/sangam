import sys
sys.path.pop(0)
import duckdb
t = f"read_json('{sys.argv[1]}', format='newline_delimited', columns={{name:'VARCHAR', yanked:'BOOLEAN'}})"
duckdb.sql(f"create table q as select name, count(*) n, count(*) filter (yanked) y from {t} group by name")
print("{} versions of {} crates".format(*duckdb.sql("select sum(n), count(*) from q").fetchall()[0]))
for k, n, y in duckdb.sql("select name, n, y from q order by y desc, name limit 10").fetchall():
    print(y, "of", n, k)

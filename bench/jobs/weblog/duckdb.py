import sys
sys.path.pop(0)
import duckdb
# As text lines, not CSV: one line in this log ends inside a quoted field, and read_csv drops it.
t = f"(select unnest(string_split(content, chr(10))) l from read_text('{sys.argv[1]}'))"
duckdb.sql(f"""create table q as select split_part(split_part(l, '"', 2), ' ', 2) p, split_part(split_part(l, '"', 3), ' ', 2)::int s from {t} where l <> ''""")
for r in duckdb.sql("select s, count(*) from q group by s order by s").fetchall():
    print(*r)
for r in duckdb.sql("select count(*) n, p from q where s = 404 group by p order by n desc, p limit 10").fetchall():
    print(*r)

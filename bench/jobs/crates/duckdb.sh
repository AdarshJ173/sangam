duckdb -batch -noheader -list -separator ' ' -c "
create temp table q as select name, count(*) n, count(*) filter (yanked) y from read_json('$1', format='newline_delimited', columns={name: 'VARCHAR', yanked: 'BOOLEAN'}) group by name;
select sum(n) || ' versions of ' || count(*) || ' crates' from q;
select y, 'of', n, name from q order by y desc, name limit 10;"

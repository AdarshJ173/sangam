duckdb -batch -readonly -noheader -list -separator ' ' "$1" -c "
create temp table q as select name, count(*) n, count(*) filter (yanked) y from crates group by name;
select sum(n) || ' versions of ' || count(*) || ' crates' from q;
select y, 'of', n, name from q order by y desc, name limit 10;"

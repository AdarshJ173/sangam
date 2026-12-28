# As text lines, not CSV: one line in this log ends inside a quoted field, and read_csv drops it.
duckdb -batch -noheader -list -separator ' ' -c "
create temp table q as select split_part(split_part(l, '\"', 2), ' ', 2) p, split_part(split_part(l, '\"', 3), ' ', 2)::int s
  from (select unnest(string_split(content, chr(10))) l from read_text('$1')) where l <> '';
select s, count(*) from q group by s order by s;
select count(*) n, p from q where s = 404 group by p order by n desc, p limit 10;"

# Giving the file's shape and reading text saves DuckDB a third of its time: it needn't guess the types of 67 columns.
duckdb -batch -noheader -list -separator ' ' -c "
select round(c)::bigint, coalesce(w, 0)::bigint, location from (
  select location, sum(new_cases::double) c, max(new_deaths::double) w from read_csv('$1', all_varchar=true, header=true, delim=',', quote='\"', escape='\"') group by location order by c desc nulls last, location limit 10);"

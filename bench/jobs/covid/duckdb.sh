duckdb -batch -noheader -list -separator ' ' -c "
select round(c)::bigint, coalesce(w, 0)::bigint, location from (
  select location, sum(new_cases) c, max(new_deaths) w from read_csv('$1') group by location order by c desc nulls last, location limit 10);"

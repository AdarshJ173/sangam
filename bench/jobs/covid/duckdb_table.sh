duckdb -batch -readonly -noheader -list -separator ' ' "$1" -c "
select round(c)::bigint, coalesce(w, 0)::bigint, location from (
  select location, sum(new_cases) c, max(new_deaths) w from covid group by location order by c desc nulls last, location limit 10);"

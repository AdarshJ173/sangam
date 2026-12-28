#!/bin/bash
# Question 2. load.sh extracts and loads the log once (kept in w/).
cd "$(dirname "$0")"; ./load.sh || exit 1
/usr/local/bin/duckdb -bail -readonly w/l.duckdb -list -noheader -separator ',' > out/2.txt <<'SQL'
create temp macro p1(a,b) as printf('%.1f', ((2000*a+b)//(2*b))/10.0::double);   -- percent, half up, exact integers
create temp macro p2(a,b) as printf('%.2f', ((20000*a+b)//(2*b))/100.0::double);
with x as (select yr, id, secs, row_number() over (partition by yr order by secs nulls last, id) k, count(secs) over (partition by yr) m
           from c left join rvd using(id) where not auto and yr between 2018 and 2026)
select yr, count(*) n, count(secs) r, p2(count(secs),count(*)),
  -- the two middle values (the same one twice if odd): their sum in seconds / 7200 = hours
  printf('%.1f', ((sum(case when k=(m+1)//2 then secs else 0 end + case when k=(m+2)//2 then secs else 0 end)::bigint + 360)//720)/10.0::double),
  p1(count_if(secs<=86400)::bigint, count(secs))
from x group by yr order by yr;
SQL

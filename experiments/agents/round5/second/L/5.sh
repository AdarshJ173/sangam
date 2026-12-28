#!/bin/bash
# Question 5. load.sh extracts and loads the log once (kept in w/).
cd "$(dirname "$0")"; ./load.sh || exit 1
/usr/local/bin/duckdb -bail -readonly w/l.duckdb -list -noheader -separator ',' > out/5.txt <<'SQL'
create temp macro p1(a,b) as printf('%.1f', ((2000*a+b)//(2*b))/10.0::double);   -- percent, half up, exact integers
create temp macro p2(a,b) as printf('%.2f', ((20000*a+b)//(2*b))/100.0::double);
with a as (select c.id, c.yr, c.email author, rw.email rev, count(*) over (partition by c.id) k
           from rw join c using(id) where not c.auto and rw.email<>c.email and rw.email<>'' and yr in (2025,2026))
select rev, count_if(yr=2026) n26, count_if(yr=2025), count(distinct author) filter (yr=2026), p1(count_if(yr=2026 and k=1)::bigint, count_if(yr=2026)::bigint)
from a group by rev having n26>0 order by n26 desc, rev limit 20;
SQL

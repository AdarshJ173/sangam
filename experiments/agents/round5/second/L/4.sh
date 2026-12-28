#!/bin/bash
# Question 4. load.sh extracts and loads the log once (kept in w/).
cd "$(dirname "$0")"; ./load.sh || exit 1
/usr/local/bin/duckdb -bail -readonly w/l.duckdb -list -noheader -separator ',' > out/4.txt <<'SQL'
create temp macro p1(a,b) as printf('%.1f', ((2000*a+b)//(2*b))/10.0::double);   -- percent, half up, exact integers
create temp macro p2(a,b) as printf('%.2f', ((20000*a+b)//(2*b))/100.0::double);
with a as (select yr, regexp_replace(lower(txt), 'https?://\S*', '', 'g') t from rs join c using(id) where yr between 2019 and 2026),
g as (select yr, case when not regexp_matches(t,'\S') then 'none' when contains(t,'luci bisection') then 'bisection'
  when contains(t,'compil') or contains(t,'build') then 'build' when contains(t,'test') or contains(t,'flak') then 'test'
  when contains(t,'crash') then 'crash' else 'other' end g from a)
select yr, count(*) n, p1(count_if(g='none')::bigint,count(*)), p1(count_if(g='bisection')::bigint,count(*)), p1(count_if(g='build')::bigint,count(*)),
  p1(count_if(g='test')::bigint,count(*)), p1(count_if(g='crash')::bigint,count(*)), p1(count_if(g='other')::bigint,count(*))
from g group by yr order by yr;
SQL

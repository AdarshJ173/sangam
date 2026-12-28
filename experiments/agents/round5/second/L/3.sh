#!/bin/bash
# Question 3. load.sh extracts and loads the log once (kept in w/).
cd "$(dirname "$0")"; ./load.sh || exit 1
/usr/local/bin/duckdb -bail -readonly w/l.duckdb -list -noheader -separator '|' > out/3.txt <<'SQL'
create temp macro p1(a,b) as printf('%.1f', ((2000*a+b)//(2*b))/10.0::double);   -- percent, half up, exact integers
create temp macro p2(a,b) as printf('%.2f', ((20000*a+b)//(2*b))/100.0::double);
with a as (select id, email, lower(regexp_replace(regexp_extract(subj,'^\[([^\]]*)\]',1), '^\s+|\s+$', '', 'g')) area
           from c where not auto and yr in (2025,2026) and starts_with(subj,'[')),
g as (select area, count(*) n, count(distinct email) people, count(secs) r from a left join rvd using(id) where area<>'' group by area having n>=300)
select area, n, people, r, p2(r,n) from g order by r::double/n desc, area limit 15;
SQL

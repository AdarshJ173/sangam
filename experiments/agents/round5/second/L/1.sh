#!/bin/bash
# Question 1. load.sh extracts and loads the log once (kept in w/).
cd "$(dirname "$0")"; ./load.sh || exit 1
/usr/local/bin/duckdb -bail -readonly w/l.duckdb -list -noheader -separator ',' > out/1.txt <<'SQL'
create temp macro p1(a,b) as printf('%.1f', ((2000*a+b)//(2*b))/10.0::double);   -- percent, half up, exact integers
create temp macro p2(a,b) as printf('%.2f', ((20000*a+b)//(2*b))/100.0::double);
with p as (select yr, email, count(*) n from c where not auto and yr between 2018 and 2026 group by all),
r as (select *, sum(n) over (partition by yr order by n desc, email rows unbounded preceding) cum,
        row_number() over (partition by yr order by n desc, email) k, sum(n) over (partition by yr) tot from p),
h as (select yr, sum(n)::bigint byp, count(*) people, min(k) filter (2*cum >= tot) half from r group by yr),
a as (select yr, count(*) n, count_if(auto)::bigint au from c where yr between 2018 and 2026 group by yr)
select yr, n, p1(au,n), byp, people, printf('%.1f', ((20*byp+people)//(2*people))/10.0::double), half
from a join h using(yr) order by yr;
SQL

#!/bin/bash
set -euo pipefail
cd /tmp/second/K
mkdir -p out
duckdb=/usr/local/bin/duckdb
"$duckdb" -list -noheader -separator ',' > out/4.txt <<'SQL'
.bail on
-- a/b (a,b integers, b>0) rounded half up, exactly, with k = 1 or 2 decimals, as text
create macro hu1(a,b) as (((20*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 10)::decimal(30,1)::varchar;
create macro hu2(a,b) as (((200*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 100)::decimal(30,2)::varchar;
create table hh as
with c as (select ts::date d, hour(ts) h, count(*) n from read_csv('data/uber-raw-data-janjune-15.csv', header=false, skip=1, delim=',', auto_detect=false, columns={disp:'VARCHAR', ts:'TIMESTAMP', aff:'VARCHAR', loc:'INTEGER'}) group by all)
select x.d, isodow(x.d) wd, y.h, coalesce(c.n,0) n
from (select unnest(generate_series(date '2015-01-01', date '2015-06-30', interval 1 day))::date d) x
cross join range(24) y(h) left join c on c.d=x.d and c.h=y.h;
-- medians are kept doubled (integers): m2 = 2 * median
create table dd as
with s as (select d, wd, sum(n)::bigint n from hh group by all)
select s.*, m2 from s join (select wd, (2*median(n))::bigint m2 from s group by 1) using (wd);
create table hx as
with m as (select wd, h, (2*median(n))::bigint m2 from hh group by all)
select d, h, n, m2 from hh join m using (wd,h)
qualify row_number() over (partition by d order by abs(2*n-m2) desc, h) = 1;
create table r as select dd.d, wd, dd.n, dd.m2, 100*(2*dd.n-dd.m2) num, h, hx.n hn, hx.m2 hm,
  row_number() over (order by num::double/dd.m2, dd.d) lo,
  row_number() over (order by num::double/dd.m2 desc, dd.d) hi
from dd join hx using (d);
select d, ['Mon','Tue','Wed','Thu','Fri','Sat','Sun'][wd], n,
  ((case when num < 0 then -1 else 1 end) * ((20*abs(num) + m2) // (2*m2)) / 10)::decimal(18,1),
  h, hn, hu1(hm,2)
from r where lo <= 10 or hi <= 10
order by lo > 10, case when lo <= 10 then lo else hi end;
SQL

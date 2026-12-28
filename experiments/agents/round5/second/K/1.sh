#!/bin/bash
set -euo pipefail
cd /tmp/second/K
mkdir -p out
duckdb=/usr/local/bin/duckdb
"$duckdb" -list -noheader -separator ',' > out/1.txt <<'SQL'
.bail on
-- a/b (a,b integers, b>0) rounded half up, exactly, with k = 1 or 2 decimals, as text
create macro hu1(a,b) as (((20*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 10)::decimal(30,1)::varchar;
create macro hu2(a,b) as (((200*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 100)::decimal(30,2)::varchar;
set variable f14 = ['data/uber-raw-data-apr14.csv','data/uber-raw-data-may14.csv','data/uber-raw-data-jun14.csv','data/uber-raw-data-jul14.csv','data/uber-raw-data-aug14.csv','data/uber-raw-data-sep14.csv'];
create table h as
  select strptime(t,'%m/%d/%Y %H:%M:%S')::date d, count(*) n from read_csv(getvariable('f14'), header=false, skip=1, delim=',', quote='"', auto_detect=false, columns={t:'VARCHAR', lat:'DECIMAL(12,6)', lon:'DECIMAL(12,6)', base:'VARCHAR'}) group by 1
  union all
  select ts::date d, count(*) n from read_csv('data/uber-raw-data-janjune-15.csv', header=false, skip=1, delim=',', auto_detect=false, columns={disp:'VARCHAR', ts:'TIMESTAMP', aff:'VARCHAR', loc:'INTEGER'}) group by 1;
with cal as (   -- every calendar day of the 12 months, 0 if without pickups
  select c::date d, coalesce(n,0) n
  from (select unnest(generate_series(date '2014-04-01', date '2014-09-30', interval 1 day)) c
        union all select unnest(generate_series(date '2015-01-01', date '2015-06-30', interval 1 day))) x
  left join h on h.d = x.c::date),
m as (
  select strftime(d,'%Y-%m') mon, sum(n)::bigint s, count(*) ndays, max(n) mx,
    min(struct_pack(neg := -n, d := d)).d bd,
    (sum(n) filter (isodow(d) >= 6))::bigint we, count(*) filter (isodow(d) >= 6) nwe,
    (sum(n) filter (isodow(d) < 6))::bigint wd, count(*) filter (isodow(d) < 6) nwd
  from cal group by 1)
select mon, s, hu1(s,ndays), bd, mx, hu2(we*nwd, nwe*wd) from m order by mon;
SQL

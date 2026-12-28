#!/bin/bash
set -euo pipefail
cd /tmp/second/K
mkdir -p out
duckdb=/usr/local/bin/duckdb
"$duckdb" -list -noheader -separator ',' > out/2.txt <<'SQL'
.bail on
-- a/b (a,b integers, b>0) rounded half up, exactly, with k = 1 or 2 decimals, as text
create macro hu1(a,b) as (((20*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 10)::decimal(30,1)::varchar;
create macro hu2(a,b) as (((200*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 100)::decimal(30,2)::varchar;
set variable f14 = ['data/uber-raw-data-apr14.csv','data/uber-raw-data-may14.csv','data/uber-raw-data-jun14.csv'];
create table h as
with a as (select hour(strptime(t,'%m/%d/%Y %H:%M:%S')) h, count(*) n from read_csv(getvariable('f14'), header=false, skip=1, delim=',', quote='"', auto_detect=false, columns={t:'VARCHAR', lat:'DECIMAL(12,6)', lon:'DECIMAL(12,6)', base:'VARCHAR'}) group by 1),
b as (select hour(ts) h, count(*) n from read_csv('data/uber-raw-data-janjune-15.csv', header=false, skip=1, delim=',', auto_detect=false, columns={disp:'VARCHAR', ts:'TIMESTAMP', aff:'VARCHAR', loc:'INTEGER'})
  where ts >= timestamp '2015-04-01' and ts < timestamp '2015-07-01' group by 1)
select x.h, coalesce(a.n,0) a, coalesce(b.n,0) b
from range(24) x(h) left join a on a.h=x.h left join b on b.h=x.h;
select h, a, b, hu2(100*a, (select sum(a)::bigint from h)), hu2(100*b, (select sum(b)::bigint from h)), hu2(b, a)
from h order by h;
SQL

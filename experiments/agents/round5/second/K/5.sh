#!/bin/bash
set -euo pipefail
cd /tmp/second/K
mkdir -p out
duckdb=/usr/local/bin/duckdb
"$duckdb" -list -noheader -separator ',' > out/5.txt <<'SQL'
.bail on
-- a/b (a,b integers, b>0) rounded half up, exactly, with k = 1 or 2 decimals, as text
create macro hu1(a,b) as (((20*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 10)::decimal(30,1)::varchar;
create macro hu2(a,b) as (((200*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 100)::decimal(30,2)::varchar;
set variable f14 = ['data/uber-raw-data-apr14.csv','data/uber-raw-data-may14.csv','data/uber-raw-data-jun14.csv'];
create table z as select "LocationID"::int id,
  case "Zone" when 'JFK Airport' then 'JFK' else 'LGA' end ap
  from read_csv('data/taxi-zone-lookup.csv', header=true, all_varchar=true, delim=',') where "Zone" in ('JFK Airport','LaGuardia Airport');
create table a as select hour(strptime(t,'%m/%d/%Y %H:%M:%S')) // 6 p,
  case when lat between 40.62 and 40.665 and lon between -73.825 and -73.745 then 'JFK'
       when lat between 40.765 and 40.785 and lon between -73.89 and -73.855 then 'LGA' end ap, count(*) n
  from read_csv(getvariable('f14'), header=false, skip=1, delim=',', quote='"', auto_detect=false, columns={t:'VARCHAR', lat:'DECIMAL(12,6)', lon:'DECIMAL(12,6)', base:'VARCHAR'}) group by all;
create table b as select hour(ts) // 6 p, ap, count(*) n
  from read_csv('data/uber-raw-data-janjune-15.csv', header=false, skip=1, delim=',', auto_detect=false, columns={disp:'VARCHAR', ts:'TIMESTAMP', aff:'VARCHAR', loc:'INTEGER'}) left join z on z.id=loc
  where ts >= timestamp '2015-04-01' and ts < timestamp '2015-07-01' group by all;
with x as (
  select k.ap, q.p,
   (select coalesce(sum(n),0)::bigint from a where a.ap=k.ap and a.p=q.p) n14,
   (select coalesce(sum(n),0)::bigint from b where b.ap=k.ap and b.p=q.p) n15,
   (select sum(n)::bigint from a where a.p=q.p) t14, (select sum(n)::bigint from b where b.p=q.p) t15
  from (values ('JFK'),('LGA')) k(ap), range(4) q(p))
select ap, ['night','morning','afternoon','evening'][p+1], n14, n15, hu2(n15,n14), hu2(100*n14,t14), hu2(100*n15,t15)
from x order by ap, p;
SQL

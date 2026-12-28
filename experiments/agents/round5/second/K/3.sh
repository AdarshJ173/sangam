#!/bin/bash
set -euo pipefail
cd /tmp/second/K
mkdir -p out
duckdb=/usr/local/bin/duckdb
"$duckdb" -list -noheader -separator '|' > out/3.txt <<'SQL'
.bail on
-- a/b (a,b integers, b>0) rounded half up, exactly, with k = 1 or 2 decimals, as text
create macro hu1(a,b) as (((20*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 10)::decimal(30,1)::varchar;
create macro hu2(a,b) as (((200*a::hugeint + b) // (2*b::hugeint))::decimal(30,0) / 100)::decimal(30,2)::varchar;
create table z as select "LocationID"::int id, "Borough" borough, "Zone" zone from read_csv('data/taxi-zone-lookup.csv', header=true, all_varchar=true, delim=',');
create table p as
  select loc, count(*) filter (month(ts)=1) jan, count(*) filter (month(ts)=6) jun
  from read_csv('data/uber-raw-data-janjune-15.csv', header=false, skip=1, delim=',', auto_detect=false, columns={disp:'VARCHAR', ts:'TIMESTAMP', aff:'VARCHAR', loc:'INTEGER'}) where year(ts)=2015 group by 1;
select p.loc, z.zone, z.borough, hu1(jan,31), hu1(jun,30), hu2(jun*31, jan*30)
from p left join z on z.id=p.loc
where jan >= 1000 and p.loc not in (264,265)
order by (jun*31)::double/(jan*30)::double desc, p.loc limit 20;
SQL

#!/bin/sh
cd "$(dirname "$0")" || exit 1
mkdir -p out
/usr/local/bin/duckdb -bail -list -noheader > out/3.txt <<'SQL'
-- num/den with d decimals, half away from zero, in exact integer arithmetic
create macro scaled(num, den, d) as (2 * abs(num::hugeint) * (10^d)::hugeint + den::hugeint) // (2 * den::hugeint);
create macro fmt(num, den, d) as
  case when num < 0 and scaled(num, den, d) > 0 then '-' else '' end
  || (scaled(num, den, d) // (10^d)::hugeint)::varchar || '.'
  || lpad((scaled(num, den, d) % (10^d)::hugeint)::varchar, d, '0');
create temp table p as
select id, asg, substr(dp, 1, 4)::int y, cna, adp from (
  select json->>'$.cveMetadata.cveId' id, json->>'$.cveMetadata.assignerShortName' asg, json->>'$.cveMetadata.datePublished' dp,
    json->>'$.cveMetadata.state' st, json->'$.containers.cna.problemTypes' cna, json->'$.containers.adp' adp
  from read_ndjson_objects('data/cve.jsonl', maximum_object_size=200000000)) where st = 'PUBLISHED' and substr(dp, 1, 4) in ('2025', '2026');
create temp table pt as
select id, asg, y, unnest(from_json(cna, '["JSON"]')) q from p
union all
select id, asg, y, unnest(from_json(a->'$.problemTypes', '["JSON"]')) from (select id, asg, y, unnest(from_json(adp, '["JSON"]')) a from p);
create temp table w as
select distinct id, asg, y, d->>'cweId' cwe
from pt, unnest(from_json(q->'$.descriptions', '["JSON"]')) u(d) where trim(coalesce(d->>'cweId', '')) <> '';
with den as (select count(distinct id) filter (y = 2025) d25, count(distinct id) filter (y = 2026) d26 from w),
c as (select cwe, count(*) filter (y = 2025) n25, count(*) filter (y = 2026) n26 from w group by cwe order by n26 desc, cwe limit 20),
m as (select cwe, asg, count(*) k from w where y = 2026 group by cwe, asg
      qualify row_number() over (partition by cwe order by k desc, asg) = 1)
select cwe || ',' || n25 || ',' || n26 || ',' || fmt(100 * n25, d25, 2) || ',' || fmt(100 * n26, d26, 2) || ','
  || fmt(100 * (n26 * d25 - n25 * d26), d25 * d26, 2) || ',' || asg || ',' || k
from c join m using (cwe), den order by n26 * d25 - n25 * d26 desc, cwe;
SQL

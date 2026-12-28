#!/bin/sh
cd "$(dirname "$0")" || exit 1
mkdir -p out
/usr/local/bin/duckdb -bail -list -noheader > out/2.txt <<'SQL'
-- num/den with d decimals, half away from zero, in exact integer arithmetic
create macro scaled(num, den, d) as (2 * abs(num::hugeint) * (10^d)::hugeint + den::hugeint) // (2 * den::hugeint);
create macro fmt(num, den, d) as
  case when num < 0 and scaled(num, den, d) > 0 then '-' else '' end
  || (scaled(num, den, d) // (10^d)::hugeint)::varchar || '.'
  || lpad((scaled(num, den, d) % (10^d)::hugeint)::varchar, d, '0');
create temp table p as
select asg, substr(dp, 1, 4)::int y from (
  select json->>'$.cveMetadata.assignerShortName' asg, json->>'$.cveMetadata.datePublished' dp, json->>'$.cveMetadata.state' st
  from read_ndjson_objects('data/cve.jsonl', maximum_object_size=200000000)) where st = 'PUBLISHED';
with a as (select asg, count(*) filter (y = 2025) a25, count(*) filter (y = 2026) a26 from p where y in (2025, 2026) group by asg),
n as (select sum(a26) - sum(a25) net from a)
select asg || ',' || a25 || ',' || a26 || ',' || (a26 - a25) || ',' || fmt(100 * (a26 - a25), net, 1)
from a, n order by a26 - a25 desc, asg limit 15;
SQL

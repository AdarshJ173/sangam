#!/bin/sh
cd "$(dirname "$0")" || exit 1
mkdir -p out
/usr/local/bin/duckdb -bail -list -noheader > out/1.txt <<'SQL'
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
with a as (select y, asg, count(*) c from p group by all),
r as (select *, row_number() over (partition by y order by c desc, asg) rn from a),
t as (select y, sum(c) n, count(asg) k, sum(c) filter (rn <= 5) t5 from r group by y)
select t.y || ',' || t.n || ',' || fmt(100 * (t.n - b.n), b.n, 1) || ',' || t.k || ',' || fmt(100 * t.t5, t.n, 1)
from t join t b on b.y = t.y - 1 where t.y between 2017 and 2026 order by t.y;
SQL

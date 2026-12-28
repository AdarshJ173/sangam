#!/bin/sh
cd "$(dirname "$0")" || exit 1
mkdir -p out
/usr/local/bin/duckdb -bail -list -noheader > out/4.txt <<'SQL'
-- num/den with d decimals, half away from zero, in exact integer arithmetic
create macro scaled(num, den, d) as (2 * abs(num::hugeint) * (10^d)::hugeint + den::hugeint) // (2 * den::hugeint);
create macro fmt(num, den, d) as
  case when num < 0 and scaled(num, den, d) > 0 then '-' else '' end
  || (scaled(num, den, d) // (10^d)::hugeint)::varchar || '.'
  || lpad((scaled(num, den, d) % (10^d)::hugeint)::varchar, d, '0');
create temp table p as
select id, substr(dp, 1, 10)::date pub, aff, adp from (
  select json->>'$.cveMetadata.cveId' id, json->>'$.cveMetadata.datePublished' dp, json->>'$.cveMetadata.state' st,
    json->'$.containers.cna.affected' aff, json->'$.containers.adp' adp
  from read_ndjson_objects('data/cve.jsonl', maximum_object_size=200000000)) where st = 'PUBLISHED' and adp is not null;
create temp table k as  -- every record has at most one kev entry (checked)
select id, pub, aff, min(substr(m->>'$.other.content.dateAdded', 1, 10)::date) added
from (select id, pub, aff, unnest(from_json(a->'$.metrics', '["JSON"]')) m
      from (select id, pub, aff, unnest(from_json(adp, '["JSON"]')) a from p))
where m->>'$.other.type' = 'kev' and m->>'$.other.content.dateAdded' >= '2024-01-01' group by all;
create temp table v as
select distinct id, added - pub as delay, lower(regexp_replace(e->>'vendor', '^\s+|\s+$', '', 'g')) vendor
from k, unnest(from_json(aff, '["JSON"]')) u(e);
with o as (select *, row_number() over (partition by vendor order by delay, id) rn, count(*) over (partition by vendor) n
           from v where vendor is not null and vendor not in ('', 'n/a')),
g as (select vendor, max(n) n, sum(delay) filter (rn in ((n + 1) // 2, n // 2 + 1)) s,
        count(*) filter (rn in ((n + 1) // 2, n // 2 + 1)) c,
        count(*) filter (delay <= 0) byp, count(*) filter (delay > 30) aft from o group by vendor)
select vendor || '|' || n || '|' || fmt(s, c, 1) || '|' || byp || '|' || aft
from g where n >= 5 order by n desc, vendor;
SQL

#!/bin/sh
cd "$(dirname "$0")" || exit 1
mkdir -p out
/usr/local/bin/duckdb -bail -list -noheader > out/5.txt <<'SQL'
create temp table p as
select json->>'$.cveMetadata.cveId' id, json->>'$.cveMetadata.assignerShortName' asg, json->>'$.cveMetadata.datePublished' dp,
  json->'$.containers.cna.affected[0]' aff, json->'$.containers.cna.metrics' cm, json->'$.containers.cna.descriptions' de,
  json->'$.containers.adp' adp
from read_ndjson_objects('data/cve.jsonl', maximum_object_size=200000000)
where json->>'$.cveMetadata.state' = 'PUBLISHED' and json->>'$.cveMetadata.datePublished' >= '2026-12-01';
create temp table am as
select id, unnest(from_json(a->'$.metrics', '["JSON"]')) m from (select id, unnest(from_json(adp, '["JSON"]')) a from p);
create temp table allm as from am union all select id, unnest(from_json(cm, '["JSON"]')) from p;
create temp table opt as
select id, key k, value v from (
  select id, unnest(from_json(m->'$.other.content.options', '["JSON"]')) o from am where m->>'$.other.type' = 'ssvc'), 
  lateral (select e.key as key, e.value as value from unnest(map_entries(from_json(o, '"MAP(VARCHAR, VARCHAR)"'))) u(e));
create temp table sc as
select id, max((json_extract_string(m, '$."' || k || '".baseScore'))::decimal(4,2)) s
from allm, unnest(json_keys(m)) u(k) where k like 'cvss%' group by id;
select id || '|' || substr(dp, 1, 10) || '|' || s::decimal(4,1) || '|' || coalesce(aff->>'vendor', '') || '|' || coalesce(aff->>'product', '') || '|' || asg
from p join sc using (id)
where s >= 9.8
  and id in (select id from opt where k = 'Exploitation' and v in ('poc', 'active'))
  and id in (select id from opt where k = 'Automatable' and v = 'yes')
  and id in (select id from opt where k = 'Technical Impact' and v = 'total')
  and id not in (select id from am where m->>'$.other.type' = 'kev')
  and id in (select id from p, unnest(from_json(de, '["JSON"]')) u(d) where d->>'value' ilike '%unauthenticated%')
order by s desc, split_part(id, '-', 2)::int, split_part(id, '-', 3)::bigint;
SQL

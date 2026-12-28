#!/bin/bash
# Second method: DuckDB for the JSON file and awk for the log, sharing nothing with reference.py.
# second.sh DATA OUT
D=$1; O=$2; mkdir -p "$O"; export LC_ALL=C
duckdb -no-agent -noheader -list -separator ' ' <<S
create temp table v as select name, pubtime t, yanked y, row_number() over () i,
  len(list_filter(deps, lambda d: d.kind = 'normal' and coalesce(d.package, d.name) = 'tokio')) > 0 k
  from read_json('$D/crates.jsonl', format='newline_delimited', columns={name:'VARCHAR', pubtime:'VARCHAR', yanked:'BOOLEAN', deps:'STRUCT(name VARCHAR, kind VARCHAR, package VARCHAR)[]'});
.output $O/H1.txt
select t[1:4] q, count(*), count(distinct name), count(*) filter (y) from v group by q order by q;
.output $O/H2.txt
create temp table c as select name, count(*) n, min(t) f, bool_or(k) e, arg_max(k, i) l from v group by name;
select 'new', count(*) from c where f >= '2026' and f < '2027';
select n, name from c where f >= '2026' and f < '2027' order by n desc, name limit 10;
.output $O/H3.txt
select t[1:4] q, count(*) filter (k), printf('%.1f', 100 * count(*) filter (k) / count(*)) from v group by q having count(*) filter (k) > 0 order by q;
.output $O/H4.txt
select 'kept', count(*) from c where e and l;
select 'dropped', count(*) from c where e and not l;
select n, name from c where e and not l order by n desc, name limit 10;
.output $O/H5.txt
with d as (select t[1:10] q, name, count(*) n from v group by all), r as (select *, sum(n) over (partition by q) s, row_number() over (partition by q order by n desc, name) z from d)
  select q, s::bigint, name, n from r where z = 1 order by s desc, q limit 5;
S
mawk=$(command -v mawk || command -v awk)
$mawk -v O="$O" '
function done_() { if (y == "") return; n[y]++; if (mg) m[y]++; if (fx) f[y]++; if (fx && st) both++; else if (fx) only++; else if (st) so++
  if (y == "2025" && !mg && (p = index(sub_, ":"))) { t = substr(sub_, 1, p - 1); gsub(/^[ \t]+|[ \t]+$/, "", t); s[tolower(t)]++ } }
/^commit [0-9a-f]+$/ && length($0) == 47 { done_(); y = ""; mg = fx = st = 0; sub_ = ""; body = 0; next }
!body && /^Merge:/ { mg = 1; next }
!body && /^Author:/ { a = $0; sub(/>[^>]*$/, "", a); sub(/^.*</, "", a); if (index(a, "@")) { sub(/^.*@/, "", a); d[tolower(a)]++ } next }
!body && /^Date:/ { y = substr($2, 1, 4); next }
!body && /^$/ { body = 1; next }
body == 1 { sub_ = $0; body = 2 }
body && /^[ \t]*Fixes: [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]/ { fx = 1 }
body && /stable@(vger\.)?kernel\.org/ { st = 1 }
END { done_()
  for (q in n) print q, n[q], m[q] + 0 | "sort > " O "/I1.txt"
  for (q in d) print d[q], q | "sort -k1,1nr -k2,2 | head -10 > " O "/I2.txt"
  for (q in n) if (q >= 2015 && q <= 2026) printf "%s %d %.1f\n", q, f[q], 100 * f[q] / n[q] | "sort > " O "/I3.txt"
  printf "both %d\nfix-only %d\nstable-only %d\n", both, only, so > (O "/I4.txt")
  for (q in s) print s[q], q | "sort -k1,1nr -k2 | head -10 > " O "/I5.txt" }' "$D/gitlog.txt"

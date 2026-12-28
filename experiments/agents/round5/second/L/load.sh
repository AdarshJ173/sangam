#!/bin/bash
# Builds w/l.duckdb from the extracted fields, unless already there.
cd "$(dirname "$0")"; ./prep.sh || exit 1
[ -f w/loaded ] && exit 0
rm -f w/l.duckdb
/usr/local/bin/duckdb -bail w/l.duckdb -list -noheader <<'SQL' && touch w/loaded
set timezone='UTC';
create macro rd(f) as table select string_split(line, chr(1)) f from read_csv(f, columns={line:'VARCHAR'}, auto_detect=false, header=false,
  delim=E'\x1d\x1e', quote='', escape='', strict_mode=false, max_line_size=100000000);
create table c as select f[1]::int id, f[2] hash, f[3][1:4]::int yr, epoch(strptime(f[3],'%Y-%m-%d %H:%M:%S %z'))::bigint t, f[4] email, f[5] subj,
  (ends_with(f[4],'gserviceaccount.com') or regexp_matches(split_part(f[4],'@',1), '(-bot|\+robot|\[bot\]|-roller|-autoroll|-autoroller)$')) auto
  from rd('w/commits.txt');
create table rv as select f[1]::int id, f[2] hash from rd('w/reverts.txt');
create table rw as select distinct f[1]::int id, f[2] email from rd('w/reviews.txt');
create table rs as select f[1]::int id, f[2] txt from rd('w/reasons.txt');
-- commits by people that were reverted, with the seconds to the earliest revert
create table rvd as select c.id, min(r.t)-any_value(c.t) secs from c join rv using(hash) join c r on r.id=rv.id where not c.auto group by c.id;
SQL

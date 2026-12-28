#!/bin/bash
# Second method: awk, jq, grep and SQLite, sharing nothing with reference.py. second.sh DATA OUT
D=$1; O=$2; mkdir -p "$O"; export LC_ALL=C; T=$(mktemp -d)
crates() {
  jq -r '[.name, .yanked, (.rust_version // "-")] | @tsv' $D/crates.jsonl > $T/v
  { awk -F'\t' '{n++; if (!c[$1]++) u++; y+=$2=="true"} END {print "versions " n "\ncrates " u "\nyanked " y}' $T/v
    cut -f1 $T/v | sort | uniq -c | awk '{print $1, $2}' | sort -k1,1nr -k2,2 | head -10; } > $O/E1.txt
  { awk -F'\t' '$3!="-" {n++} END {print "with " n}' $T/v
    awk -F'\t' '$3!="-" {split($3,a,"."); print a[2]==""?a[1]:a[1]"."a[2]}' $T/v | sort | uniq -c | awk '{print $1, $2}' | sort -k1,1nr -k2,2 | head -10; } > $O/E3.txt
  jq -r '.name as $n | [$n, "", 0], (.deps[] | select(.kind=="normal") | [$n, (.package // .name), .optional]) | @tsv' $D/crates.jsonl > $T/d
  awk -F'\t' '$2!="" && !s[$1,$2]++ {c[$2]++} END {for (k in c) print c[k], k}' $T/d | sort -k1,1nr -k2,2 | head -10 > $O/E2a.txt
  tac $T/d | awk -F'\t' '$2=="" {if (done[$1]++==0) {for (k in cur) c[k]++}; delete cur; next} $3=="false" {cur[$2]} END {for (k in c) print c[k], k}' | sort -k1,1nr -k2,2 | head -10 > $O/E2b.txt
}
linux() {
  cd $D/linux
  find . -name '*.c' -type f -print0 | xargs -0 grep -ahHoE '^EXPORT_SYMBOL(_GPL)?\(' --with-filename | awk -F/ 'NF>2 {split($0,a,":"); k=$2; if (a[2]~/GPL/) g[k]++; else p[k]++; t[k]} END {for (k in t) print k, p[k]+0, g[k]+0}' > $T/x
  { awk '{print $2+$3, $0}' $T/x | sort -k1,1nr -k2,2 | head -10 | cut -d' ' -f2-; awk '{p+=$2; g+=$3} END {print "total", p, g}' $T/x; } > $O/F1.txt
  find . -mindepth 2 -name '*.[ch]' -type f -print0 | xargs -0 grep -ac '' | awk '{n=split($0,a,":"); split($0,b,"/"); f[b[2]]++; l[b[2]]+=a[n]} END {for (k in f) print k, f[k], l[k]}' | sort > $T/l
  find . -mindepth 2 -name '*.[ch]' -type f -print0 | xargs -0 grep -acE 'TODO|FIXME' | awk '{n=split($0,a,":"); split($0,b,"/"); h[b[2]]+=a[n]} END {for (k in h) print k, h[k]}' | sort > $T/h
  join $T/l $T/h | sort -k4,4nr -k1,1 | head -10 > $O/F2.txt
  find . -name '*.[ch]' -type f -print0 | xargs -0 grep -ahm1 'SPDX-License-Identifier:' | sed -E 's/^.*SPDX-License-Identifier://; s#\*/.*##; s/^[[:space:]]+//; s/[[:space:]]+$//' > $T/s
  { sort $T/s | uniq -c | sed -E 's/^ +//' | sort -k1,1nr -k2 | head -10; echo "none $(( $(find . -name '*.[ch]' -type f | wc -l) - $(wc -l < $T/s) ))"; } > $O/F3.txt
}
covid() {
  python3 -I - "$D/covid.csv" "$O" <<'P'
import csv, sqlite3, sys
r = csv.reader(open(sys.argv[1], newline="", encoding="utf-8")); h = next(r); db = sqlite3.connect(":memory:")
w = ["continent", "location", "date", "new_cases", "total_deaths_per_million", "new_deaths_smoothed"]; ix = [h.index(c) for c in w]
db.execute(f"create table t (i integer primary key, {','.join(w)})")
db.executemany("insert into t values (null,?,?,?,?,?,?)", ([x[i] for i in ix] for x in r))
def out(f, q):
    with open(f"{sys.argv[2]}/{f}", "w") as o:
        for row in db.execute(q): print(*row, file=o)
out("G1.txt", "select continent, location, v from (select *, total_deaths_per_million v, row_number() over (partition by continent order by cast(total_deaths_per_million as real) desc, i) k from t where continent<>'' and total_deaths_per_million<>'') where k=1 order by 1")
out("G2a.txt", "select substr(date,1,4) y, continent, printf('%.0f', sum(cast(new_cases as real))) from t where continent<>'' group by 1,2 order by 1,2")
out("G2b.txt", "with a as (select substr(date,1,7) m, continent c, sum(cast(new_cases as real)) s from t where continent<>'' and date like '2021%' group by 1,2) select m, group_concat(c||'='||printf('%.1f',100*s/(select sum(s) from a b where b.m=a.m)),' ' order by c) from a group by m order by m")
out("G3.txt", """with u as (select *, i - row_number() over (partition by location order by i) g from t where cast(new_deaths_smoothed as real)>1),
 r as (select location l, count(*) n, min(date) a, max(date) b from u group by location, g), k as (select *, row_number() over (partition by l order by n desc, a) z from r) select l, n, a, b from k where z=1 order by n desc, l limit 10""")
P
}
crates & (linux) & covid & wait; rm -r "$T"

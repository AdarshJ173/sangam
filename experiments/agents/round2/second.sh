#!/bin/bash
# Second method: the same answers with awk, jq, SQLite, grep and Python's tokenizer, sharing nothing with
# reference.py. second.sh DATA OUT, then `diff -r answers OUT`.
D=$1; O=$2; mkdir -p "$O"; export LC_ALL=C; T=$(mktemp -d)
iso() { sed -E 's#^([0-9]+)/May/2015#2015-05-\1 &#; s#^([0-9]+)/Jun/2015#2015-06-\1 &#' | sort -s -k1,1 | cut -d' ' -f2-; }

{ awk '{d=substr($4,2,11); n[d]++; if (!s[d,$1]++) u[d]++} END {for (d in n) print d, n[d], u[d]}' $D/nginx.log | iso
  awk '{print substr($4,2,11), substr($4,14,2)}' $D/nginx.log | sort | uniq -c | sort -rn | head -1 | awk '{print "busiest", $2, $3, $1}'; } > $O/A1.txt
grep -E 'HTTP/1.1" status: [0-9]+ len' $D/openstack.log | sed -E 's/.*"([A-Z]+) ([^ ]+) HTTP.*time: ([0-9.]+).*/\1 \2 \3/; s/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/ID/g; s/[0-9a-f]{32}/ID/g' > $T/os
{ awk '{k=$1" "$2; n[k]++; s[k]+=$3} END {for (k in n) printf "%d %.3f %s\n", n[k], s[k]/n[k], k}' $T/os | sort -k1,1nr -k4,4 | head -6
  awk '$3>m {m=$3} END {printf "slowest %.3f\n", m}' $T/os; } > $O/A2.txt
grep 'Failed password' $D/ssh2k.log | awk '{for (i=1;i<=NF;i++) if ($i=="from") ip=$(i+1); n[ip]++; if (!f[ip]) f[ip]=$3; l[ip]=$3}
  function s(t, a) {split(t,a,":"); return a[1]*3600+a[2]*60+a[3]}
  END {for (i in n) if (n[i]>=20) print i, n[i], f[i], l[i], s(l[i])-s(f[i])}' | sort -k2,2nr > $O/A3.txt

python3 -I - "$D" "$O" <<'P'
import csv, sqlite3, sys
D, O = sys.argv[1:]
db = sqlite3.connect(":memory:")
for t in ("airports", "countries", "vacc"):
    r = csv.reader(open(f"{D}/{t}.csv", newline="", encoding="utf-8")); h = next(r)
    db.execute(f"create table {t} ({','.join(chr(34) + c + chr(34) for c in h)})")
    db.executemany(f"insert into {t} values ({','.join('?' * len(h))})", r)
def out(f, *qs):
    with open(f"{O}/{f}", "w") as w:
        for q in qs:
            for row in db.execute(q): print(*row, file=w)
out("B1.txt", """with r as (select *, rowid i, row_number() over (partition by type order by elevation_ft='' , cast(elevation_ft as int) desc, rowid) k,
  count(*) over (partition by type) n from airports) select type, n, ident, elevation_ft from r where k=1 order by n desc""")
out("B2.txt", """select count(*) n, c."CLDR display name" from airports a join countries c on c."ISO3166-1-Alpha-2"=a.iso_country where type='heliport' group by 2 order by n desc, 2 limit 10""",
  """select 'unmatched', count(*) from airports where iso_country not in (select "ISO3166-1-Alpha-2" from countries)""")
q = "select location, substr(date,1,7) m, sum(cast(daily_vaccinations as int)) s from vacc group by 1,2"
out("B3a.txt", f"select m, s from ({q}) where location='World' order by s desc limit 3")
out("B3b.txt", f"select location, m, max(s) from ({q}) where location in ('Africa','Asia','Europe','North America','Oceania','South America') group by 1 order by 1")
P

# Functions and docstrings from the token stream, without a syntax tree.
python3 -I - "$D/flask/src/flask" > $O/C1.txt <<'P'
import os, sys, tokenize as t
B = sys.argv[1]; M = A = 0
for p in sorted(os.path.relpath(os.path.join(d, f), B) for d, _, fs in os.walk(B) for f in fs if f.endswith(".py")):
    k = [x for x in t.generate_tokens(open(os.path.join(B, p)).readline) if x.type not in (t.COMMENT, t.NL)]
    m = a = 0
    for i, x in enumerate(k):
        if x.type == t.NAME and x.string == "def" and k[i + 1].string[0] != "_":
            a += 1; j = i; depth = 0
            while not (k[j].string == ":" and depth == 0):
                depth += (k[j].string in "([{") - (k[j].string in ")]}") if k[j].type == t.OP else 0; j += 1
            j += 1
            while k[j].type in (t.NEWLINE, t.INDENT): j += 1
            m += k[j].type != t.STRING
    M += m; A += a
    if m: print(p, m, a)
print("total", M, A)
P
jq -r '.dependencies|keys[]' $D/express/package.json | sort > $T/dep
grep -rhoE "require\(['\"][^.'\"][^'\"]*['\"]\)" --include=*.js $D/express/lib | sed -E "s/require\(['\"]//; s/['\"]\)//" | sort | uniq -c | sort -k1,1nr -k2,2 | while read -r n m; do grep -qxF "$m" $T/dep && echo "$m $n dependency" || echo "$m $n other"; done > $O/C2.txt
(cd $D/django && find . -name '*.py' | while read -r f; do d=$(echo "$f" | cut -d/ -f2); [[ $f == ./*/* ]] || d=.; echo "$d $(grep -c '' "$f") $(grep -cE '^[[:space:]]*$' "$f") $(grep -cE '^[[:space:]]*#' "$f")"; done) |
  awk '{f[$1]++; l[$1]+=$2; b[$1]+=$3; c[$1]+=$4} END {for (d in f) print d, f[d], l[d], b[d], c[d]}' | sort -k3,3nr | head -8 > $O/C3.txt

jq -r '.packages|to_entries[]|select(.key!="")|[(.key|sub("^.*node_modules/";"")), (.value.version//"-")]|@tsv' $D/npm-lock.json > $T/pk
{ echo "packages $(wc -l < $T/pk)"; echo "names $(cut -f1 $T/pk | sort -u | wc -l)"
  grep -v '	-$' $T/pk | sort -u | cut -f1 | uniq -c | awk '{print $1, $2}' > $T/v; echo "several $(awk '$1>1' $T/v | wc -l)"; sort -k1,1nr -k2,2 $T/v | head -5; } > $O/D1.txt
jq -r 'select(.response==200)|[(.request|split(" ")[1]), .bytes]|@tsv' $D/nginx.jsonl | sort -k1,1 -k2,2n |
  awk 'function c(x) {return x==int(x)?x:int(x)+1} function e() {if (n) print p, n, v[c(n/2)], v[c(n*99/100)]} $1!=p {e(); p=$1; n=0} {v[++n]=$2} END {e()}' > $O/D2.txt
jq -r '[.time[0:11], .remote_ip, .response]|join(" ")' $D/nginx.jsonl | awk '{k=$1","$2; a[k]++; if ($3==404) m[k]++} END {for (k in m) {split(k,q,","); printf "%s %s %s,%d,%.1f\n", q[1], q[2], k, m[k], 100*m[k]/a[k]}}' |
  awk '{split($3,z,","); print $1, z[3], $2, $3}' | sort -k2,2nr -k3,3 | iso | cut -d' ' -f4 > $T/m
{ echo day,ip,misses; awk -F, '$3>=100 {print $1","$2","$3}' $T/m; } > $O/D3a.csv
{ echo day,ip,misses,share; awk -F, '$3>=60' $T/m; } > $O/D3b.csv
rm -r "$T"

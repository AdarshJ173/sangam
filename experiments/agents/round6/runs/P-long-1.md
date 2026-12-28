# Run P-long-1

**Given to the agent**

Work only inside /tmp/agents/r6-P-long-1. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

There are five questions about the files in data/ in questions/1.md to questions/5.md. They come one after another, as from a person who asks the next thing after seeing an answer: open a question only after you have saved the answer to the one before. Answer them by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r6-P-long-1/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed with Sangam and saved where the question says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which questions you finished, and anything you're unsure of.

## Turn 1 (14:51:19 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; cat SKILL.md; ls -laR data questions bin | head -50; cat questions/1.md; for f in $(find data -type f | head -8); do echo "== $f"; head -c 1500 $f; done
~~~

Result:

~~~
---
name: sangam
description: Answer questions about large local data files by writing a small Sangam program and running it at once - count, group, filter, join, sort or convert logs, JSON lines, JSON, CSV and text, from megabytes to many gigabytes. Use when a file is too big for Python, awk or jq to be quick, when the same file will be asked several questions, or when the user mentions Sangam or a .sgm file. Needs the `sangam` command (Linux on x86-64).
---

# Sangam

A language for programs you write once and run at once. It looks like Python with braces, checks types before it
runs, compiles in about a millisecond, and uses every core for a `flow` loop. **Write it short**: statements at the
top level, `var by = {}` without a type, record fields listed where the file is read. No struct, `main` or type
is needed for that.

Take Python instead when the files are small (tens of megabytes) or the job needs a library or a parser for some
language: there you won't notice the speed. **Ask everything you know you want in one program**: one pass over
the file can fill any number of maps. For a later question on the same file just write the next program; there is
nothing to load or index, and what the first ones read is kept on disk for the next.

**Start with `sangam look FILE`** when you don't know the file. It reads all of a JSON, CSV or text file and prints its fields,
their types, how often one is missing, their values, and the loop that reads it, with types and defaults filled in.

```sh
sangam look app.jsonl                      # about a second for each GB
sangam run - <<'EOF'                       # program on standard input (quote 'EOF' so the shell leaves it alone)
var by = {}
flow r in json("app.jsonl", {service, ms: float}) { by[r.service] += r.ms }
for s, ms in by.top(10) { print("{ms:.1} {s}") }
EOF
sangam run job.sgm app.jsonl --top 5       # a program with `main` takes arguments, by order or by name
sangam check job.sgm                       # errors only
sangam fix job.sgm                         # apply the fixes that the errors suggest
```

Every program below runs as shown, on the files in `data/`.

## JSON lines, one object per line

<!-- examples/json_logs.sgm -->
```rust
# JSON lines: several questions in one pass, which costs one read of the file.
var by = {}                                       # types come from what goes in, records included
var causes = {}
var hours = {}
flow e in json("data/app.jsonl", {ts, level, service, user: {id: int}, ms: float, error = ""}) {
    by[e.service].n += 1                          # a missing key or field starts at zero or empty
    by[e.service].worst max= e.ms
    by[e.service].ms.push(e.ms)
    by[e.service].users.add(e.user.id)            # a set
    hours[e.ts.first(13)] += 1
    if e.level == "error" {
        by[e.service].errors += 1
        causes[e.error] += 1
    }
}
for name, s in by.sorted() {                      # by key
    print("{name}: {s.n} events, {100 * s.errors / s.n:.1}% errors, median {s.ms.sorted()[s.ms.len() // 2]:.1} ms, worst {s.worst:.1}, {s.users.len()} users")
}
for c, n in causes.top(10) { print(n, c) }        # biggest first, ties by key
for h, n in hours.sorted() { print(h, n) }
```

## A JSON document, or keys you can't name

<!-- examples/package_json.sgm -->
```rust
# A whole JSON document: one object or an array, indented or not. `{str: str}` holds keys you can't name.
for p in json("data/package.json", {name, dependencies: {str: str} = {}, devDependencies: {str: str} = {}}) {
    print("{p.name}: {p.dependencies.len()} dependencies and {p.devDependencies.len()} for development")
    for name, v in p.dependencies.sorted() {
        if !v.starts_with("^") and !v.starts_with("~") { print("pinned", name, v) }
    }
}
let r = from_json(r#"{"name": "inline", "tags": ["a", "b"]}"#, {name, tags: [str]})     # from text
print(r.name, r.tags.join(","))
```

## Patterns and times

<!-- examples/log_dates.sgm -->
```rust
# Patterns and times. `r"..."` keeps backslashes, and `r#"..."#` may hold quotes too. `captures` gives [whole, group 1, ...], or [] without a match.
var by = {}
var kinds = {}
flow line in lines("data/access.log") {
    let m = line.captures(r#"^(\S+) .*\[([^\]]+)\] "(\w+) (\S+)"#)
    if m.len() == 0 { continue }
    let t = time(m[2])                            # seconds since 1970; knows ISO, log and mail formats
    let key = "{format_time(t, "%Y-%m-%d")} {m[1]}"
    by[key].n += 1
    by[key].first min= t
    by[key].last max= t
    kinds["{m[3]} {m[4].replace_all(r"\d+", "N")}"] += 1
}
for k, v in by.sorted() { print("{k}: {v.n} requests in {v.last - v.first} s") }
for k, n in kinds.top(20) { print("{n:>4}  {k}") }
```

## CSV

<!-- examples/csv_report.sgm -->
```rust
# CSV with a header: fields match columns by name, and columns you don't name are skipped. With `main` a program takes arguments.
fn main(path: str, top: int = 3) reads path {
    var by = {}
    var all = 0.0
    flow o in csv(path, {customer, region, qty: int, price: float}) {
        let amount = o.qty * o.price
        by["{o.region}/{o.customer}"].orders += 1
        by["{o.region}/{o.customer}"].revenue += amount
        all += amount
    }
    for name, t in by.sorted(by: -it.revenue, key).first(top) { print("{name},{t.orders},{t.revenue:.2}") }
    print("total {all:.2}")
}
```

## Text lines with a fixed shape

<!-- examples/access_log.sgm -->
```rust
# Plain text with a fixed shape: `scan` cuts fields out of each line. `{}` skips a piece. Lines that don't match are skipped and counted on standard error.
var status = {}
var bytes = {}
var failed = []
flow r in scan("data/access.log", "{ip} - - [{time}] \"{method} {path} {}\" {status:int} {bytes:int}") {
    status[r.status] += 1
    bytes[r.path] += r.bytes
    if r.status >= 500 { failed.push(r) }
}
for s, n in status.sorted() { print("{s}: {n}") }
for p, n in bytes.top(2) { print("{n} bytes {p}") }
for r in failed { print(r.time[12..17], r.ip, r.method, r.p
[cut]
~~~

## Turn 2 (14:51:20 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; ls -laL data; ls -la out; head -c 1500 data/citylots.json; time bin/sangam look data/citylots.json
~~~

Result:

~~~
total 185344
drwxr-xr-x 2 root root      4096 Dec 28 14:38 .
drwxr-xr-x 5 root root      4096 Dec 28 14:38 ..
-r--r--r-- 1 root root 189778220 Dec 28 14:38 citylots.json
total 8
drwxr-xr-x 2 root root 4096 Dec 28 14:50 .
drwxr-xr-x 5 root root 4096 Dec 28 14:50 ..
{
"type": "FeatureCollection",
"features": [
{ "type": "Feature", "properties": { "MAPBLKLOT": "0001001", "BLKLOT": "0001001", "BLOCK_NUM": "0001", "LOT_NUM": "001", "FROM_ST": "0", "TO_ST": "0", "STREET": "UNKNOWN", "ST_TYPE": null, "ODD_EVEN": "E" }, "geometry": { "type": "Polygon", "coordinates": [ [ [ -122.422003528252475, 37.808480096967251, 0.0 ], [ -122.422076013325281, 37.808835019815085, 0.0 ], [ -122.421102174348633, 37.808803534992904, 0.0 ], [ -122.421062569067274, 37.808601056818148, 0.0 ], [ -122.422003528252475, 37.808480096967251, 0.0 ] ] ] } }
,
{ "type": "Feature", "properties": { "MAPBLKLOT": "0002001", "BLKLOT": "0002001", "BLOCK_NUM": "0002", "LOT_NUM": "001", "FROM_ST": "0", "TO_ST": "0", "STREET": "UNKNOWN", "ST_TYPE": null, "ODD_EVEN": "E" }, "geometry": { "type": "Polygon", "coordinates": [ [ [ -122.42082593937107, 37.808631474146033, 0.0 ], [ -122.420858049679694, 37.808795641369592, 0.0 ], [ -122.419811958704301, 37.808761809714007, 0.0 ], [ -122.42082593937107, 37.808631474146033, 0.0 ] ] ] } }
,
{ "type": "Feature", "properties": { "MAPBLKLOT": "0004002", "BLKLOT": "0004002", "BLOCK_NUM": "0004", "LOT_NUM": "002", "FROM_ST": "0", "TO_ST": "0", "STREET": "UNKNOWN", "ST_TYPE": null, "ODD_EVEN": "E" }, "geometry": { "type": "Polygon", "coordinates": [ [ [ -122.415701204606876, 37.808327252671461, 0.0 ], [ -122.415760743593196, 37.808630700240904, 0.0 ], [ -122.413787891332404, 37.808566801319841, 0.0 ], [ -122.415701204606876, 37.808327252671461, 0.0data/citylots.json: 1 record

  type                     str      "FeatureCollection"
  features                 list     
    each                   record   
      type                 str      always "Feature"
      properties           record   
        MAPBLKLOT          str      "0001001" to "0004002"
        BLKLOT             str      "0001001" to "0004002"
        BLOCK_NUM          str      "0001" to "0004"
        LOT_NUM            str      "001" to "002"
        FROM_ST            str      always "0"
        TO_ST              str      always "0"
        STREET             str      always "UNKNOWN"
        ST_TYPE            null     null in 3
        ODD_EVEN           str      always "E"
      geometry             record   
        type               str      always "Polygon"
        coordinates        list     
          each             list     

flow r in json("data/citylots.json", {type, features: [{type, properties: {MAPBLKLOT, BLKLOT, BLOCK_NUM, LOT_NUM, FROM_ST, TO_ST, STREET, ST_TYPE = "", ODD_EVEN}, geometry: {type, coordinates: [[[float]]]}}]}) { .. }

real	0m0.351s
user	0m0.253s
sys	0m0.028s
~~~

## Turn 3 (14:51:28 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; cat > q1.sgm <<'EOF'
var by = {}
for d in json("data/citylots.json", {features: [{properties: {MAPBLKLOT, STREET = "", ST_TYPE = ""} = {}}]}) {
    for f in d.features {
        let p = f.properties
        if p.STREET == "" or p.STREET == "UNKNOWN" { continue }
        let s = if p.ST_TYPE == "" { p.STREET } else { p.STREET + " " + p.ST_TYPE }
        by[s].n += 1
        by[s].land.add(p.MAPBLKLOT)
    }
}
var out = ""
for s, r in by.sorted(by: -it.n, key).first(20) { out += "{s}|{r.n}|{r.land.len()}\n" }
write("out/1.txt", out)
EOF
time bin/sangam run q1.sgm; cat out/1.txt
cat > chk.sgm <<'EOF'
var c = {}
var ty = {}
var u = {}
for d in json("data/citylots.json", {features: [{properties: {MAPBLKLOT = "", BLKLOT = "", STREET = "~", ST_TYPE = "~", FROM_ST = "~", TO_ST = "~", ODD_EVEN = "~"} = {}, geometry: {type} = {}}]}) {
    for f in d.features {
        let p = f.properties
        c["n"] += 1
        u.add(p.BLKLOT)
        if p.STREET == "~" { c["street null"] += 1 }
        if p.STREET == "UNKNOWN" { c["unk"] += 1 }
        if p.STREET == "" { c["street empty"] += 1 }
        if p.STREET != p.STREET.trim() or p.STREET != p.STREET.upper() { c["odd street {p.STREET}"] += 1 }
        if p.MAPBLKLOT == "" { c["nomap"] += 1 }
        if p.BLKLOT == "" { c["noblk"] += 1 }
        if p.FROM_ST == "~" { c["from null"] += 1 }
        if p.TO_ST == "~" { c["to null"] += 1 }
        c["from<>to"] += int(p.FROM_ST != p.TO_ST)
        ty[p.ST_TYPE] += 1
        ty["geo " + f.geometry.type] += 1
    }
}
print(u.len())
for k, v in c.sorted() { print(k, v) }
for k, v in ty.sorted() { print(k, v) }
EOF
time bin/sangam run chk.sgm
~~~

Result:

~~~
real	0m0.176s
user	0m0.147s
sys	0m0.030s
MASON ST|2651|182
PINE ST|1799|377
MISSION ST|1637|1055
HYDE ST|1550|287
CALIFORNIA ST|1508|800
FOLSOM ST|1384|701
POWELL ST|1198|187
LOMBARD ST|1103|363
KING ST|1074|15
JACKSON ST|1048|578
HARRISON ST|1035|308
SACRAMENTO ST|995|476
21ST AVE|958|949
GREEN ST|951|483
19TH AVE|949|834
PACIFIC AVE|949|481
POST ST|942|225
VAN NESS AVE|925|162
20TH AVE|916|860
35TH AVE|912|907
206560
from null 10053
from<>to 24988
n 206560
street null 10053
to null 10053
unk 2843
ALY 96
AVE 63291
BLVD 4077
CIR 320
CT 1600
DR 5176
HL 9
HWY 279
LN 362
PARK 89
PL 689
PLZ 12
RD 48
ROW 8
ST 110224
STWY 14
TER 1771
WALK 3
WAY 4374
geo  6
geo MultiPolygon 120
geo Polygon 206434
~ 14118

real	0m0.181s
user	0m0.156s
sys	0m0.026s
~~~

## Turn 4 (14:51:30 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; cat questions/2.md
~~~

Result:

~~~
On some of these streets there are many times more lots than pieces of land, so the two are very different things here. How is the city's land shared out?

Sort all pieces of land (different MAPBLKLOT values) into groups by the number of lots on them: 1, 2, 3-5, 6-9, 10-19, 20-49, 50-99, 100-199, 200+. All lots count, with or without an address. For each group, in this order, print: the group's name as written here, the number of pieces of land, the number of lots on them, and the area of the land in hectares (10,000 square metres), rounded to one decimal.

For the area of a piece of land:
- Use the geometry of the first lot in the file with that MAPBLKLOT. A piece of land whose lots have no geometry (null) counts with area 0.
- Turn longitude and latitude into metres by taking one degree of longitude as 88,118 m and one degree of latitude as 110,992 m, and work out the plane area. Ignore the third coordinate.
- A Polygon is a list of rings, the first being the outline and any others holes, whose area is subtracted. A MultiPolygon is a list of such polygons, whose areas are added up.

One line per group, fields separated by a single space.

Save the output as out/2.txt.
~~~

## Turn 5 (14:51:42 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; cat > q2.sgm <<'EOF'
# area in square metres of a polygon: outline minus holes
fn ring(r: [[float]]) -> float {
    var a = 0.0
    if r.len() == 0 { return a }
    let x0 = r[0][0]
    let y0 = r[0][1]
    for i in 0..r.len() {
        let j = if i + 1 == r.len() { 0 } else { i + 1 }
        a += (r[i][0] - x0) * (r[j][1] - y0) - (r[j][0] - x0) * (r[i][1] - y0)
    }
    return abs(a) / 2 * 88118.0 * 110992.0
}
fn poly(p: [[[float]]]) -> float {
    var a = 0.0
    for i, r in p { if i == 0 { a += ring(r) } else { a -= ring(r) } }
    return a
}
var recs = []
flow line in lines("data/citylots.json") {
    if !line.contains("\"BLKLOT\"") { continue }
    let h = from_json(line, {properties: {MAPBLKLOT}, geometry: {type} = {}})
    var area = 0.0
    if h.geometry.type == "Polygon" {
        area = poly(from_json(line, {geometry: {coordinates: [[[float]]]}}).geometry.coordinates)
    } else if h.geometry.type == "MultiPolygon" {
        for p in from_json(line, {geometry: {coordinates: [[[[float]]]]}}).geometry.coordinates { area += poly(p) }
    }
    recs.push({m: h.properties.MAPBLKLOT, t: h.geometry.type, area: area})
}
var land = {}
var late = 0
var differ = 0
for r in recs {
    if !land.has(r.m) { land[r.m] = {n: 0, area: r.area, t: r.t} }
    else {
        if land[r.m].t == "" and r.t != "" { late += 1 }
        if abs(land[r.m].area - r.area) > 0.01 { differ += 1 }
    }
    land[r.m].n += 1
}
let names = ["1", "2", "3-5", "6-9", "10-19", "20-49", "50-99", "100-199", "200+"]
let lows = [1, 2, 3, 6, 10, 20, 50, 100, 200]
var g = [{pieces: 0, lots: 0, area: 0.0} for x in names]
for m, l in land {
    var k = 0
    for i, lo in lows { if l.n >= lo { k = i } }
    g[k].pieces += 1
    g[k].lots += l.n
    g[k].area += l.area
}
var out = ""
for i, s in names { out += "{s} {g[i].pieces} {g[i].lots} {g[i].area / 10000:.1}\n" }
write("out/2.txt", out)
eprint("lots", recs.len(), "pieces", land.len(), "first null, later not:", late, "area differs from first:", differ)
eprint("total ha", [x.area for x in g].sum() / 10000)
EOF
time bin/sangam run q2.sgm; cat out/2.txt
~~~

Result:

~~~
lots 206560 pieces 154216 first null, later not: 0 area differs from first: 0
total ha 9464.981802029426

real	0m0.239s
user	0m0.528s
sys	0m0.054s
1 146919 146919 9108.0
2 3911 7822 104.7
3-5 2121 7234 78.0
6-9 478 3283 23.3
10-19 347 4703 27.5
20-49 278 8181 43.8
50-99 69 4630 28.7
100-199 54 7487 23.8
200+ 39 16301 27.1
~~~

## Turn 6 (14:51:44 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; cat questions/3.md
~~~

Result:

~~~
Most pieces of land carry just one lot, typically a house. We discuss allowing these to be split, so I need to know how big they are along the residential streets.

Take the pieces of land that carry exactly one lot in all, where that lot's STREET is neither null nor UNKNOWN, and group them by street (STREET with ST_TYPE, as before). For the 20 streets with the most such pieces of land print:
1. the street, written as before
2. the number of these pieces of land
3. their median area in square feet, rounded to a whole number. Areas as before; one square foot is 0.09290304 square metres. For an even number take the mean of the two middle ones
4. how many of them are smaller than 2,400 square feet, which is a little under the city's usual 25 by 100 feet
5. how many are 4,800 square feet or larger, so that they could be split into two such lots

Separate the fields with |. Sort by field 2, largest first, then by street in plain ASCII order.

Save the output as out/3.txt.
~~~

## Turn 7 (14:51:51 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; { sed -n '1,/^var recs/p' q2.sgm | head -n -1; cat <<'EOF'
var recs = []
flow line in lines("data/citylots.json") {
    if !line.contains("\"BLKLOT\"") { continue }
    let h = from_json(line, {properties: {MAPBLKLOT, STREET = "", ST_TYPE = ""}, geometry: {type} = {}})
    var area = 0.0
    if h.geometry.type == "Polygon" {
        area = poly(from_json(line, {geometry: {coordinates: [[[float]]]}}).geometry.coordinates)
    } else if h.geometry.type == "MultiPolygon" {
        for p in from_json(line, {geometry: {coordinates: [[[[float]]]]}}).geometry.coordinates { area += poly(p) }
    }
    let p = h.properties
    let s = if p.STREET == "" or p.STREET == "UNKNOWN" { "" } else if p.ST_TYPE == "" { p.STREET } else { p.STREET + " " + p.ST_TYPE }
    recs.push({m: p.MAPBLKLOT, s: s, geo: h.geometry.type, ft: area / 0.09290304})
}
var lots = {}
for r in recs { lots[r.m] += 1 }
var by = {}
var nogeo = 0
var near = 0
for r in recs {
    if lots[r.m] != 1 or r.s == "" { continue }
    if r.geo == "" { nogeo += 1 }
    if abs(r.ft - 2400) < 0.0001 or abs(r.ft - 4800) < 0.0001 { near += 1 }
    by[r.s].n += 1
    by[r.s].ft.push(r.ft)
    if r.ft < 2400 { by[r.s].small += 1 }
    if r.ft >= 4800 { by[r.s].big += 1 }
}
var out = ""
for s, r in by.sorted(by: -it.n, key).first(20) {
    let a = r.ft.sorted()
    let med = (a[(r.n - 1) // 2] + a[r.n // 2]) / 2
    out += "{s}|{r.n}|{round(med)}|{r.small}|{r.big}\n"
    eprint(s, med)
}
write("out/3.txt", out)
eprint("no geometry", nogeo, "borderline", near)
EOF
} > q3.sgm
time bin/sangam run q3.sgm; cat out/3.txt; cat questions/4.md
~~~

Result:

~~~
MISSION ST 2839.8821162933573
21ST AVE 3000.3129390566255
35TH AVE 3000.0741993708534
17TH AVE 3000.352033124027
43RD AVE 3000.368476534426
22ND AVE 3001.429110861673
29TH AVE 2999.9582750687964
34TH AVE 3000.4341791666084
45TH AVE 3000.276892982112
20TH AVE 3001.436372874729
27TH AVE 3000.2255021059163
26TH AVE 3000.533192808944
42ND AVE 2999.862340077929
25TH AVE 3001.0131355003805
28TH AVE 2992.8649228169625
32ND AVE 3000.219147038306
44TH AVE 3000.138764308319
46TH AVE 2999.6988164864124
18TH AVE 2999.755425919982
16TH AVE 3010.1716194680625
no geometry 0 borderline 0

real	0m0.273s
user	0m0.508s
sys	0m0.085s
MISSION ST|1006|2840|285|263
21ST AVE|943|3000|155|16
35TH AVE|903|3000|192|3
17TH AVE|862|3000|124|11
43RD AVE|852|3000|219|14
22ND AVE|849|3001|143|12
29TH AVE|840|3000|177|13
34TH AVE|833|3000|163|21
45TH AVE|830|3000|189|3
20TH AVE|827|3001|114|24
27TH AVE|822|3000|145|15
26TH AVE|821|3001|121|17
42ND AVE|820|3000|208|4
25TH AVE|818|3001|129|26
28TH AVE|818|2993|141|19
32ND AVE|818|3000|140|13
44TH AVE|818|3000|213|13
46TH AVE|812|3000|194|7
18TH AVE|809|3000|121|14
16TH AVE|805|3010|109|17
Now the other end: where is the city packed most densely?

Look at whole blocks. A lot's block is given by the first four characters of its BLOCK_NUM (a fifth character, as in 0306T, only marks a part of the same block). A block's area is the sum of the areas of its pieces of land, each counted once, with areas as before. Leave out blocks with less than 2,000 square metres.

Print the 15 blocks with the most lots per hectare: the block, the number of lots, the number of pieces of land, the area in square metres, rounded to a whole number, the lots per hectare, rounded to one decimal, and the street on which most of the block's lots have their address, written as before (leave out lots whose STREET is null or UNKNOWN; if tied, the first in plain ASCII order; `-` if there is none). Separate the fields with |. Sort by lots per hectare, highest first.

Save the output as out/4.txt.
~~~

## Turn 8 (14:52:02 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; { sed -n '1,/^var recs/p' q3.sgm | head -n -1; cat <<'EOF'
var recs = []
flow line in lines("data/citylots.json") {
    if !line.contains("\"BLKLOT\"") { continue }
    let h = from_json(line, {properties: {MAPBLKLOT, BLOCK_NUM = "", STREET = "", ST_TYPE = ""}, geometry: {type} = {}})
    var area = 0.0
    if h.geometry.type == "Polygon" {
        area = poly(from_json(line, {geometry: {coordinates: [[[float]]]}}).geometry.coordinates)
    } else if h.geometry.type == "MultiPolygon" {
        for p in from_json(line, {geometry: {coordinates: [[[[float]]]]}}).geometry.coordinates { area += poly(p) }
    }
    let p = h.properties
    let s = if p.STREET == "" or p.STREET == "UNKNOWN" { "" } else if p.ST_TYPE == "" { p.STREET } else { p.STREET + " " + p.ST_TYPE }
    recs.push({m: p.MAPBLKLOT, b: p.BLOCK_NUM.first(4), s: s, area: area})
}
var first = {}                      # area of the first lot of each piece of land
var home = {}
var blocks = {}
var seen = {}
var cross = {}
for r in recs {
    if !first.has(r.m) { first[r.m] = r.area; home[r.m] = r.b }
    if home[r.m] != r.b { cross["{r.m} {home[r.m]} {r.b}"] += 1 }
    blocks[r.b].lots += 1
    if r.s != "" { blocks[r.b].st[r.s] += 1 }
    let k = "{r.b}|{r.m}"
    if !seen.has(k) {
        seen.add(k)
        blocks[r.b].land += 1
        blocks[r.b].area += first[r.m]
    }
}
var rows = []
for b, x in blocks {
    if x.area < 2000 { continue }
    var street = "-"
    for s, n in x.st.top(1) { street = s }
    rows.push({b: b, d: x.lots / x.area * 10000, t: "{b}|{x.lots}|{x.land}|{round(x.area)}|{x.lots / x.area * 10000:.1}|{street}"})
}
rows.sort(by: -it.d, it.b)
var out = ""
for r in rows.first(15) { out += r.t + "\n" }
write("out/4.txt", out)
for r in rows[15..18] { eprint(r.t) }
eprint("cross", cross.len(), "blocks", blocks.len(), rows.len(), "short", [b for b in blocks.keys() if b.len() != 4].join(","))
for k, n in cross.sorted().first(40) { eprint(k, n) }
EOF
} > q4.sgm
time bin/sangam run q4.sgm; cat out/4.txt
~~~

Result:

~~~
8704|337|5|12296|274.1|BERRY ST
3773|867|5|32765|264.6|-
3748|359|14|13888|258.5|01ST ST
cross 0 blocks 5123 4996 short 

real	0m0.320s
user	0m0.547s
sys	0m0.097s
0306|2438|20|10092|2415.8|MASON ST
0253|1329|12|10558|1258.8|PINE ST
0026|1272|38|10376|1225.9|HYDE ST
0256|839|26|9914|846.2|POWELL ST
3745|657|3|14173|463.5|SPEAR ST
0762|453|1|9834|460.6|VAN NESS AVE
0275|392|11|10543|371.8|BUSH ST
0060|304|11|9332|325.8|LOMBARD ST
0682|331|5|10483|315.8|POST ST
0599|291|10|9225|315.4|WASHINGTON ST
8702|614|1|19817|309.8|KING ST
3793|236|1|7636|309.1|KING ST
3719|426|6|14090|302.3|MISSION ST
0716|273|10|9203|296.6|OFARRELL ST
0690|252|6|8662|290.9|DANIEL BURNHAM CT
~~~

## Turn 9 (14:52:04 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; cat questions/5.md
~~~

Result:

~~~
People in the densest of these blocks, the first one in your last list, need more open space. Is there any large undivided land within walking distance?

Take the pieces of land that carry exactly one lot and are at least 5,000 square metres in area, in any block. Measure from the centre of the densest block to the centre of each piece of land, as the crow flies, with the same metres per degree as before. The centre of a piece of land is the middle of its bounding box, that is halfway between its smallest and largest longitude and halfway between its smallest and largest latitude. The centre of the block is the middle of the bounding box around all its pieces of land.

Print the 20 nearest, one per line: BLKLOT, the area in square metres, rounded to a whole number, the distance in metres, rounded to a whole number, and the address as FROM_ST, STREET and ST_TYPE with single spaces between them (leave out ST_TYPE if it is null; print `-` instead of the whole address if STREET is null or UNKNOWN). Separate the four fields with |. Sort by distance, nearest first.

Save the output as out/5.txt.
~~~

## Turn 10 (14:52:14 UTC)

**Bash**

~~~
cd /tmp/agents/r6-P-long-1; { sed -n '1,/^var recs/p' q3.sgm | head -n -1; cat <<'EOF'
var recs = []
flow line in lines("data/citylots.json") {
    if !line.contains("\"BLKLOT\"") { continue }
    let h = from_json(line, {properties: {MAPBLKLOT, BLKLOT, BLOCK_NUM = "", FROM_ST = "", STREET = "", ST_TYPE = ""}, geometry: {type} = {}})
    var polys = [[[[0.0]]]]
    polys.clear()
    if h.geometry.type == "Polygon" {
        polys.push(from_json(line, {geometry: {coordinates: [[[float]]]}}).geometry.coordinates)
    } else if h.geometry.type == "MultiPolygon" {
        polys = from_json(line, {geometry: {coordinates: [[[[float]]]]}}).geometry.coordinates
    }
    var area = 0.0
    var x0 = 1e9
    var x1 = -1e9
    var y0 = 1e9
    var y1 = -1e9
    for p in polys {
        area += poly(p)
        for r in p { for c in r {
            x0 = min(x0, c[0]); x1 = max(x1, c[0])
            y0 = min(y0, c[1]); y1 = max(y1, c[1])
        } }
    }
    let p = h.properties
    var s = "-"
    if p.STREET != "" and p.STREET != "UNKNOWN" {
        s = p.FROM_ST + " " + p.STREET
        if p.ST_TYPE != "" { s += " " + p.ST_TYPE }
    }
    recs.push({m: p.MAPBLKLOT, id: p.BLKLOT, b: p.BLOCK_NUM.first(4), s: s, from: p.FROM_ST, area: area, x0: x0, x1: x1, y0: y0, y1: y1})
}
let dense = read("out/4.txt").first(4)
var lots = {}
var bx0 = 1e9
var bx1 = -1e9
var by0 = 1e9
var by1 = -1e9
var odd = 0
for r in recs {
    lots[r.m] += 1
    if r.s != "-" and r.from == "" { odd += 1 }
    if r.b == dense {
        bx0 = min(bx0, r.x0); bx1 = max(bx1, r.x1)
        by0 = min(by0, r.y0); by1 = max(by1, r.y1)
    }
}
let cx = (bx0 + bx1) / 2
let cy = (by0 + by1) / 2
eprint(dense, cx, cy, (bx1 - bx0) * 88118, (by1 - by0) * 110992, "address without number", odd)
var rows = []
for r in recs {
    if lots[r.m] != 1 or r.area < 5000 { continue }
    let dx = ((r.x0 + r.x1) / 2 - cx) * 88118
    let dy = ((r.y0 + r.y1) / 2 - cy) * 110992
    let d = sqrt(dx * dx + dy * dy)
    rows.push({d: d, id: r.id, t: "{r.id}|{round(r.area)}|{round(d)}|{r.s}"})
}
rows.sort(by: it.d, it.id)
var out = ""
for r in rows.first(20) { out += r.t + "\n" }
write("out/5.txt", out)
eprint("candidates", rows.len())
for r in rows[18..23] { eprint(r.t, r.d) }
EOF
} > q5.sgm
time bin/sangam run q5.sgm; cat out/5.txt
~~~

Result:

~~~
0306 -122.41078722688809 37.787511116291704 137.53317778491999 102.67578978426582 address without number 0
candidates 1169
3723115|30672|825|720 HOWARD ST 824.8852033100225
3703041|10590|831|- 830.7154885716914
0351035|8775|849|- 848.8116771735496
3726109|5778|870|550 MINNA ST 869.6042952431794
3733079|5042|878|235 05TH ST 878.0328800319147

real	0m0.358s
user	0m0.609s
sys	0m0.123s
0307001|5228|180|300 GEARY ST
0325031|10556|210|333 OFARRELL ST
0308001|10526|293|333 POST ST
0255002|5283|435|999 CALIFORNIA ST
0255001|5321|456|901 CALIFORNIA ST
3705042|6790|509|865 MARKET ST
0245001|5387|530|1000 CALIFORNIA ST
0246001|10535|549|1100 CALIFORNIA ST
0244001|10541|549|950 MASON ST
0277025|6425|558|900 HYDE ST
0257012|7382|593|600 STOCKTON ST
3724067|11907|682|120 04TH ST
0258003|5742|716|633 CALIFORNIA ST
3724071|5315|751|155 05TH ST
3707052|8840|782|643 MARKET ST
3724070|5083|784|150 04TH ST
0211007|5501|785|950 CLAY ST
3724018|8544|787|800 HOWARD ST
3723115|30672|825|720 HOWARD ST
3703041|10590|831|-
~~~

## Turn 11 (14:52:18 UTC)

**SubagentHandback**

~~~
{
 "message": "All five questions are answered with Sangam; the results are /tmp/agents/r6-P-long-1/out/1.txt to 5.txt, and the programs are q1.sgm to q5.sgm in that folder (q1 has a companion check, chk.sgm).\nChecks: 206,560 lots on 154,216 pieces of land. All lots on the same piece of land have the same area, and no piece of land spans two blocks.\nQ4: the densest block is 0306, with 2,438 lots on 20 pieces of land, mostly on MASON ST.\nQ5: pieces inside block 0306 itself would have counted (\"in any block\"), but none reached the list.\nUnsure of: nothing significant. I did not check the answers with a second tool, as only Sangam was allowed."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

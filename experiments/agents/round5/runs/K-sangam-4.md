# Run K-sangam-4

**Given to the agent**

Work only inside /tmp/agents/r5-K-sangam-4. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

There are five questions about the big files in data/ in questions/1.md to questions/5.md. They come one after another, as from a person who asks the next thing after seeing an answer: open a question only after you have saved the answer to the one before. Answer them by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r5-K-sangam-4/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed with Sangam and saved where the question says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which questions you finished, and anything you're unsure of.

## Turn 1 (14:11:10 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && cat SKILL.md && ls -la . data bin && cat questions/1.md && head -c 1500 data/*
~~~

Result:

~~~
(output truncated: the command printed 29.3KB; only the start was returned, and a saved copy of this result holds only that start. The command's whole output is in the file /root/.claude/projects/-home-user/3ef5818d-7dd0-43a5-a4dd-af6845f04720/tool-results/bx4b6q4sm.txt. If the file is gone, run the command again with head, tail or grep, if that is safe.)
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
// JSON lines: several questions in one pass, which costs one read of the file.
var by = {}                                       // types come from what goes in, records included
var causes = {}
var hours = {}
flow e in json("data/app.jsonl", {ts, level, service, user: {id: int}, ms: float, error = ""}) {
    by[e.service].n += 1                          // a missing key or field starts at zero or empty
    by[e.service].worst max= e.ms
    by[e.service].ms.push(e.ms)
    by[e.service].users.add(e.user.id)            // a set
    hours[e.ts.first(13)] += 1
    if e.level == "error" {
        by[e.service].errors += 1
        causes[e.error] += 1
    }
}
for name, s in by.sorted() {                      // by key
    print("{name}: {s.n} events, {100 * s.errors / s.n:.1}% errors, median {s.ms.sorted()[s.ms.len() / 2]:.1} ms, worst {s.worst:.1}, {s.users.len()} users")
}
for c, n in causes.top(10) { print(n, c) }        // biggest first, ties by key
for h, n in hours.sorted() { print(h, n) }
```

## A JSON document, or keys you can't name

<!-- examples/package_json.sgm -->
```rust
// A whole JSON document: one object or an array, indented or not. `{str: str}` holds keys you can't name.
for p in json("data/package.json", {name, dependencies: {str: str} = {}, devDependencies: {str: str} = {}}) {
    print("{p.name}: {p.dependencies.len()} dependencies and {p.devDependencies.len()} for development")
    for name, v in p.dependencies.sorted() {
        if !v.starts_with("^") and !v.starts_with("~") { print("pinned", name, v) }
    }
}
let r = from_json(r#"{"name": "inline", "tags": ["a", "b"]}"#, {name, tags: [str]})     // from text
print(r.name, r.tags.join(","))
```

## Patterns and times

<!-- examples/log_dates.sgm -->
```rust
// Patterns and times. `r"..."` keeps backslashes, and `r#"..."#` may hold quotes too. `captures` gives [whole, group 1, ...], or [] without a match.
var by = {}
var kinds = {}
flow line in lines("data/access.log") {
    let m = line.captures(r#"^(\S+) .*\[([^\]]+)\] "(\w+) (\S+)"#)
    if m.len() == 0 { continue }
    let t = time(m[2])                            // seconds since 1970; knows ISO, log and mail formats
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
// CSV with a header: fields match columns by name, and columns you don't name are skipped. With `main` a program takes arguments.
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
// Plain text with a fixed shape: `scan` cuts fields out of each line. `{}` skips a piece. Lines that don't match are skipped and counted on standard error.
var status = {}
var bytes = {}
var failed =
[cut]
~~~

## Turn 2 (14:11:15 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && ls -laL data out; wc -l data/*; for f in data/taxi-zone-lookup.csv data/uber-raw-data-apr14.csv data/uber-raw-data-janjune-15.csv; do bin/sangam look $f; done
~~~

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && cat > /tmp/agents/r5-K-sangam-4/q1.sgm <<'EOF'
var raw = {}
flow r in csv("data/uber-raw-data-*14.csv", {Date_Time}) { raw[r.Date_Time.split(" ")[0]] += 1 }
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date}) { raw[r.Pickup_date.first(10)] += 1 }
var days = {}
for k, n in raw {
    var d = k
    if k.contains("/") {
        let p = k.split("/")
        d = "{p[2]}-{("0" + p[0]).last(2)}-{("0" + p[1]).last(2)}"
    }
    days[d] += n
}
var m = {}
for d, n in days.sorted() {
    let k = d.first(7)
    m[k].n += n
    if n > m[k].best { m[k].best = n ; m[k].day = d }
}
var out = ""
for k, v in m.sorted() {
    var t = time(k + "-01")
    var nd = 0
    var we = 0
    var wk = 0
    var wed = 0
    var wkd = 0
    while format_time(t, "%Y-%m") == k {
        let c = days.get(format_time(t, "%Y-%m-%d"), 0)
        let dow = (int(t / 86400) + 4) % 7
        if dow == 0 or dow == 6 { we += c ; wed += 1 } else { wk += c ; wkd += 1 }
        nd += 1
        t += 86400
    }
    let pd = int((v.n * 20 + nd) / (2 * nd))
    let num = we * wkd
    let den = wk * wed
    let f = int((num * 200 + den) / (2 * den))
    out += "{k},{v.n},{int(pd / 10)}.{pd % 10},{v.day},{v.best},{int(f / 100)}.{("0" + str(f % 100)).last(2)}\n"
    eprint(k, nd, wed, wkd, we + wk == v.n)
}
write("out/1.txt", out)
print(out)
print(days.len(), "days")
EOF
bin/sangam run q1.sgm
~~~

Result:

~~~
data:
total 743580
drwxr-xr-x 2 root root      4096 Dec 28 13:28 .
drwxr-xr-x 5 root root      4096 Dec 28 13:28 ..
-r--r--r-- 1 root root      7714 Dec 28 13:11 taxi-zone-lookup.csv
-r--r--r-- 1 root root  26110064 Dec 28 13:11 uber-raw-data-apr14.csv
-r--r--r-- 1 root root  38324585 Dec 28 13:11 uber-raw-data-aug14.csv
-r--r--r-- 1 root root 551672691 Dec 28 13:11 uber-raw-data-janjune-15.csv
-r--r--r-- 1 root root  36870544 Dec 28 13:11 uber-raw-data-jul14.csv
-r--r--r-- 1 root root  30695600 Dec 28 13:11 uber-raw-data-jun14.csv
-r--r--r-- 1 root root  30174084 Dec 28 13:11 uber-raw-data-may14.csv
-r--r--r-- 1 root root  47540750 Dec 28 13:11 uber-raw-data-sep14.csv

out:
total 8
drwxr-xr-x 2 root root 4096 Dec 28 13:44 .
drwxr-xr-x 5 root root 4096 Dec 28 13:44 ..
        0 data/taxi-zone-lookup.csv
   564517 data/uber-raw-data-apr14.csv
   829276 data/uber-raw-data-aug14.csv
 14270480 data/uber-raw-data-janjune-15.csv
   796122 data/uber-raw-data-jul14.csv
   663845 data/uber-raw-data-jun14.csv
   652436 data/uber-raw-data-may14.csv
  1028137 data/uber-raw-data-sep14.csv
 18804813 total
data/taxi-zone-lookup.csv: 0 rows, 533 columns

  LocationID                           empty  
  Borough                              empty  
  Zone1                               empty  
  EWR                                  empty  
  Newark Airport2                     empty  
  Queens                               empty  
  Jamaica Bay3                        empty  
  Bronx                                empty  
  Allerton/Pelham Gardens4            empty  
  Manhattan                            empty  
  Alphabet City5                      empty  
  Staten Island                        empty  
  Arden Heights6                      empty  
  Staten Island                        empty  
  Arrochar/Fort Wadsworth7            empty  
  Queens                               empty  
  Astoria8                            empty  
  Queens                               empty  
  Astoria Park9                       empty  
  Queens                               empty  
  Auburndale10                        empty  
  Queens                               empty  
  Baisley Park11                      empty  
  Brooklyn                             empty  
  Bath Beach12                        empty  
  Manhattan                            empty  
  Battery Park13                      empty  
  Manhattan                            empty  
  Battery Park City14                 empty  
  Brooklyn                             empty  
  Bay Ridge15                         empty  
  Queens                               empty  
  Bay Terrace/Fort Totten16           empty  
  Queens                               empty  
  Bayside17                           empty  
  Brooklyn                             empty  
  Bedford18                           empty  
  Bronx                                empty  
  Bedford Park19                      empty  
  Queens                               empty  
  Bellerose20                         empty  
  Bronx                                empty  
  Belmont21                           empty  
  Brooklyn                             empty  
  Bensonhurst East22                  empty  
  Brooklyn                             empty  
  Bensonhurst West23                  empty  
  Staten Island                        empty  
  Bloomfield/Emerson Hill24           empty  
  Manhattan                            empty  
  Bloomingdale25                      empty  
  Brooklyn                             empty  
  Boerum Hill26                       empty  
  Brooklyn                             empty  
  Borough Park27                      empty  
  Queens                               empty  
  Breezy Point/Fort Tilden/Riis Beach28 empty  
  Queens                               empty  
  Briarwood/Jamaica Hills29           empty  
  Brooklyn                             empty  
  Brighton Beach30                    empty  
  Queens                               empty  
  Broad Channel31                     empty  
  Bronx                                empty  
  Bronx Park32                        empty  
  Bronx                                empty  
  Bronxdale33                         empty  
  Brooklyn                             empty  
  Brooklyn Heights34                  empty  
  Brooklyn                             empty  
  Brooklyn Navy Yard35                empty  
  Brooklyn                             empty  
  Brownsville36                       empty  
  Brooklyn                             empty  
  Bushwick North37                    empty  
  Brooklyn                             empty  
  Bushwick South38                    empty  
  Queens                               empty  
  Cambria Heights39                   empty  
  Brooklyn                             empty  
  Canarsie40                          empty  
  Brooklyn                             empty  
  Carroll Gardens41                   empty  
  Manhattan                            empty  
  Central Harlem42                    empty  
  Manhattan                            empty  
  Central Harlem North43              empty  
  Manhattan                            empty  
  Central Park44                      empty  
  Staten Island                        empty  
  Charleston/Tottenville45            empty  
  Manhattan                            empty  
  Chinatown46                         empty  
  Bronx                                empty  
  City Island47                       empty  
  Bronx                                empty  
  Claremont/Bathgate48                empty  
  Manhattan                            empty  
  Clinton East49                      empty  
  Brooklyn                             empty  
  Clinton Hill50                      empty  
  Manhattan                            empty  
  Clinton West51                      empty  

[cut]
~~~

Result:

~~~
Exit code 101
error[R004]: data/uber-raw-data-apr14.csv:1:1: the CSV header has no column `Date_Time`; its columns are Date/Time, Lat, Lon, Base (at `"Date/Time","Lat","Lon","Base"`)
  --> q1.sgm:2:1
  |
2 | flow r in csv("data/uber-raw-data-*14.csv", {Date_Time}) { raw[r.Date_Time.split(" ")[0]] += 1 }
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
~~~

## Turn 3 (14:11:27 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && sed -i 's|^flow r in csv("data/uber-raw-data-\*14.csv".*|flow l in lines("data/uber-raw-data-*14.csv") { if l.len() > 0 and !l.contains("Date/Time") { raw[l[1..l.find(" ")]] += 1 } }|' q1.sgm && bin/sangam run q1.sgm
~~~

Result:

~~~
2014-04 30 8 22 true
2014-05 31 9 22 true
2014-06 30 9 21 true
2014-07 31 8 23 true
2014-08 31 10 21 true
2014-09 30 8 22 true
2015-01 31 9 22 true
2015-02 28 8 20 true
2015-03 31 9 22 true
2015-04 30 8 22 true
2015-05 31 10 21 true
2015-06 30 8 22 true
2014-04,564516,18817.2,2014-04-30,36251,0.81
2014-05,652435,21046.3,2014-05-16,32493,0.79
2014-06,663844,22128.1,2014-06-13,31207,0.75
2014-07,796121,25681.3,2014-07-23,34073,0.76
2014-08,829275,26750.8,2014-08-07,32759,0.87
2014-09,1028136,34271.2,2014-09-13,43205,1.02
2015-01,1953801,63025.8,2015-01-31,94448,1.16
2015-02,2263620,80843.6,2015-02-20,102762,1.07
2015-03,2259773,72895.9,2015-03-20,95273,1.07
2015-04,2280837,76027.9,2015-04-25,106270,1.08
2015-05,2695553,86953.3,2015-05-16,121557,1.10
2015-06,2816895,93896.5,2015-06-27,136193,1.10

364 days
~~~

## Turn 4 (14:11:30 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && wc out/1.txt && cat questions/2.md
~~~

Result:

~~~
 12  12 551 out/1.txt
The weekend factor moved from about 0.8 to 1.1, so people seem to use the service differently now. Show me at what time of day the growth came.

Compare April to June 2014 with April to June 2015. For each hour of the day (0 to 23, the hour in which the pickup time falls):

`hour,pickups_2014,pickups_2015,share_2014,share_2015,factor`

- share_2014, share_2015: percent of all pickups of the same three months, two decimals
- factor: pickups_2015 divided by pickups_2014, two decimals

Round half up. Hours in ascending order without a leading zero, no header.

Save the output as out/2.txt.
~~~

## Turn 5 (14:11:35 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && cat > q2.sgm <<'EOF'
var a = {}
var b = {}
flow l in lines("data/uber-raw-data-{apr,may,jun}14.csv") {
    if l.len() > 0 and !l.contains("Date/Time") { a[l[l.find(" ") + 1..l.find(":")].int()] += 1 }
}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date}) {
    let m = r.Pickup_date[5..7]
    if m >= "04" and m <= "06" { b[r.Pickup_date[11..13].int()] += 1 }
}
fn two(num: int, den: int) -> str {        // num/den, two decimals, half up
    let f = int((num * 200 + den) / (2 * den))
    return str(int(f / 100)) + "." + ("0" + str(f % 100)).last(2)
}
let ta = a.values().sum()
let tb = b.values().sum()
var out = ""
for h in 0..24 {
    out += "{h},{a[h]},{b[h]},{two(a[h] * 100, ta)},{two(b[h] * 100, tb)},{two(b[h], a[h])}\n"
}
write("out/2.txt", out)
print(out)
print(ta, tb, a.len(), b.len())
EOF
bin/sangam run q2.sgm
~~~

Result:

~~~
0,40299,342051,2.14,4.39,8.49
1,25122,223074,1.34,2.86,8.88
2,16496,146386,0.88,1.88,8.87
3,17923,101143,0.95,1.30,5.64
4,20741,98465,1.10,1.26,4.75
5,32220,110786,1.71,1.42,3.44
6,61543,160457,3.27,2.06,2.61
7,83171,238584,4.42,3.06,2.87
8,78074,315480,4.15,4.05,4.04
9,62744,323261,3.34,4.15,5.15
10,62250,287343,3.31,3.69,4.62
11,64984,286581,3.46,3.68,4.41
12,68253,294881,3.63,3.78,4.32
13,79239,296600,4.21,3.81,3.74
14,95981,322348,5.10,4.14,3.36
15,119997,357449,6.38,4.59,2.98
16,139292,399530,7.41,5.13,2.87
17,147435,459708,7.84,5.90,3.12
18,136981,519912,7.28,6.67,3.80
19,119513,524396,6.35,6.73,4.39
20,117083,498312,6.23,6.39,4.26
21,119972,507935,6.38,6.52,4.23
22,101815,513357,5.41,6.59,5.04
23,69667,465246,3.70,5.97,6.68

1880795 7793285 24 24
~~~

## Turn 6 (14:11:37 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && wc out/2.txt && cat questions/3.md
~~~

Result:

~~~
 24  24 741 out/2.txt
Growth is strongest late at night. And where in the city? Within 2015, which zones grew fastest from January to June?

Take the pickups of January and of June 2015 per zone (`locationID`, with name and borough from `taxi-zone-lookup.csv`). Only zones with at least 1,000 pickups in January count; leave out the zones 264 and 265, whose place is unknown. Some zones share a name, so keep them apart by ID. Because the months differ in length, compare averages per day: January divided by 31, June divided by 30.

Give the 20 zones with the largest growth factor (June's average per day divided by January's):

`id|zone|borough|january_per_day|june_per_day|factor`

- the two averages with one decimal, the factor with two, computed from the unrounded averages; round half up

Largest unrounded factor first; ties by ID, ascending. No header.

Save the output as out/3.txt.
~~~

## Turn 7 (14:11:43 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && cat > q3.sgm <<'EOF'
var zone = {}
var boro = {}
for l in read("data/taxi-zone-lookup.csv").replace("\n", "\r").split("\r") {
    if l.len() == 0 or l.starts_with("LocationID") { continue }
    let p = l.split(",")
    if p.len() != 3 or l.contains("\"") { eprint("odd:", l) }
    zone[p[0].int()] = p[2]
    boro[p[0].int()] = p[1]
}
var jan = {}
var jun = {}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date, locationID: int}) {
    let m = r.Pickup_date[5..7]
    if m == "01" { jan[r.locationID] += 1 }
    if m == "06" { jun[r.locationID] += 1 }
}
fn dec(num: int, den: int, places: int) -> str {      // num/den, half up
    let s = 10 ** places
    let f = int((num * 2 * s + den) / (2 * den))
    return str(int(f / s)) + "." + ("0" + str(f % s)).last(places)
}
var rows = []
for id, n in jan {
    if n < 1000 or id == 264 or id == 265 { continue }
    let k = jun.get(id, 0)
    rows.push({id: id, jan: n, jun: k, f: float(k) / float(n)})
}
rows.sort(by: -it.f, it.id)
var out = ""
for r in rows.first(20) {
    out += "{r.id}|{zone[r.id]}|{boro[r.id]}|{dec(r.jan, 31, 1)}|{dec(r.jun, 30, 1)}|{dec(r.jun * 31, r.jan * 30, 2)}\n"
}
write("out/3.txt", out)
print(out)
print(zone.len(), rows.len(), jan.values().sum(), jun.values().sum())
for r in rows.first(21) { print(r.id, r.jan, r.jun, r.f) }
EOF
bin/sangam run q3.sgm
~~~

Result:

~~~
247|West Concourse|Bronx|33.6|117.9|3.51
216|South Ozone Park|Queens|33.3|87.4|2.63
39|Canarsie|Brooklyn|46.8|122.7|2.62
197|Richmond Hill|Queens|34.1|86.7|2.54
76|East New York|Brooklyn|46.7|113.0|2.42
91|Flatlands|Brooklyn|51.0|118.9|2.33
130|Jamaica|Queens|51.9|120.8|2.33
72|East Flatbush/Remsen Village|Brooklyn|45.0|103.5|2.30
85|Erasmus|Brooklyn|33.9|75.1|2.22
127|Inwood|Manhattan|51.5|113.9|2.21
134|Kew Gardens|Queens|41.0|90.0|2.20
92|Flushing|Queens|64.3|140.8|2.19
26|Borough Park|Brooklyn|56.2|121.8|2.17
177|Ocean Hill|Brooklyn|44.7|96.8|2.16
168|Mott Haven/Port Morris|Bronx|39.8|85.6|2.15
82|Elmhurst|Queens|78.9|168.4|2.13
157|Maspeth|Queens|48.8|103.8|2.13
129|Jackson Heights|Queens|129.2|274.5|2.12
220|Spuyten Duyvil/Kingsbridge|Bronx|53.4|112.6|2.11
243|Washington Heights North|Manhattan|124.1|261.6|2.11

265 132 1953801 2816895
247 1042 3537 3.394433781190019
216 1031 2622 2.5431619786614936
39 1450 3680 2.537931034482759
197 1058 2601 2.458412098298677
76 1449 3391 2.3402346445824707
91 1582 3567 2.254740834386852
130 1609 3624 2.252330640149161
72 1394 3105 2.227403156384505
85 1051 2253 2.1436726926736442
127 1597 3418 2.1402629931120853
134 1270 2700 2.125984251968504
92 1994 4225 2.1188565697091275
26 1743 3653 2.095811818703385
177 1387 2904 2.093727469358327
168 1233 2567 2.0819140308191404
82 2447 5051 2.0641601961585616
157 1513 3113 2.057501652346332
129 4006 8235 2.0556665002496257
220 1655 3379 2.041691842900302
243 3847 7847 2.0397712503249283
146 2395 4862 2.030062630480167
~~~

## Turn 8 (14:11:45 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && wc out/3.txt && cat questions/4.md
~~~

Result:

~~~
 20  37 829 out/3.txt
Before I put these growth numbers into a plan: January may have been an odd month. Which days of the first half of 2015 were out of line, and at what time of the day did it go wrong?

Use `uber-raw-data-janjune-15.csv`, the 181 days from 2015-01-01 to 2015-06-30. What is normal for a day is the median of the daily pickups over all days of the half-year with the same weekday (that day included). What is normal for an hour is the median of the pickups in that hour of the day over all days with the same weekday. An hour without any pickups counts as 0. With an even number of values the median is the mean of the two middle ones.

A day's deviation is its pickups minus the normal value, in percent of the normal value. Give first the 10 days with the lowest deviation, lowest first, then the 10 days with the highest deviation, highest first; ties by date, earlier first:

`date,weekday,pickups,deviation,hour,hour_pickups,hour_normal`

- weekday: `Mon`, `Tue`, `Wed`, `Thu`, `Fri`, `Sat` or `Sun`
- deviation: one decimal, minus sign when negative, no plus sign, no percent sign
- hour: the hour of that day (0 to 23) whose pickups were furthest from the normal value of the hour, above or below, in number of pickups (the earlier hour if two are equal)
- hour_pickups, hour_normal: the pickups in that hour and its normal value, the latter with one decimal

Round half up. 20 lines, no header.

Save the output as out/4.txt.
~~~

## Turn 9 (14:11:56 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && cat > q4.sgm <<'EOF'
var hc = {}                                 // "2015-01-01 00" -> pickups
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date}) { hc[r.Pickup_date.first(13)] += 1 }

fn med2(xs: [int]) -> int {                 // twice the median
    let s = xs.sorted()
    let n = s.len()
    if n % 2 == 1 { return 2 * s[n // 2] }
    return s[n // 2 - 1] + s[n // 2]
}
let names = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
var dayv = {}                               // weekday -> daily totals
var hourv = {}                              // weekday*24+hour -> counts
var days = []
let t0 = time("2015-01-01")
for i in 0..181 {
    let t = t0 + i * 86400
    let d = format_time(t, "%Y-%m-%d")
    let w = (int(t / 86400) + 4) % 7
    var tot = 0
    var hs = []
    for h in 0..24 {
        let c = hc.get(d + " " + ("0" + str(h)).last(2), 0)
        hs.push(c)
        hourv[w * 24 + h].push(c)
        tot += c
    }
    dayv[w].push(tot)
    days.push({d: d, w: w, n: tot, hs: hs})
}
var dm = {}
var hm = {}
for w, xs in dayv { dm[w] = med2(xs) }
for k, xs in hourv { hm[k] = med2(xs) }

var rows = []
for x in days {
    let m = dm[x.w]
    var bh = 0
    var bd = -1
    for h in 0..24 {
        let e = abs(2 * x.hs[h] - hm[x.w * 24 + h])
        if e > bd { bd = e ; bh = h }
    }
    let diff = 2 * x.n - m
    rows.push({d: x.d, w: x.w, n: x.n, diff: diff, m: m, dev: float(diff) / float(m), h: bh, hn: x.hs[bh], hm: hm[x.w * 24 + bh]})
}
let low = rows.sorted(by: it.dev, it.d).first(10)
let high = rows.sorted(by: -it.dev, it.d).first(10)
var out = ""
var ties = 0
for part in [low, high] {
    for r in part {
        let a = abs(r.diff) * 1000
        if (2 * a) % (2 * r.m) == r.m { ties += 1 }
        let q = int((2 * a + r.m) / (2 * r.m))
        let sign = if r.diff < 0 and q > 0 { "-" } else { "" }
        let half = if r.hm % 2 == 1 { "5" } else { "0" }
        out += "{r.d},{names[r.w]},{r.n},{sign}{int(q / 10)}.{q % 10},{r.h},{r.hn},{int((r.hm - r.hm % 2) / 2)}.{half}\n"
    }
}
write("out/4.txt", out)
print(out)
print("rounding ties", ties, "hours seen", hc.len(), "of", 181 * 24, "total", [r.n for r in rows].sum())
for w, xs in dayv.sorted() { print(names[w], xs.len(), dm[w] / 2) }
EOF
bin/sangam run q4.sgm
~~~

Result:

~~~
2015-01-27,Tue,25954,-64.2,8,159,3926.5
2015-01-02,Fri,40287,-54.7,23,2701,6476.0
2015-01-04,Sun,41943,-44.1,1,2276,4827.5
2015-01-03,Sat,59844,-35.9,0,2294,5685.5
2015-01-05,Mon,43678,-31.8,9,2178,3659.0
2015-01-26,Mon,44310,-30.8,22,491,3517.5
2015-01-01,Thu,58045,-30.3,2,7171,708.5
2015-01-19,Mon,47025,-26.6,8,1709,3961.5
2015-01-06,Tue,53539,-26.2,22,2816,4481.5
2015-04-04,Sat,69189,-25.9,23,5034,6904.0
2015-06-01,Mon,93499,46.0,11,5055,2464.0
2015-06-27,Sat,136193,45.9,21,10575,5931.0
2015-06-02,Tue,97592,34.6,19,7556,5390.0
2015-06-15,Mon,85857,34.1,16,5123,3325.0
2015-05-16,Sat,121557,30.2,22,10191,6420.5
2015-05-31,Sun,96947,29.1,18,7189,4383.0
2015-06-23,Tue,93172,28.5,19,8394,5390.0
2015-06-17,Wed,93706,27.1,0,3767,1980.0
2015-05-17,Sun,94322,25.6,0,8501,6016.0
2015-06-28,Sun,93108,24.0,0,8980,6016.0

rounding ties 0 hours seen 4334 of 4344 total 14270479
Sun 26 75085.5
Mon 26 64044.5
Tue 26 72502.5
Wed 25 73742.0
Thu 26 83333.0
Fri 26 88892.5
Sat 26 93361.5
~~~

## Turn 10 (14:11:58 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && wc out/4.txt && cat questions/5.md
~~~

Result:

~~~
 20  20 822 out/4.txt
Storms and holidays explain the outliers; the growth itself is real. Now a concrete decision: we may rent waiting areas for drivers at the two airports in Queens. How did airport pickups develop from 2014 to 2015, and at what time of day do they matter?

Compare April to June 2014 with April to June 2015.

- In 2015 an airport is its taxi zone: `JFK Airport` and `LaGuardia Airport` in `taxi-zone-lookup.csv`.
- In 2014 there are only coordinates. A pickup belongs to an airport if it lies in this box, edges included:
  - JFK: latitude 40.62 to 40.665, longitude -73.825 to -73.745
  - LGA: latitude 40.765 to 40.785, longitude -73.89 to -73.855

Split the day into `night` (hours 0 to 5), `morning` (6 to 11), `afternoon` (12 to 17) and `evening` (18 to 23). For each airport and part of the day:

`airport,part,pickups_2014,pickups_2015,factor,share_2014,share_2015`

- airport: `JFK` or `LGA`
- factor: pickups_2015 divided by pickups_2014, two decimals
- share_2014, share_2015: the airport's pickups in percent of all pickups of the city in the same part of the day in the same three months, two decimals

Round half up. JFK first, then LGA, each in the order night, morning, afternoon, evening. 8 lines, no header.

Save the output as out/5.txt.
~~~

## Turn 11 (14:12:08 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-4 && cat > q5.sgm <<'EOF'
var air = {}                                  // zone id -> airport
for l in read("data/taxi-zone-lookup.csv").replace("\n", "\r").split("\r") {
    let p = l.split(",")
    if p.len() == 3 and p[2] == "JFK Airport" { air[p[0].int()] = "JFK" }
    if p.len() == 3 and p[2] == "LaGuardia Airport" { air[p[0].int()] = "LGA" }
}
for id, a in air { print("zone", id, a) }
var c14 = {}                                  // "JFK 0" / "all 0" -> pickups
var alt = {}
flow l in lines("data/uber-raw-data-{apr,may,jun}14.csv") {
    if l.len() == 0 or l.contains("Date/Time") { continue }
    let p = l.split(",")
    let part = str(int(l[l.find(" ") + 1..l.find(":")].int() / 6))
    c14["all " + part] += 1
    let y = p[1].float()
    let x = p[2].float()
    if y >= 40.62 and y <= 40.665 and x >= -73.825 and x <= -73.745 { c14["JFK " + part] += 1 }
    if y >= 40.765 and y <= 40.785 and x >= -73.89 and x <= -73.855 { c14["LGA " + part] += 1 }
    let yi = int(round(y * 10000))            // the same in whole ten-thousandths, as a check of the edges
    let xi = int(round(x * 10000))
    if yi >= 406200 and yi <= 406650 and xi >= -738250 and xi <= -737450 { alt["JFK"] += 1 }
    if yi >= 407650 and yi <= 407850 and xi >= -738900 and xi <= -738550 { alt["LGA"] += 1 }
}
var z15 = {}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date, locationID: int}) {
    let m = r.Pickup_date[5..7]
    if m >= "04" and m <= "06" { z15[r.locationID][int(r.Pickup_date[11..13].int() / 6)] += 1 }
}
var c15 = {}
for id, ps in z15 { for q, n in ps {
    c15["all {q}"] += n
    if id in air { c15["{air[id]} {q}"] += n }
} }
fn two(num: int, den: int) -> str {           // num/den, two decimals, half up
    let f = int((num * 200 + den) / (2 * den))
    return str(int(f / 100)) + "." + ("0" + str(f % 100)).last(2)
}
let parts = ["night", "morning", "afternoon", "evening"]
var out = ""
for a in ["JFK", "LGA"] {
    for q in 0..4 {
        let m = c14["{a} {q}"]
        let n = c15["{a} {q}"]
        out += "{a},{parts[q]},{m},{n},{two(n, m)},{two(m * 100, c14["all {q}"])},{two(n * 100, c15["all {q}"])}\n"
    }
}
write("out/5.txt", out)
print(out)
for k, n in c14.sorted() { print(k, n, c15[k]) }
for k, n in alt { print("check", k, n) }
EOF
bin/sangam run q5.sgm; wc out/5.txt
~~~

Result:

~~~
zone 132 JFK
zone 138 LGA
JFK,night,3887,23071,5.94,2.54,2.26
JFK,morning,5564,27337,4.91,1.35,1.70
JFK,afternoon,14951,46046,3.08,2.30,2.16
JFK,evening,17648,63022,3.57,2.65,2.08
LGA,night,446,7499,16.81,0.29,0.73
LGA,morning,10136,29887,2.95,2.46,1.85
LGA,afternoon,13857,50783,3.66,2.13,2.38
LGA,evening,15551,70228,4.52,2.34,2.32

JFK 0 3887 23071
JFK 1 5564 27337
JFK 2 14951 46046
JFK 3 17648 63022
LGA 0 446 7499
LGA 1 10136 29887
LGA 2 13857 50783
LGA 3 15551 70228
all 0 152801 1021905
all 1 412766 1611706
all 2 650197 2130516
all 3 665031 3029158
check JFK 42050
check LGA 39990
  8   8 308 out/5.txt
~~~

## Turn 12 (14:12:12 UTC)

**SubagentHandback**

~~~
{
 "message": "Finished all five questions. Answers are in /tmp/agents/r5-K-sangam-4/out/1.txt to 5.txt, all computed with Sangam only (programs q1.sgm to q5.sgm in the same folder).\nChecks: monthly totals match the files' row counts, Q4 had no rounding ties, and Q5's airport box edges gave the same counts in whole numbers. I'm not unsure of any answer.\nSangam problem 1: the `Date/Time` column can't be read with `csv`. `Date_Time` gives \"no column\", and `sangam look` calls the column empty, although SKILL.md says signs become `_`. I read the 2014 files with `lines` instead.\nSangam problem 2: `taxi-zone-lookup.csv` ends its lines with a bare carriage return, so `sangam look` sees 0 rows and 533 columns. I split it by hand with `read` and `split(\"\\r\")`."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

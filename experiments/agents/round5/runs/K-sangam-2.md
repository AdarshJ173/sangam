# Run K-sangam-2

**Given to the agent**

Work only inside /tmp/agents/r5-K-sangam-2. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

There are five questions about the big files in data/ in questions/1.md to questions/5.md. They come one after another, as from a person who asks the next thing after seeing an answer: open a question only after you have saved the answer to the one before. Answer them by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r5-K-sangam-2/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed with Sangam and saved where the question says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which questions you finished, and anything you're unsure of.

## Turn 1 (13:52:41 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; ls -laR . | head -50; cat SKILL.md; cat questions/1.md
~~~

Result:

~~~
.:
total 36
drwxr-xr-x   5 root root  4096 Dec 28 13:44 .
drwxr-xr-x 110 root root  4096 Dec 28 13:44 ..
-rw-r--r--   1 root root 15817 Dec 28 13:44 SKILL.md
drwxr-xr-x   2 root root  4096 Dec 28 13:44 bin
lrwxrwxrwx   1 root root     9 Dec 28 13:44 data -> /tmp/r5/K
drwxr-xr-x   2 root root  4096 Dec 28 13:44 out
drwxr-xr-x   2 root root  4096 Dec 28 13:44 questions

./bin:
total 16
drwxr-xr-x 2 root root 4096 Dec 28 13:44 .
drwxr-xr-x 5 root root 4096 Dec 28 13:44 ..
-rw-r--r-- 1 root root  127 Dec 28 13:44 env
-rwxr-xr-x 1 root root 1005 Dec 28 13:44 logged
lrwxrwxrwx 1 root root    6 Dec 28 13:44 sangam -> logged

./out:
total 8
drwxr-xr-x 2 root root 4096 Dec 28 13:44 .
drwxr-xr-x 5 root root 4096 Dec 28 13:44 ..

./questions:
total 28
drwxr-xr-x 2 root root 4096 Dec 28 13:44 .
drwxr-xr-x 5 root root 4096 Dec 28 13:44 ..
-rw-r--r-- 1 root root 1206 Dec 28 13:44 1.md
-rw-r--r-- 1 root root  594 Dec 28 13:44 2.md
-rw-r--r-- 1 root root  872 Dec 28 13:44 3.md
-rw-r--r-- 1 root root 1431 Dec 28 13:44 4.md
-rw-r--r-- 1 root root 1255 Dec 28 13:44 5.md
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
fn main(path: str, top: int =
[cut]
~~~

## Turn 2 (13:52:44 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; ls -laL data/; for f in data/uber-raw-data-apr14.csv data/uber-raw-data-ja* data/taxi*; do head -3 "$f"; done; for f in data/uber-raw-data-*; do echo "== $f"; head -1 "$f"; done; bin/sangam look data/uber-raw-data-janjune-15.csv; bin/sangam look data/uber-raw-data-may14.csv; wc -l data/*.csv
~~~

Result:

~~~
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
"Date/Time","Lat","Lon","Base"
"4/1/2014 0:11:00",40.769,-73.9549,"B02512"
"4/1/2014 0:17:00",40.7267,-74.0345,"B02512"
Dispatching_base_num,Pickup_date,Affiliated_base_num,locationID
B02617,2015-05-17 09:47:00,B02617,141
B02617,2015-05-17 09:47:00,B02617,65
LocationID,Borough,Zone1,EWR,Newark Airport2,Queens,Jamaica Bay3,Bronx,Allerton/Pelham Gardens4,Manhattan,Alphabet City5,Staten Island,Arden Heights6,Staten Island,Arrochar/Fort Wadsworth7,Queens,Astoria8,Queens,Astoria Park9,Queens,Auburndale10,Queens,Baisley Park11,Brooklyn,Bath Beach12,Manhattan,Battery Park13,Manhattan,Battery Park City14,Brooklyn,Bay Ridge15,Queens,Bay Terrace/Fort Totten16,Queens,Bayside17,Brooklyn,Bedford18,Bronx,Bedford Park19,Queens,Bellerose20,Bronx,Belmont21,Brooklyn,Bensonhurst East22,Brooklyn,Bensonhurst West23,Staten Island,Bloomfield/Emerson Hill24,Manhattan,Bloomingdale25,Brooklyn,Boerum Hill26,Brooklyn,Borough Park27,Queens,Breezy Point/Fort Tilden/Riis Beach28,Queens,Briarwood/Jamaica Hills29,Brooklyn,Brighton Beach30,Queens,Broad Channel31,Bronx,Bronx Park32,Bronx,Bronxdale33,Brooklyn,Brooklyn Heights34,Brooklyn,Brooklyn Navy Yard35,Brooklyn,Brownsville36,Brooklyn,Bushwick North37,Brooklyn,Bushwick South38,Queens,Cambria Heights39,Brooklyn,Canarsie40,Brooklyn,Carroll Gardens41,Manhattan,Central Harlem42,Manhattan,Central Harlem North43,Manhattan,Central Park44,Staten Island,Charleston/Tottenville45,Manhattan,Chinatown46,Bronx,City Island47,Bronx,Claremont/Bathgate48,Manhattan,Clinton East49,Brooklyn,Clinton Hill50,Manhattan,Clinton West51,Bronx,Co-Op City52,Brooklyn,Cobble Hill53,Queens,College Point54,Brooklyn,Columbia Street55,Brooklyn,Coney Island56,Queens,Corona57,Queens,Corona58,Bronx,Country Club59,Bronx,Crotona Park60,Bronx,Crotona Park East61,Brooklyn,Crown Heights North62,Brooklyn,Crown Heights South63,Brooklyn,Cypress Hills64,Queens,Douglaston65,Brooklyn,Downtown Brooklyn/MetroTech66,Brooklyn,DUMBO/Vinegar Hill67,Brooklyn,Dyker Heights68,Manhattan,East Chelsea69,Bronx,East Concourse/Concourse Village70,Queens,East Elmhurst71,Brooklyn,East Flatbush/Farragut72,Brooklyn,East Flatbush/Remsen Village73,Queens,East Flushing74,Manhattan,East Harlem North75,Manhattan,East Harlem South76,Brooklyn,East New York77,Brooklyn,East New York/Pennsylvania Avenue78,Bronx,East Tremont79,Manhattan,East Village80,Brooklyn,East Williamsburg81,Bronx,Eastchester82,Queens,Elmhurst83,Queens,Elmhurst/Maspeth84,Staten Island,Eltingville/Annadale/Prince's Bay85,Brooklyn,Erasmus86,Queens,Far Rockaway87,Manhattan,Financial District North88,Manhattan,Financial District South89,Brooklyn,Flatbush/Ditmas Park90,Manhattan,Flatiron91,Brooklyn,Flatlands92,Queens,Flushing93,Queens,Flushing Meadows-Corona Park94,Bronx,Fordham South95,Queens,Forest Hills96,Queens,Forest Park/Highland Park97,Brooklyn,Fort Greene98,Queens,Fresh Meadows99,Staten Island,Freshkills Park100,Manhattan,Garment District101,Queens,Glen Oaks102,Queens,Glendale103,Manhattan,Governor's Island/Ellis Island/Liberty Island104,Manhattan,Governor's Island/Ellis Island/Liberty Island105,Manhattan,Governor's Island/Ellis Island/Liberty Island106,Brooklyn,Gowanus107,Manhattan,Gramercy108,Brooklyn,Gravesend109,Staten Island,Great Kills110,Staten Island,Great Kills Park111,Brooklyn,Green-Wood Cemetery112,Brooklyn,Greenpoint113,Manhattan,Greenwich Village North114,Manhattan,Greenwich Village South115,Staten Island,Grymes Hill/Clifton116,Manhattan,Hamilton Heights117,Queens,Hammels/Arverne118,Staten Island,Heartland Village/Todt Hill119,Bronx,Highbridge120,Manhattan,Highbridge Park121,Queens,Hillcrest/Pomonok122,Queens,Hollis123,Brooklyn,Homecrest124,Queens,Howard Beach125,Manhattan,Hudson Sq126,Bronx,Hunts Point127,Manhattan,Inwood128,Manhattan,Inwood Hill Park129,Queens,Jackson Heights130,Queens,Jamaica131,Queens,Jamaica Estates132,Queens,JFK Airport133,Brooklyn,Kensington134,Queens,Kew Gardens135,Queens,Kew Gardens Hills136,Bronx,Kingsbridge Heights137,Manhattan,Kips Bay138,Queens,LaGuardia Airport139,Queens,Laurelton140,Manhattan,Lenox Hill East141,Manhattan,Lenox Hill West142,Manhattan,Lincoln Square East143,Manhattan,Lincoln Square West144,Manhattan,Little Italy/NoLiTa145,Queens,Long Island City/Hunters Point146,Queens,Long Island City/Queens Plaza147,Bronx,Longwood148,Manhattan,Lower East Side149,Brooklyn,Madison150,Brooklyn,Manhattan Beach151,Manhattan,Manhattan Valley152,Manhattan,Manhattanville153,Manhattan,Marble Hill154,Brooklyn,Marine Park/Floyd Bennett Field155,Brooklyn,Marine Park/Mill Basin156,Staten Island,Mariners Harbor157,Queens,Maspeth158,Manhattan,Meatpacking/West Village West159,Bronx,Melrose South160,Queens,Middle Village161,Manhattan,Midtown Center162,Manhattan,Midtown East163,Manhattan,Midtown North164,Manhattan,Midtown South165,Brooklyn,Midwood166,Manhattan,Morningside Heights167,Bronx,Morrisania/Melrose168,Bronx,Mott Haven/Port Morris169,Bronx,Mount Hope170,Manhattan,Murray Hill171,Queens,Murray Hill-Queens172,Staten Island,New Dorp/Midland Beach173,Queens,North Corona174,Bronx,Norwood175,Queens,Oakland Gardens176,Staten Island,Oakwood177,Brooklyn,Ocean Hill178,Brooklyn,Ocean Parkway South179,Queens,Old A
[cut]
~~~

## Turn 3 (13:52:55 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; cat > out/1.sgm <<'EOF'
fn dec(num: int, den: int, places: int) -> str {      // num/den rounded half up
    let p = if places == 1 { 10 } else { 100 }
    let v = (2 * p * num + den) // (2 * den)
    if places == 1 { return "{v // 10}.{v % 10}" }
    let r = v % 100
    return if r < 10 { "{v // 100}.0{r}" } else { "{v // 100}.{r}" }
}
var days = {}
flow r in csv("data/uber-raw-data-*14.csv", {Date_Time}) {
    days[format_time(time(r.Date_Time, "%m/%d/%Y %H:%M:%S"), "%Y-%m-%d")] += 1
}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date}) { days[r.Pickup_date.first(10)] += 1 }
var ms = {}
for d, n in days.sorted() {
    let m = d.first(7)
    let dow = (time(d) // 86400 + 4) % 7       // 0 Sunday
    ms[m].n += n
    ms[m].seen += 1
    if n > ms[m].bn { ms[m].bn = n; ms[m].bd = d }
    if dow == 0 or dow == 6 { ms[m].we += n } else { ms[m].wd += n }
}
var out = []
for m, s in ms.sorted() {
    let y = m.first(4).int()
    let mo = m.last(2).int()
    let a = time("{m}-01") // 86400
    let next = if mo == 9 { "{y}-10-01" } else { "{y}-0{mo + 1}-01" }
    let nd = time(next) // 86400 - a
    var nwe = 0
    for i in 0..nd { let w = (a + i + 4) % 7; if w == 0 or w == 6 { nwe += 1 } }
    eprint(m, s.seen, nd, nwe)
    out.push("{m},{s.n},{dec(s.n, nd, 1)},{s.bd},{s.bn},{dec(s.we * (nd - nwe), nwe * s.wd, 2)}")
}
write("out/1.txt", out.join("\n") + "\n")
eprint(days.sorted().len(), days.values().sum())
EOF
bin/sangam run out/1.sgm; cat out/1.txt
~~~

Result:

~~~
Exit code 1
error[R004]: data/uber-raw-data-apr14.csv:1:1: the CSV header has no column `Date_Time`; its columns are Date/Time, Lat, Lon, Base (at `"Date/Time","Lat","Lon","Base"`)
  --> out/1.sgm:9:1
  |
9 | flow r in csv("data/uber-raw-data-*14.csv", {Date_Time}) {
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cat: out/1.txt: No such file or directory
~~~

## Turn 4 (13:52:58 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; sed -i 's|^flow r in csv("data/uber-raw-data-\*14.csv", {Date_Time})|flow r in scan("data/uber-raw-data-*14.csv", "\\"{Date_Time}\\",{lat:float},{lon:float},\\"{base}\\"")|' out/1.sgm; bin/sangam run out/1.sgm; cat out/1.txt
~~~

Result:

~~~
note: skipped 6 lines that didn't fit; the first: data/uber-raw-data-apr14.csv:1:1: this one doesn't fit (at `"Date/Time","Lat","Lon","Base"`)
2014-04 30 30 8
2014-05 31 31 9
2014-06 30 30 9
2014-07 31 31 8
2014-08 31 31 10
2014-09 30 30 8
2015-01 31 31 9
2015-02 28 28 8
2015-03 31 31 9
2015-04 30 30 8
2015-05 31 31 10
2015-06 30 30 8
364 18804806
2014-04,564516,1129035.0,2014-04-30,36251,5687519.76
2014-05,652435,1304873.1,2014-05-16,32493,7047346.93
2014-06,663844,1327691.0,2014-06-13,31207,6808094.16
2014-07,796121,1592245.1,2014-07-23,34073,7713364.72
2014-08,829275,1658553.1,2014-08-07,32759,10242462.40
2014-09,1028136,2056275.0,2014-09-13,43205,12317879.76
2015-01,1953801,3907605.1,2015-01-31,94448,27729323.18
2015-02,2263620,4527242.8,2015-02-20,102762,27222059.28
2015-03,2259773,4519549.1,2015-03-20,95273,30359230.72
2015-04,2280837,4561677.0,2015-04-25,106270,28513721.76
2015-05,2695553,5391109.1,2015-05-16,121557,39140562.40
2015-06,2816895,5633793.0,2015-06-27,136193,35489949.36
~~~

## Turn 5 (13:53:02 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; sed -i 's|^    let v = .*|    let v = int((2 * p * num + den) / (2 * den))|' out/1.sgm; bin/sangam run out/1.sgm 2>/dev/null; cat out/1.txt; cat questions/2.md
~~~

Result:

~~~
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
The weekend factor moved from about 0.8 to 1.1, so people seem to use the service differently now. Show me at what time of day the growth came.

Compare April to June 2014 with April to June 2015. For each hour of the day (0 to 23, the hour in which the pickup time falls):

`hour,pickups_2014,pickups_2015,share_2014,share_2015,factor`

- share_2014, share_2015: percent of all pickups of the same three months, two decimals
- factor: pickups_2015 divided by pickups_2014, two decimals

Round half up. Hours in ascending order without a leading zero, no header.

Save the output as out/2.txt.
~~~

## Turn 6 (13:53:08 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; cat > out/2.sgm <<'EOF'
fn dec2(num: int, den: int) -> str {
    let v = int((200 * num + den) / (2 * den))
    let r = v % 100
    return if r < 10 { "{v // 100}.0{r}" } else { "{v // 100}.{r}" }
}
var a = {}
var b = {}
flow r in scan("data/uber-raw-data-{apr,may,jun}14.csv", "\"{dt}\",{lat:float},{lon:float},\"{base}\"") {
    let t = format_time(time(r.dt, "%m/%d/%Y %H:%M:%S"), "%Y-%m %H")
    if t >= "2014-04" and t < "2014-07" { a[t.last(2).int()] += 1 }
}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date}) {
    let d = r.Pickup_date
    if d >= "2015-04" and d < "2015-07" { b[d[11..13].int()] += 1 }
}
let ta = a.values().sum()
let tb = b.values().sum()
eprint(ta, tb)
var out = []
for h in 0..24 {
    let x = a.get(h, 0)
    let y = b.get(h, 0)
    out.push("{h},{x},{y},{dec2(100 * x, ta)},{dec2(100 * y, tb)},{dec2(y, x)}")
}
write("out/2.txt", out.join("\n") + "\n")
EOF
bin/sangam run out/2.sgm; cat out/2.txt; cat questions/3.md
~~~

Result:

~~~
note: skipped 3 lines that didn't fit; the first: data/uber-raw-data-apr14.csv:1:1: this one doesn't fit (at `"Date/Time","Lat","Lon","Base"`)
1880795 7793285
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
Growth is strongest late at night. And where in the city? Within 2015, which zones grew fastest from January to June?

Take the pickups of January and of June 2015 per zone (`locationID`, with name and borough from `taxi-zone-lookup.csv`). Only zones with at least 1,000 pickups in January count; leave out the zones 264 and 265, whose place is unknown. Some zones share a name, so keep them apart by ID. Because the months differ in length, compare averages per day: January divided by 31, June divided by 30.

Give the 20 zones with the largest growth factor (June's average per day divided by January's):

`id|zone|borough|january_per_day|june_per_day|factor`

- the two averages with one decimal, the factor with two, computed from the unrounded averages; round half up

Largest unrounded factor first; ties by ID, ascending. No header.

Save the output as out/3.txt.
~~~

## Turn 7 (13:53:15 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; cat > out/3.sgm <<'EOF'
fn dec(num: int, den: int, p: int) -> str {      // half up, p is 10 or 100
    let v = int((2 * p * num + den) / (2 * den))
    let r = v % p
    return if p == 100 and r < 10 { "{int(v / p)}.0{r}" } else { "{int(v / p)}.{r}" }
}
var zone = {}
for l in read("data/taxi-zone-lookup.csv").replace("\r", "\n").split("\n") {
    let f = l.split(",")
    if f.len() == 3 and f[0].isdigit() { zone[f[0].int()] = {b: f[1].trim(), z: f[2].trim()} } else { eprint("skip", l) }
}
eprint(zone.len())
var jan = {}
var jun = {}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date, locationID: int}) {
    let m = r.Pickup_date.first(7)
    if m == "2015-01" { jan[r.locationID] += 1 }
    if m == "2015-06" { jun[r.locationID] += 1 }
}
var f = {}
for id, n in jan { if n >= 1000 and id < 264 { f[id] = jun.get(id, 0) * 31 / (n * 30) } }
eprint(f.len(), "zones", jan.values().sum(), jun.values().sum())
var out = []
for id, x in f.top(20) {
    let a = jan[id]
    let b = jun.get(id, 0)
    out.push("{id}|{zone[id].z}|{zone[id].b}|{dec(a, 31, 10)}|{dec(b, 30, 10)}|{dec(b * 31, a * 30, 100)}")
}
write("out/3.txt", out.join("\n") + "\n")
EOF
bin/sangam run out/3.sgm; cat out/3.txt; cat questions/4.md
~~~

Result:

~~~
skip LocationID,Borough,Zone
265
132 zones 1953801 2816895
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

## Turn 8 (13:53:25 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; cat > out/4.sgm <<'EOF'
fn med2(vals: [int]) -> int {       // twice the median
    let s = sorted(vals)
    let n = s.len()
    return s[int((n - 1) / 2)] + s[int(n / 2)]
}
var c = {}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date}) { c[r.Pickup_date.first(13)] += 1 }
let names = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
let a = int(time("2015-01-01") / 86400)
var dayv = {}
var hourv = {}
var tot = {}
for i in 0..181 {
    let d = format_time((a + i) * 86400, "%Y-%m-%d")
    let w = (a + i + 4) % 7
    var n = 0
    for h in 0..24 {
        let x = c.get(if h < 10 { "{d} 0{h}" } else { "{d} {h}" }, 0)
        if x == 0 { eprint("zero hour", d, h) }
        n += x
        hourv[w * 24 + h].push(x)
    }
    tot[i] = n
    dayv[w].push(n)
}
eprint(tot.values().sum())
var res = []
for i in 0..181 {
    let d = format_time((a + i) * 86400, "%Y-%m-%d")
    let w = (a + i + 4) % 7
    let m = med2(dayv[w])
    let num = 100 * (2 * tot[i] - m)
    var best = -1
    var bh = 0
    var bx = 0
    var bm = 0
    for h in 0..24 {
        let x = c.get(if h < 10 { "{d} 0{h}" } else { "{d} {h}" }, 0)
        let hm = med2(hourv[w * 24 + h])
        let diff = abs(2 * x - hm)
        if diff > best { best = diff; bh = h; bx = x; bm = hm }
    }
    let neg = num < 0
    let k = 20 * abs(num) + m
    if k % (2 * m) == 0 { eprint("exact tie in rounding", d) }
    let v = int(k / (2 * m))
    let sign = if neg and v > 0 { "-" } else { "" }
    let hn = if bm % 2 == 1 { "5" } else { "0" }
    res.push({dev: num / m, d: d, line: "{d},{names[w]},{tot[i]},{sign}{int(v / 10)}.{v % 10},{bh},{bx},{int(bm / 2)}.{hn}"})
}
var out = []
for r in res.sorted(by: it.dev, it.d).first(10) { out.push(r.line) }
for r in res.sorted(by: -it.dev, it.d).first(10) { out.push(r.line) }
write("out/4.txt", out.join("\n") + "\n")
EOF
bin/sangam run out/4.sgm; cat out/4.txt; cat questions/5.md
~~~

Result:

~~~
zero hour 2015-01-26 23
zero hour 2015-01-27 0
zero hour 2015-01-27 1
zero hour 2015-01-27 2
zero hour 2015-01-27 3
zero hour 2015-01-27 4
zero hour 2015-01-27 5
zero hour 2015-01-27 6
zero hour 2015-01-27 7
zero hour 2015-03-08 2
14270479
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

## Turn 9 (13:53:33 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-sangam-2; cat > out/5.sgm <<'EOF'
fn dec2(num: int, den: int) -> str {
    let v = int((200 * num + den) / (2 * den))
    let r = v % 100
    return if r < 10 { "{int(v / 100)}.0{r}" } else { "{int(v / 100)}.{r}" }
}
var jfk = -1
var lga = -1
for l in read("data/taxi-zone-lookup.csv").replace("\r", "\n").split("\n") {
    let f = l.split(",")
    if f.len() == 3 and f[2].trim() == "JFK Airport" { jfk = f[0].int() }
    if f.len() == 3 and f[2].trim() == "LaGuardia Airport" { lga = f[0].int() }
}
eprint(jfk, lga)
var a = {}
var b = {}
flow r in scan("data/uber-raw-data-{apr,may,jun}14.csv", "\"{dt}\",{lat:float},{lon:float},\"{base}\"") {
    let t = format_time(time(r.dt, "%m/%d/%Y %H:%M:%S"), "%Y-%m %H")
    if t >= "2014-04" and t < "2014-07" {
        let p = int(t.last(2).int() / 6)
        a["all{p}"] += 1
        if r.lat >= 40.62 and r.lat <= 40.665 and r.lon >= -73.825 and r.lon <= -73.745 { a["JFK{p}"] += 1 }
        if r.lat >= 40.765 and r.lat <= 40.785 and r.lon >= -73.89 and r.lon <= -73.855 { a["LGA{p}"] += 1 }
    }
}
flow r in csv("data/uber-raw-data-janjune-15.csv", {Pickup_date, locationID: int}) {
    let d = r.Pickup_date
    if d >= "2015-04" and d < "2015-07" {
        let p = int(d[11..13].int() / 6)
        b["all{p}"] += 1
        if r.locationID == jfk { b["JFK{p}"] += 1 }
        if r.locationID == lga { b["LGA{p}"] += 1 }
    }
}
for k, v in a.sorted() { eprint(k, v, b.get(k, 0)) }
let parts = ["night", "morning", "afternoon", "evening"]
var out = []
for ap in ["JFK", "LGA"] {
    for p in 0..4 {
        let x = a["{ap}{p}"]
        let y = b["{ap}{p}"]
        out.push("{ap},{parts[p]},{x},{y},{dec2(y, x)},{dec2(100 * x, a["all{p}"])},{dec2(100 * y, b["all{p}"])}")
    }
}
write("out/5.txt", out.join("\n") + "\n")
EOF
bin/sangam run out/5.sgm; cat out/5.txt; wc -l out/*.txt
~~~

Result:

~~~
132 138
note: skipped 3 lines that didn't fit; the first: data/uber-raw-data-apr14.csv:1:1: this one doesn't fit (at `"Date/Time","Lat","Lon","Base"`)
JFK0 3887 23071
JFK1 5564 27337
JFK2 14951 46046
JFK3 17648 63022
LGA0 446 7499
LGA1 10136 29887
LGA2 13857 50783
LGA3 15551 70228
all0 152801 1021905
all1 412766 1611706
all2 650197 2130516
all3 665031 3029158
JFK,night,3887,23071,5.94,2.54,2.26
JFK,morning,5564,27337,4.91,1.35,1.70
JFK,afternoon,14951,46046,3.08,2.30,2.16
JFK,evening,17648,63022,3.57,2.65,2.08
LGA,night,446,7499,16.81,0.29,0.73
LGA,morning,10136,29887,2.95,2.46,1.85
LGA,afternoon,13857,50783,3.66,2.13,2.38
LGA,evening,15551,70228,4.52,2.34,2.32
  12 out/1.txt
  24 out/2.txt
  20 out/3.txt
  20 out/4.txt
   8 out/5.txt
  84 total
~~~

## Turn 10 (13:53:37 UTC)

**SubagentHandback**

~~~
{
 "message": "All five questions are finished and saved as out/1.txt to out/5.txt in /tmp/agents/r5-K-sangam-2, with the programs beside them as .sgm files. Everything was computed with Sangam, and only the header lines were skipped (row totals match the line counts).\nUnsure of: nothing in the numbers, but I had no independent tool to cross-check them. In question 4, nine hours have zero pickups (26-27 January from 23:00 to 07:59, and 02:00 on 8 March); they count as 0, as asked.\nSangam problem 1: `csv` could not match the quoted column `Date/Time` as `Date_Time`, although SKILL.md says signs become `_`. `look` also showed that column as empty. I used `scan` instead.\nSangam problem 2: `x // (expr)` is silently read as a comment, so my first run of question 1 gave wrong numbers without any error. SKILL.md does warn about this; I fixed it with `int(a / b)`."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

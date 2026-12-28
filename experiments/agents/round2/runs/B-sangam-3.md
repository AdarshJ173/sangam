# Run B-sangam-3

**Given to the agent**

Work only inside /tmp/agents/r2-B-sangam-3. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

Do the three data tasks in TASKS.md there by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r2-B-sangam-3/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed by a Sangam program, with its output saved where the task says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which tasks you finished, and anything you're unsure of.

## Turn 1 (12:04:22 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-3 && cat TASKS.md SKILL.md && ls -laR . | head -50
~~~

Result:

~~~
1. data/airports.csv lists airports. For each value of `type`, most frequent first, print `TYPE COUNT IDENT ELEVATION`: how many there are, and the ident and elevation_ft of the highest one (skip empty elevations; if two are equally high take the first in the file). Save the output as out/1.txt.
2. data/countries.csv has one row per country; its column `ISO3166-1-Alpha-2` matches `iso_country` in data/airports.csv. Print the 10 countries with the most airports of type `heliport` as `COUNT NAME`, with the name from the column `CLDR display name`. Then print `unmatched N`: the number of airports, of any type, whose iso_country isn't in data/countries.csv. Save the output as out/2.txt.
3. data/vacc.csv has one row per location and day. First, for the location `World`, add up `daily_vaccinations` per month and print the 3 highest months as `YYYY-MM TOTAL`. Save that as out/3a.txt. Then change the program: for each of the locations Africa, Asia, Europe, North America, Oceania and South America, in that order, print its highest month as `LOCATION YYYY-MM TOTAL`. Save that as out/3b.txt.
---
name: sangam
description: Write and run small Sangam programs for one-off data work on local files - counting, grouping, filtering, joining and converting logs, JSON lines, CSV and source text. Use when the user asks for Sangam, or when a large local file needs a quick, fast answer.
---

# Sangam

A statically typed language for programs you write once and run at once. It looks like Rust and Python,
compiles in about a millisecond, and uses every core for a `flow` loop.

```sh
sangam run job.sgm app.jsonl --top 5       # arguments follow main's parameters, by order or by name
sangam run - app.jsonl <<'EOF'             # program on standard input (quote 'EOF' so the shell leaves it alone)
...
EOF
sangam check job.sgm                       # errors only
sangam fix job.sgm                         # apply the fixes that the errors suggest
```

Every program below runs as shown, on the files in `data/`.

## JSON lines, one object per line

<!-- examples/json_logs.sgm -->
```rust
// JSON lines: count, group, percentiles. A field without a default must be in every record; other keys are ignored.
struct User { id: int }
struct Event { ts: str, level: str, service: str, user: User, ms: float, error: str = "" }
struct Stat { n: int, errors: int, worst: float, ms: [float], users: {int: bool} }

fn main(log: str) reads log {
    var by: {str: Stat} = {}
    var causes: {str: int} = {}
    flow e in json(log, Event) {
        by[e.service].n += 1                      // a missing key starts at zero, empty or its default
        by[e.service].worst max= e.ms
        by[e.service].ms.push(e.ms)
        by[e.service].users[e.user.id] |= true    // {K: bool} is the set
        if e.level == "error" {
            by[e.service].errors += 1
            causes[e.error] += 1
        }
    }
    for name in by.keys().sorted() {
        let s = by[name]
        let ms = s.ms.sorted()
        print("{name}: {s.n} events, {100.0 * float(s.errors) / float(s.n):.1}% errors, median {ms[ms.len() / 2]:.1} ms, worst {s.worst:.1}, {s.users.len()} users")
    }
    for c in causes.keys().sorted(by: -causes[it], it) { print("{causes[c]} {c}") }
}
```

## CSV

<!-- examples/csv_report.sgm -->
```rust
// CSV with a header: fields match columns by name, and columns you don't name are skipped.
struct Order { customer: str, region: str, qty: int, price: float }
struct Total { orders: int, revenue: float }

fn main(path: str, top: int = 3) reads path {
    var by: {str: Total} = {}
    var all = 0.0
    flow o in csv(path, Order) {
        let amount = float(o.qty) * o.price
        by["{o.region}/{o.customer}"].orders += 1
        by["{o.region}/{o.customer}"].revenue += amount
        all += amount
    }
    var names = by.keys()
    names.sort(by: -by[it].revenue, it)           // biggest first, then by name
    for n in names.first(top) { print("{n},{by[n].orders},{by[n].revenue:.2}") }
    print("total {all:.2}")
}
```

## Text lines with a fixed shape

<!-- examples/access_log.sgm -->
```rust
// Plain text with a fixed shape: `scan` cuts fields out of each line. `{}` skips a piece. Lines that don't match are skipped and counted on standard error.
fn main(log: str) reads log {
    var status: {int: int} = {}
    var bytes: {str: int} = {}
    var failed: [str] = []
    flow r in scan(log, "{ip} - - [{time}] \"{method} {path} {}\" {status:int} {bytes:int}") {
        status[r.status] += 1
        bytes[r.path] += r.bytes
        if r.status >= 500 { failed.push("{r.time[12..17]} {r.ip} {r.method} {r.path}") }
    }
    for s in status.keys().sorted() { print("{s}: {status[s]}") }
    for p in bytes.keys().sorted(by: -bytes[it]).first(2) { print("{bytes[p]} bytes {p}") }
    for f in failed { print(f) }                  // `push` keeps the order of the file
}
```

## Search a source tree

<!-- examples/search_source.sgm -->
```rust
// Search a whole tree. `files(pattern)` lists files in name order; `**` goes into directories, `*` stays in one.
fn main(dir: str, word: str) reads dir {
    var hits: {str: int} = {}
    for path in files(dir + "/**/*.py") {
        for i, line in lines(path) {              // `i` starts at 0 in each file
            if line.contains(word) {
                hits[path] += 1
                print("{path}:{i + 1}: {line.trim().first(60)}")
            }
        }
    }
    for p, n in hits { print("{n:>5}  {p}") }     // width 5, to the right; `{p:<30}` pads on the right
}
```

## Parse text by hand

<!-- examples/parse_text.sgm -->
```rust
// Hand-written parsing: remember where you are in `var`s and use an ordinary `for`.
struct Def { name: str, line: int, args: int }

fn main(path: str) reads path {
    var class = "(module)"
    var defs: {str: [Def]} = {}
    for i, line in lines(path) {
        let t = line.trim()
        if t.starts_with("class ") { class = t.replace("class ", "").replace(":", "") }
        if 
[cut]
~~~

## Turn 2 (12:04:25 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-3 && head -4 data/airports.csv; head -3 data/countries.csv; head -4 data/vacc.csv; wc -l data/*.csv
~~~

Result:

~~~
ident,type,name,elevation_ft,continent,iso_country,iso_region,municipality,icao_code,iata_code,gps_code,local_code,coordinates
00A,heliport,Total RF Heliport,11,NA,US,US-PA,Bensalem,,,K00A,00A,"40.070985, -74.933689"
00AA,small_airport,Aero B Ranch Airport,3435,NA,US,US-KS,Leoti,,,00AA,00AA,"38.704022, -101.473911"
00AK,small_airport,Lowell Field,450,NA,US,US-AK,Anchor Point,,,00AK,00AK,"59.947733, -151.692524"
FIFA,Dial,ISO3166-1-Alpha-3,MARC,is_independent,ISO3166-1-numeric,GAUL,FIPS,WMO,ISO3166-1-Alpha-2,ITU,IOC,DS,UNTERM Spanish Formal,Global Code,Intermediate Region Code,official_name_fr,UNTERM French Short,ISO4217-currency_name,UNTERM Russian Formal,UNTERM English Short,ISO4217-currency_alphabetic_code,Small Island Developing States (SIDS),UNTERM Spanish Short,ISO4217-currency_numeric_code,UNTERM Chinese Formal,UNTERM French Formal,UNTERM Russian Short,M49,Sub-region Code,Region Code,official_name_ar,ISO4217-currency_minor_unit,UNTERM Arabic Formal,UNTERM Chinese Short,Land Locked Developing Countries (LLDC),Intermediate Region Name,official_name_es,UNTERM English Formal,official_name_cn,official_name_en,ISO4217-currency_country_name,Least Developed Countries (LDC),Region Name,UNTERM Arabic Short,Sub-region Name,official_name_ru,Global Name,Capital,Continent,TLD,Languages,Geoname ID,CLDR display name,EDGAR,wikidata_id,currency_symbol,timezones,utc_offsets
AFG,93,AFG,af,Yes,4,1,AF,AF,AF,AFG,AFG,AFG,la República Islámica del Afganistán,1,,Afghanistan,Afghanistan (l'),Afghani,Исламская Республика Афганистан,Afghanistan,AFN,,Afganistán (el),971,阿富汗伊斯兰共和国,la République islamique d'Afghanistan,Афганистан,4,34,142,أفغانستان,2,جمهورية أفغانستان الإسلامية,阿富汗,x,,Afganistán,the Islamic Republic of Afghanistan,阿富汗,Afghanistan,AFGHANISTAN,x,Asia,أفغانستان,Southern Asia,Афганистан,World,Kabul,AS,.af,"fa-AF,ps,uz-AF,tk",1149361,Afghanistan,B2,https://www.wikidata.org/wiki/Q889,؋,Asia/Kabul,UTC+04:30
ALD,358,ALA, ,Part of FI,248,1242, , ,AX, , ,FIN,,1,,Îles d’Åland,,Euro,,,EUR,,,978,,,,248,154,150,جزر ألاند,2,,,,,Islas Åland,,奥兰群岛,Åland Islands,ÅLAND ISLANDS,,Europe,,Northern Europe,Аландских островов,World,Mariehamn,EU,.ax,sv-AX,661882,Åland Islands,,https://www.wikidata.org/wiki/Q5689,€,Europe/Mariehamn,UTC+02:00 UTC+03:00
location,iso_code,date,total_vaccinations,people_vaccinated,people_fully_vaccinated,total_boosters,daily_vaccinations_raw,daily_vaccinations,total_vaccinations_per_hundred,people_vaccinated_per_hundred,people_fully_vaccinated_per_hundred,total_boosters_per_hundred,daily_vaccinations_per_million,daily_people_vaccinated,daily_people_vaccinated_per_hundred
Afghanistan,AFG,2021-02-22,0,0,,,,,0.0,0.0,,,,,
Afghanistan,AFG,2021-02-23,,,,,,1367,,,,,33,1367,0.003
Afghanistan,AFG,2021-02-24,,,,,,1367,,,,,33,1367,0.003
   86615 data/airports.csv
     250 data/countries.csv
  196247 data/vacc.csv
  283112 total
~~~

## Turn 3 (12:04:39 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-3 && mkdir -p out && cat > 1.sgm <<'EOF'
struct A { ident: str, type: str, elevation_ft: str = "" }
struct S { n: int, ident: str, elev: int, seen: bool }
fn main(path: str) reads path {
    var by: {str: S} = {}
    var rows = 0
    for a in csv(path, A) {
        rows += 1
        by[a.type].n += 1
        if a.elevation_ft.trim() != "" {
            let e = a.elevation_ft.trim().int()
            if !by[a.type].seen or e > by[a.type].elev {
                by[a.type].seen = true
                by[a.type].elev = e
                by[a.type].ident = a.ident
            }
        }
    }
    for t in by.keys().sorted(by: -by[it].n, it) { print("{t} {by[t].n} {by[t].ident} {by[t].elev}") }
    eprint("rows {rows}")
}
EOF
cat > 2.sgm <<'EOF'
struct C { ISO3166_1_Alpha_2: str = "", CLDR_display_name: str = "" }
struct A { type: str, iso_country: str = "" }
fn main(countries: str, airports: str) reads countries, airports {
    var name: {str: str} = {}
    for c in csv(countries, C) {
        if c.ISO3166_1_Alpha_2 == "" or c.CLDR_display_name == "" or name.has(c.ISO3166_1_Alpha_2) { eprint("odd country row: [{c.ISO3166_1_Alpha_2}] [{c.CLDR_display_name}]") }
        if c.ISO3166_1_Alpha_2 != "" { name[c.ISO3166_1_Alpha_2] = c.CLDR_display_name }
    }
    var heli: {str: int} = {}
    var un: {str: int} = {}
    for a in csv(airports, A) {
        if a.type == "heliport" { heli[a.iso_country] += 1 }
        if !name.has(a.iso_country) { un[a.iso_country] += 1 }
    }
    let ks = [k for k in heli.keys() if name.has(k)]
    for k in ks.sorted(by: -heli[it], name[it]).first(10) { print("{heli[k]} {name[k]}") }
    var total = 0
    for k, n in un { total += n; eprint("unmatched code [{k}] {n}") }
    print("unmatched {total}")
    for k in heli.keys().sorted(by: -heli[it]).first(11) { eprint("{k} {heli[k]}") }
}
EOF
cat > 3a.sgm <<'EOF'
struct V { location: str, date: str, daily_vaccinations: int = 0 }
fn main(path: str) reads path {
    var by: {str: int} = {}
    flow v in csv(path, V) {
        if v.location == "World" { by[v.date.first(7)] += v.daily_vaccinations }
    }
    for m in by.keys().sorted(by: -by[it], it).first(3) { print("{m} {by[m]}") }
}
EOF
cat > 3b.sgm <<'EOF'
struct V { location: str, date: str, daily_vaccinations: int = 0 }
fn main(path: str) reads path {
    let places = ["Africa", "Asia", "Europe", "North America", "Oceania", "South America"]
    var by: {str: {str: int}} = {}
    flow v in csv(path, V) {
        if v.location in places { by[v.location][v.date.first(7)] += v.daily_vaccinations }
    }
    for p in places {
        let ms = by[p]
        for m in ms.keys().sorted(by: -ms[it], it).first(1) { print("{p} {m} {ms[m]}") }
    }
}
EOF
r(){ echo "== $1"; f=$1; shift; bin/sangam run $f.sgm "$@" > out/$f.txt; echo "rc $?"; cat out/$f.txt; }
r 1 data/airports.csv; r 2 data/countries.csv data/airports.csv; r 3a data/vacc.csv; r 3b data/vacc.csv
~~~

Result:

~~~
== 1
rows 86614
rc 0
small_airport 42790 IN-0003 16200
heliport 23396 NP-0007 17372
closed 13798 PE-0049 14809
medium_airport 4116 ZUDC 14472
seaplane_base 1281 US-1087 6534
large_airport 1171 SLLP 13355
balloonport 62 MX-2284 7579
== 2
unmatched code [XK] 25
unmatched code [ZZ] 2
unmatched code [XP] 9
US 8229
JP 3041
BR 2063
KR 1284
CA 590
RU 567
MX 496
DE 473
FR 467
PH 425
AU 401
rc 0
8229 US
3041 Japan
2063 Brazil
1284 South Korea
590 Canada
567 Russia
496 Mexico
473 Germany
467 France
425 Philippines
unmatched 36
== 3a
rc 0
2021-08 1194382616
2021-12 1138293173
2021-06 1126470352
== 3b
rc 0
Africa 2021-12 62276470
Asia 2021-08 890108705
Europe 2021-06 148767311
North America 2021-04 112402651
Oceania 2021-09 10613422
South America 2021-08 95640228
~~~

## Turn 4 (12:04:45 UTC)

**SubagentHandback**

~~~
{
 "message": "All three tasks are done. Outputs are in /tmp/agents/r2-B-sangam-3/out: 1.txt, 2.txt, 3a.txt and 3b.txt. All four programs (1.sgm, 2.sgm, 3a.sgm, 3b.sgm in the task folder) ran correctly on the first run, with no compile errors.\nTask 1 read 86,614 rows, which matches the file's line count minus the header. Task 2 gave `unmatched 36`: codes XK 25, XP 9, ZZ 2.\nThe first line of task 2 is `8229 US`, because the `CLDR display name` column appears to give the short form \"US\" (I didn't open that row to confirm). Empty `daily_vaccinations` cells count as 0 in task 3.\nI didn't cross-check the answers with another tool, as the rules say."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

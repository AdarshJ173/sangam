# Run B-sangam-1

**Given to the agent**

Work only inside /tmp/agents/r2-B-sangam-1. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

Do the three data tasks in TASKS.md there by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r2-B-sangam-1/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed by a Sangam program, with its output saved where the task says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which tasks you finished, and anything you're unsure of.

## Turn 1 (12:02:25 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-1 && ls -laR . | head -50; cat TASKS.md SKILL.md
~~~

Result:

~~~
.:
total 36
drwxr-xr-x  5 root root  4096 Dec 28 12:01 .
drwxr-xr-x 29 root root  4096 Dec 28 12:01 ..
-rw-r--r--  1 root root 10512 Dec 28 12:01 SKILL.md
-rw-r--r--  1 root root  1098 Dec 28 12:01 TASKS.md
drwxr-xr-x  2 root root  4096 Dec 28 12:01 bin
drwxr-xr-x  5 root root  4096 Dec 28 12:01 data
drwxr-xr-x  2 root root  4096 Dec 28 12:01 out

./bin:
total 16
drwxr-xr-x 2 root root 4096 Dec 28 12:01 .
drwxr-xr-x 5 root root 4096 Dec 28 12:01 ..
-rw-r--r-- 1 root root   74 Dec 28 12:01 env
-rwxr-xr-x 1 root root  852 Dec 28 12:01 logged
lrwxrwxrwx 1 root root    6 Dec 28 12:01 sangam -> logged

./data:
total 42764
drwxr-xr-x  5 root root     4096 Dec 28 12:01 .
drwxr-xr-x  5 root root     4096 Dec 28 12:01 ..
-rw-r--r--  1 root root  8851423 Dec 28 12:01 airports.csv
-rw-r--r--  1 root root   145443 Dec 28 12:01 countries.csv
drwxr-xr-x 17 root root     4096 Dec 28 12:01 django
drwxr-xr-x  3 root root     4096 Dec 28 12:01 express
drwxr-xr-x  7 root root     4096 Dec 28 12:01 flask
-rw-r--r--  1 root root 12137777 Dec 28 12:01 nginx.jsonl
-rw-r--r--  1 root root  6991577 Dec 28 12:01 nginx.log
-rw-r--r--  1 root root   428621 Dec 28 12:01 npm-lock.json
-rw-r--r--  1 root root   595119 Dec 28 12:01 openstack.log
-rw-r--r--  1 root root   225216 Dec 28 12:01 ssh2k.log
-rw-r--r--  1 root root 14383688 Dec 28 12:01 vacc.csv

./data/django:
total 84
drwxr-xr-x 17 root root 4096 Dec 28 12:01 .
drwxr-xr-x  5 root root 4096 Dec 28 12:01 ..
-rw-r--r--  1 root root  799 Dec 28 12:01 __init__.py
-rw-r--r--  1 root root  212 Dec 28 12:01 __main__.py
drwxr-xr-x  2 root root 4096 Dec 28 12:01 apps
drwxr-xr-x  6 root root 4096 Dec 28 12:01 conf
drwxr-xr-x 17 root root 4096 Dec 28 12:01 contrib
drwxr-xr-x 10 root root 4096 Dec 28 12:01 core
drwxr-xr-x  5 root root 4096 Dec 28 12:01 db
drwxr-xr-x  2 root root 4096 Dec 28 12:01 dispatch
drwxr-xr-x  4 root root 4096 Dec 28 12:01 forms
drwxr-xr-x  2 root root 4096 Dec 28 12:01 http
drwxr-xr-x  2 root root 4096 Dec 28 12:01 middleware
-rw-r--r--  1 root root 6293 Dec 28 12:01 shortcuts.py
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
    for n in names.
[cut]
~~~

## Turn 2 (12:02:31 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-1 && head -n 3 data/airports.csv; head -n 3 data/countries.csv; head -n 3 data/vacc.csv; wc -l data/*.csv
cat > out/1.sgm <<'EOF'
struct A { ident: str, type: str, elevation_ft: str = "" }
struct T { n: int, ident: str, elev: int, has: bool }
fn main(path: str) reads path {
    var by: {str: T} = {}
    for a in csv(path, A) {
        var t = by.get(a.type, T { n: 0, ident: "-", elev: 0, has: false })
        t.n += 1
        if a.elevation_ft.trim().len() > 0 {
            let e = a.elevation_ft.trim().int()
            if !t.has || e > t.elev {
                t.has = true
                t.elev = e
                t.ident = a.ident
            }
        }
        by[a.type] = t
    }
    for k in by.keys().sorted(by: -by[it].n, it) { print("{k} {by[k].n} {by[k].ident} {by[k].elev}") }
}
EOF
bin/sangam run out/1.sgm data/airports.csv > out/1.txt; cat out/1.txt
~~~

Result:

~~~
ident,type,name,elevation_ft,continent,iso_country,iso_region,municipality,icao_code,iata_code,gps_code,local_code,coordinates
00A,heliport,Total RF Heliport,11,NA,US,US-PA,Bensalem,,,K00A,00A,"40.070985, -74.933689"
00AA,small_airport,Aero B Ranch Airport,3435,NA,US,US-KS,Leoti,,,00AA,00AA,"38.704022, -101.473911"
FIFA,Dial,ISO3166-1-Alpha-3,MARC,is_independent,ISO3166-1-numeric,GAUL,FIPS,WMO,ISO3166-1-Alpha-2,ITU,IOC,DS,UNTERM Spanish Formal,Global Code,Intermediate Region Code,official_name_fr,UNTERM French Short,ISO4217-currency_name,UNTERM Russian Formal,UNTERM English Short,ISO4217-currency_alphabetic_code,Small Island Developing States (SIDS),UNTERM Spanish Short,ISO4217-currency_numeric_code,UNTERM Chinese Formal,UNTERM French Formal,UNTERM Russian Short,M49,Sub-region Code,Region Code,official_name_ar,ISO4217-currency_minor_unit,UNTERM Arabic Formal,UNTERM Chinese Short,Land Locked Developing Countries (LLDC),Intermediate Region Name,official_name_es,UNTERM English Formal,official_name_cn,official_name_en,ISO4217-currency_country_name,Least Developed Countries (LDC),Region Name,UNTERM Arabic Short,Sub-region Name,official_name_ru,Global Name,Capital,Continent,TLD,Languages,Geoname ID,CLDR display name,EDGAR,wikidata_id,currency_symbol,timezones,utc_offsets
AFG,93,AFG,af,Yes,4,1,AF,AF,AF,AFG,AFG,AFG,la República Islámica del Afganistán,1,,Afghanistan,Afghanistan (l'),Afghani,Исламская Республика Афганистан,Afghanistan,AFN,,Afganistán (el),971,阿富汗伊斯兰共和国,la République islamique d'Afghanistan,Афганистан,4,34,142,أفغانستان,2,جمهورية أفغانستان الإسلامية,阿富汗,x,,Afganistán,the Islamic Republic of Afghanistan,阿富汗,Afghanistan,AFGHANISTAN,x,Asia,أفغانستان,Southern Asia,Афганистан,World,Kabul,AS,.af,"fa-AF,ps,uz-AF,tk",1149361,Afghanistan,B2,https://www.wikidata.org/wiki/Q889,؋,Asia/Kabul,UTC+04:30
ALD,358,ALA, ,Part of FI,248,1242, , ,AX, , ,FIN,,1,,Îles d’Åland,,Euro,,,EUR,,,978,,,,248,154,150,جزر ألاند,2,,,,,Islas Åland,,奥兰群岛,Åland Islands,ÅLAND ISLANDS,,Europe,,Northern Europe,Аландских островов,World,Mariehamn,EU,.ax,sv-AX,661882,Åland Islands,,https://www.wikidata.org/wiki/Q5689,€,Europe/Mariehamn,UTC+02:00 UTC+03:00
location,iso_code,date,total_vaccinations,people_vaccinated,people_fully_vaccinated,total_boosters,daily_vaccinations_raw,daily_vaccinations,total_vaccinations_per_hundred,people_vaccinated_per_hundred,people_fully_vaccinated_per_hundred,total_boosters_per_hundred,daily_vaccinations_per_million,daily_people_vaccinated,daily_people_vaccinated_per_hundred
Afghanistan,AFG,2021-02-22,0,0,,,,,0.0,0.0,,,,,
Afghanistan,AFG,2021-02-23,,,,,,1367,,,,,33,1367,0.003
   86615 data/airports.csv
     250 data/countries.csv
  196247 data/vacc.csv
  283112 total
small_airport 42790 IN-0003 16200
heliport 23396 NP-0007 17372
closed 13798 PE-0049 14809
medium_airport 4116 ZUDC 14472
seaplane_base 1281 US-1087 6534
large_airport 1171 SLLP 13355
balloonport 62 MX-2284 7579
~~~

## Turn 3 (12:02:44 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-1
cat > out/2.sgm <<'EOF'
struct C { ISO3166_1_Alpha_2: str = "", CLDR_display_name: str = "" }
struct A { type: str, iso_country: str = "" }
fn main(countries: str, airports: str) reads countries, airports {
    var name: {str: str} = {}
    for c in csv(countries, C) {
        let k = c.ISO3166_1_Alpha_2.trim()
        if k.len() > 0 { name[k] = c.CLDR_display_name }
        if k.len() != 2 || c.CLDR_display_name.trim().len() == 0 { eprint("odd country row: [{k}] [{c.CLDR_display_name}]") }
    }
    eprint("{name.len()} countries")
    var heli: {str: int} = {}
    var missing: {str: int} = {}
    var unmatched = 0
    for a in csv(airports, A) {
        if a.type == "heliport" { heli[a.iso_country] += 1 }
        if !name.has(a.iso_country) {
            unmatched += 1
            missing[a.iso_country] += 1
        }
    }
    for k in heli.keys().sorted(by: -heli[it], it).first(10) { print("{heli[k]} {name.get(k, k)}") }
    print("unmatched {unmatched}")
    for k, n in missing { eprint("missing [{k}] {n}") }
}
EOF
bin/sangam run out/2.sgm data/countries.csv data/airports.csv > out/2.txt; cat out/2.txt
cat > out/3a.sgm <<'EOF'
struct V { location: str, date: str, daily_vaccinations: int = 0 }
fn main(path: str) reads path {
    var by: {str: int} = {}
    flow v in csv(path, V) {
        if v.location == "World" { by[v.date.first(7)] += v.daily_vaccinations }
    }
    for m in by.keys().sorted(by: -by[it], it).first(3) { print("{m} {by[m]}") }
}
EOF
bin/sangam run out/3a.sgm data/vacc.csv > out/3a.txt; cat out/3a.txt
cat > out/3b.sgm <<'EOF'
struct V { location: str, date: str, daily_vaccinations: int = 0 }
fn main(path: str) reads path {
    let places = ["Africa", "Asia", "Europe", "North America", "Oceania", "South America"]
    var by: {str: {str: int}} = {}
    flow v in csv(path, V) {
        if v.location in places { by[v.location][v.date.first(7)] += v.daily_vaccinations }
    }
    for p in places {
        let months = by[p]
        for m in months.keys().sorted(by: -months[it], it).first(1) { print("{p} {m} {months[m]}") }
    }
}
EOF
bin/sangam run out/3b.sgm data/vacc.csv > out/3b.txt; cat out/3b.txt
~~~

Result:

~~~
249 countries
missing [XK] 25
missing [ZZ] 2
missing [XP] 9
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
2021-08 1194382616
2021-12 1138293173
2021-06 1126470352
Africa 2021-12 62276470
Asia 2021-08 890108705
Europe 2021-06 148767311
North America 2021-04 112402651
Oceania 2021-09 10613422
South America 2021-08 95640228
~~~

## Turn 4 (12:02:47 UTC)

**SubagentHandback**

~~~
{
 "message": "All three tasks are finished, computed only with Sangam: out/1.txt, out/2.txt, out/3a.txt and out/3b.txt in /tmp/agents/r2-B-sangam-1 (programs saved beside them as 1.sgm, 2.sgm, 3a.sgm, 3b.sgm).\nEvery program compiled and ran first time. Task 1's counts add up to all 86,614 airport rows, and all 249 countries loaded; I didn't check the results with a second tool.\nTask 2: the 36 unmatched airports have the codes XK (25), XP (9) and ZZ (2). The top country prints as \"US\" because that is its CLDR display name.\nTask 3: empty daily_vaccinations cells count as 0.\nNothing I'm unsure of."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

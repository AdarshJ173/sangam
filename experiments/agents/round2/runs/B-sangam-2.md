# Run B-sangam-2

**Given to the agent**

Work only inside /tmp/agents/r2-B-sangam-2. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

Do the three data tasks in TASKS.md there by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r2-B-sangam-2/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed by a Sangam program, with its output saved where the task says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which tasks you finished, and anything you're unsure of.

## Turn 1 (12:04:22 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-2 && cat TASKS.md SKILL.md && ls -laR . | head -50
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

## Turn 2 (12:04:24 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-2 && head -3 data/airports.csv; head -c 1800 data/countries.csv; echo; head -4 data/vacc.csv; wc -l data/*.csv
~~~

Result:

~~~
ident,type,name,elevation_ft,continent,iso_country,iso_region,municipality,icao_code,iata_code,gps_code,local_code,coordinates
00A,heliport,Total RF Heliport,11,NA,US,US-PA,Bensalem,,,K00A,00A,"40.070985, -74.933689"
00AA,small_airport,Aero B Ranch Airport,3435,NA,US,US-KS,Leoti,,,00AA,00AA,"38.704022, -101.473911"
FIFA,Dial,ISO3166-1-Alpha-3,MARC,is_independent,ISO3166-1-numeric,GAUL,FIPS,WMO,ISO3166-1-Alpha-2,ITU,IOC,DS,UNTERM Spanish Formal,Global Code,Intermediate Region Code,official_name_fr,UNTERM French Short,ISO4217-currency_name,UNTERM Russian Formal,UNTERM English Short,ISO4217-currency_alphabetic_code,Small Island Developing States (SIDS),UNTERM Spanish Short,ISO4217-currency_numeric_code,UNTERM Chinese Formal,UNTERM French Formal,UNTERM Russian Short,M49,Sub-region Code,Region Code,official_name_ar,ISO4217-currency_minor_unit,UNTERM Arabic Formal,UNTERM Chinese Short,Land Locked Developing Countries (LLDC),Intermediate Region Name,official_name_es,UNTERM English Formal,official_name_cn,official_name_en,ISO4217-currency_country_name,Least Developed Countries (LDC),Region Name,UNTERM Arabic Short,Sub-region Name,official_name_ru,Global Name,Capital,Continent,TLD,Languages,Geoname ID,CLDR display name,EDGAR,wikidata_id,currency_symbol,timezones,utc_offsets
AFG,93,AFG,af,Yes,4,1,AF,AF,AF,AFG,AFG,AFG,la República Islámica del Afganistán,1,,Afghanistan,Afghanistan (l'),Afghani,Исламская Республика Афганистан,Afghanistan,AFN,,Afganistán (el),971,阿富汗伊斯兰共和国,la République islamique d'Afghanistan,Афганистан,4,34,142,أفغانستان,2,جمهورية أفغانستان الإسلامية,阿富汗,x,,Afganistán,the Islamic Republic of Afghanistan,阿富汗,Afghanistan,AFGHANISTAN,x,Asia,أفغانستان,Southern Asia,Афганистан,World,Kabul,AS,.af,"fa-AF,ps,uz-AF,tk",1149361,Afghanistan,B2,https://www.wikidata.org/wiki/Q889,؋,Asia/Kabul,UTC+04:30
ALD,358,ALA, ,Part of FI,248,1242, , ,AX, , ,FIN,,1,,Îles d’Åland,,Euro,,,EUR,,,978,,,,248,154,150,جزر ألاند,2,,,,,Islas Åland,,奥兰群岛,Å
location,iso_code,date,total_vaccinations,people_vaccinated,people_fully_vaccinated,total_boosters,daily_vaccinations_raw,daily_vaccinations,total_vaccinations_per_hundred,people_vaccinated_per_hundred,people_fully_vaccinated_per_hundred,total_boosters_per_hundred,daily_vaccinations_per_million,daily_people_vaccinated,daily_people_vaccinated_per_hundred
Afghanistan,AFG,2021-02-22,0,0,,,,,0.0,0.0,,,,,
Afghanistan,AFG,2021-02-23,,,,,,1367,,,,,33,1367,0.003
Afghanistan,AFG,2021-02-24,,,,,,1367,,,,,33,1367,0.003
   86615 data/airports.csv
     250 data/countries.csv
  196247 data/vacc.csv
  283112 total
~~~

## Turn 3 (12:04:36 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-2 && cat > 1.sgm <<'EOF'
struct A { ident: str, type: str, elevation_ft: int = -999999 }
struct S { n: int, ident: str, elev: int = -999999 }
fn main(path: str) reads path {
    var by: {str: S} = {}
    for a in csv(path, A) {
        by[a.type].n += 1
        if a.elevation_ft > by[a.type].elev {
            by[a.type].elev = a.elevation_ft
            by[a.type].ident = a.ident
        }
    }
    for t in by.keys().sorted(by: -by[it].n) { print("{t} {by[t].n} {by[t].ident} {by[t].elev}") }
}
EOF
cat > 2.sgm <<'EOF'
struct C { ISO3166_1_Alpha_2: str = "", CLDR_display_name: str = "" }
struct A { type: str, iso_country: str = "" }
fn main(countries: str, airports: str) reads countries, airports {
    var name: {str: str} = {}
    for c in csv(countries, C) { name[c.ISO3166_1_Alpha_2] = c.CLDR_display_name }
    var heli: {str: int} = {}
    var all: {str: int} = {}
    flow a in csv(airports, A) {
        all[a.iso_country] += 1
        if a.type == "heliport" { heli[a.iso_country] += 1 }
    }
    let top = [c for c in heli.keys().sorted(by: -heli[it], it) if name.has(c)]
    for c in top.first(10) { print("{heli[c]} {name[c]}") }
    var un = 0
    for c, n in all { if !name.has(c) { un += n; eprint("missing [{c}] {n}") } }
    print("unmatched {un}")
    for c in top.first(12) { eprint(c, heli[c]) }
    eprint(name.len(), name.has(""), name.has(" "))
}
EOF
cat > 3a.sgm <<'EOF'
struct V { location: str, date: str, daily_vaccinations: int = 0 }
fn main(path: str) reads path {
    var m: {str: int} = {}
    flow v in csv(path, V) {
        if v.location == "World" { m[v.date.first(7)] += v.daily_vaccinations }
    }
    for k in m.keys().sorted(by: -m[it], it).first(3) { print("{k} {m[k]}") }
}
EOF
cat > 3b.sgm <<'EOF'
struct V { location: str, date: str, daily_vaccinations: int = 0 }
fn main(path: str) reads path {
    let places = ["Africa", "Asia", "Europe", "North America", "Oceania", "South America"]
    var m: {str: {str: int}} = {}
    flow v in csv(path, V) {
        if v.location in places { m[v.location][v.date.first(7)] += v.daily_vaccinations }
    }
    for p in places {
        let t = m[p]
        let k = t.keys().sorted(by: -t[it], it)[0]
        print("{p} {k} {t[k]}")
    }
}
EOF
S=/tmp/agents/r2-B-sangam-2/bin/sangam
$S run 1.sgm data/airports.csv > out/1.txt; $S run 2.sgm data/countries.csv data/airports.csv > out/2.txt
$S run 3a.sgm data/vacc.csv > out/3a.txt; $S run 3b.sgm data/vacc.csv > out/3b.txt
head -50 out/*
~~~

Result:

~~~
missing [XK] 25
missing [ZZ] 2
missing [XP] 9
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
IT 361
249 false false
==> out/1.txt <==
small_airport 42790 IN-0003 16200
heliport 23396 NP-0007 17372
closed 13798 PE-0049 14809
medium_airport 4116 ZUDC 14472
seaplane_base 1281 US-1087 6534
large_airport 1171 SLLP 13355
balloonport 62 MX-2284 7579

==> out/2.txt <==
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

==> out/3a.txt <==
2021-08 1194382616
2021-12 1138293173
2021-06 1126470352

==> out/3b.txt <==
Africa 2021-12 62276470
Asia 2021-08 890108705
Europe 2021-06 148767311
North America 2021-04 112402651
Oceania 2021-09 10613422
South America 2021-08 95640228
~~~

## Turn 4 (12:04:42 UTC)

**Bash**

~~~
cd /tmp/agents/r2-B-sangam-2 && bin/sangam run - data/vacc.csv data/airports.csv <<'EOF'
struct V { location: str, date: str, daily_vaccinations: str = "" }
struct A { ident: str, elevation_ft: str = "" }
fn main(p: str, q: str) reads p, q {
    var bad = 0; var n = 0; var w = 0.0
    for v in csv(p, V) {
        n += 1
        if v.daily_vaccinations != "" && str(v.daily_vaccinations.int_or(-7)) != v.daily_vaccinations { bad += 1 }
        if v.location == "World" && v.date.starts_with("2021-08") { w += v.daily_vaccinations.float() }
    }
    var bade = 0
    for a in csv(q, A) { if a.elevation_ft != "" && str(a.elevation_ft.int_or(-7)) != a.elevation_ft { bade += 1; print(a.ident, a.elevation_ft) } }
    print(n, bad, w, bade)
}
EOF
~~~

Result:

~~~
196246 0 1194382616.0 0
~~~

## Turn 5 (12:04:45 UTC)

**SubagentHandback**

~~~
{
 "message": "All three tasks are done, computed only with Sangam (1.sgm, 2.sgm, 3a.sgm, 3b.sgm in /tmp/agents/r2-B-sangam-2). All four ran without errors on the first try.\nOutputs are out/1.txt (7 types, small_airport first with 42790), out/2.txt (top country \"8229 US\", last line \"unmatched 36\"), out/3a.txt (top month 2021-08, 1194382616) and out/3b.txt (6 lines).\nChecks: row counts match the files, and a Sangam check found only whole numbers in the elevation and daily_vaccinations columns.\nUnsure of: nothing that changes the answers. The US shows as \"US\" because that is what the `CLDR display name` column holds; the 36 unmatched airports have codes XK (25), XP (9) and ZZ (2)."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

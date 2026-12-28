# Run J-sangam-2

**Given to the agent**

Work only inside /tmp/agents/r5-J-sangam-2. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

There are five questions about the big files in data/ in questions/1.md to questions/5.md. They come one after another, as from a person who asks the next thing after seeing an answer: open a question only after you have saved the answer to the one before. Answer them by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r5-J-sangam-2/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed with Sangam and saved where the question says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which questions you finished, and anything you're unsure of.

## Turn 1 (13:51:25 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat SKILL.md; ls -laL . data questions; cat questions/1.md; for f in data/*; do echo "== $f"; head -c 1500 "$f"; done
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
var failed = []
flow r in scan("data/access.log", "{ip} - - [{time}] \"{method} {path} {}\" {status:int} {bytes:int}") {
    status[r.status] += 1
    bytes[r.path] += r.bytes
    if r.status >= 500 { failed.push(r) }
}
for s, n in status.sorted() { print("{s}: {n}") }
for p, n in bytes.top(2) { print("{n} bytes {p}") }
for r in failed { print(r.time[12..17], r.ip, r.
[cut]
~~~

## Turn 2 (13:51:28 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; time bin/sangam look data/cve.jsonl | cut -c1-220 | head -c 20000
~~~

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat > /tmp/agents/r5-J-sangam-2/out/q1.sgm <<'EOF'
var n = {}
var by = {}
var states = {}
var odd = {}
flow r in json("data/cve.jsonl", {cveMetadata: {state = "?", datePublished = "", assignerShortName = "?"}}) {
    let m = r.cveMetadata
    states[m.state] += 1
    if m.state == "PUBLISHED" {
        let y = m.datePublished.first(4)
        n[y] += 1
        by[y][m.assignerShortName] += 1
        if y == "" or m.assignerShortName == "?" { odd["{y} {m.assignerShortName}"] += 1 }
    }
}
fn tenths(a: int, b: int) -> str {
    // a/b*100 with one decimal, half up
    let t = int(floor((2000 * a + b) / (2 * b)))
    let s = if t < 0 { "-" } else { "" }
    let u = abs(t)
    return "{s}{int(u / 10)}.{u % 10}"
}
var out = []
for y in 2017..=2026 {
    let c = n[str(y)]
    let p = n[str(y - 1)]
    var top = 0
    for a, k in by[str(y)].top(5) { top += k }
    out.push("{y},{c},{tenths(c - p, p)},{by[str(y)].len()},{tenths(top, c)}")
}
write("out/1.txt", out.join("\n") + "\n")
eprint(to_json(states), to_json(odd), to_json(n))
EOF
time bin/sangam run out/q1.sgm; cat out/1.txt
~~~

Result:

~~~
data/cve.jsonl: 454812 records

  containers               record   
    cna                    record   
      affected             list     in 95.693%
        each               record   
          product          str      in 99.723%, " Control for emPC-A/iMX6" to "헤이카카오 Hey Kakao App"
          vendor           str      in 99.725%, " AMD" to "코스모스팜 – Cosmosfarm", often "n/a", "Microsoft", "Linux", "Apple", "Oracle Corporation"
          versions         list     in 99.302%
          defaultStatus    str      in 36.457%, "affected" to "unknown", often "unaffected", "affected", "unknown"
          repo             str      in 11.297%, "git://code.qt.io/qt/qtsvg.git" to "ssh:[address]:bc-fips-"
          modules          list     in 2.868%
          collectionURL    str      in 7.289%, "http://git.moodle.org/gw?p=moodle.git" to "https://www3.panasonic.biz/ac/e/fasys/sof", often "https://wordpress.org/plugins", "https://repo.maven.apache.org/maven2", "https
          packageName      str      in 7.108%, " " to "zoya"
          programFiles     list     in 9.158%
          programRoutines  list     in 0.501%
          cpes             list     in 4.815%
          platforms        list     in 8.028%
          packageURL       str      in 2.686%, "pkg:/maven/org.apache.cxf/cxf-rt-databind" to "pkg:wordpress-plugin/wpdiscuz"
          cpe              list     in 0.002%
          x_edition        str      in 0.000%, "CD" to "LTS"
          x_SWEdition      str      in 0.000%, "CD" to "LTS"
      descriptions         list     in 95.693%
        each               record   
          lang             str      "de" to "lv", often "en", "en-US", "de"
          value            str      [examples]
          supportingMedia  list     in 15.130%
      problemTypes         list     in 89.411%
        each               record   
          descriptions     list     
      providerMetadata     record   
        dateUpdated        str      in 100.000%, "2001-11-28T10:00:00.000Z" to "2026-12-28T13:03:46.125Z"
        orgId              str      "001d69cf-3fc9-4203-93fb-9865b54e05b2" to "ffb98d57-deaa-4918-a669-5225ccc13e39", often "8254265b-2729-46b6-b9e3-3dfca2d5bfca", "a0819718-46f1-4df5-94e2-005712e83aaa", "21595511-bba5-4
        shortName          str      in 99.997%, "1E" to "zte", often "mitre", "GitHub_M", "Patchstack", "Linux", "microsoft"
      references           list     in 95.693%
        each               record   
          name             str      in 42.719%, ".NET Core & .NET Framework Denial of Serv" to "zzflashchat-help-file-include(37293)"
          tags             list     in 73.901%
          url              str      "ftp://FTP2.DLINK.COM/SECURITY_ADVISEMENTS" to "https://zzzxiin.github.io/post/phone-clea"
      x_legacyV4Record     record   in 38.533%
        CVE_data_meta      record   
          [name]      "[address]" [name] "[address]", [name] "[address]", "[address]", "[address]", "[address]", "[address]"
          ID               str      "CVE-1999-0001" to "CVE-2026-7373"
          STATE            str      always "PUBLIC"
          REQUESTER        str      in 0.785%, "[address]" [name] "[address]"
          TITLE            str      in 7.899%, " Code Injection in display of tag title o" to "zip slip in ORAS"
          DATE_PUBLIC      str      in 9.287%, "2009-07-01T00:00:00.000Z" to "Sep 28, 2022, 12:00:00 AM"
          AKA              str      in 0.379%, "AMNESIA:33 CVE-2020-17437" to "vivo Mobile Communication Technology Co. "
          DATE_ASSIGNED    str      in 0.619%, "1/11/2018 14:07:39" to "4/5/2018 18:20:32"
          UPDATED          str      in 0.045%, "2017-07-22T15:30Z" to "2022-03-10T21:00:00Z"
          DATE_REQUESTED   str      in 0.196%, "2016-06-21T00:00:00" to "2019-02-04T11:22:33"
          STATE_DETAIL     str      in 0.001%, "BAD_REF_URL"
          vendor_name      str      in 0.002%, always "SAP SE"
          DATA_ASSIGNED    str      in 0.001%, "2020-04-02" to "2020-09-03"
          DATE_ASSIGNEDE   str      in 0.001%, "2021-02-01"
        affects            record   in 99.999%
          vendor           record   
        data_format        str      always "MITRE"
        data_type          str      always "CVE"
        data_version       str      "4.0" to "5.0", often "4.0"
        description        record   
          description_data list     
        problemtype        record   in 99.998%
          problemtype_data list     
        references         record   
          reference_data   list     
        credit             record or list or str in 3.922%, "1sd3d" to "ziming zhang from Codesafe Team of Legend"
          each             record or str "Antti Levomäki, Christian Jalio, Joonas " to "Special thanks is given to Pawel.Batunek@"
          credit_data      record   
        generator          record or str in 4.022%, "WPScan CVE Generator" to "vuldb.com", often "WPScan CVE Generator", "vuldb.com"
          engine           str      "Robot Vulnerability Database (RVD)" to "vulnogram 0.2.0", often "Vulnogram 0.0.9", "Robot Vulnerability Database (RVD)", "Vulnogram 0.0.7", "Vulnogram 0.0.8"
        impact             record or list in 13.090%, null in 13
          cvss             record or list in 89.448%
          cvssv3           record   in 10.371%
          each             record   
          impact_data      record   in 0.181%
        source             record   in 8.107%
          advisory         str      in 52.073%, "0001" to "vde-2021-018"
          defect           list     in 25.304%
          discovery        str      in 99.592%, "Brett Casper / Wisconsin Physicians Servi" to "Will Dormann of CERT/CC", often "EXTERNAL", "UNKNOWN", "INTERNAL", "USER", "Will Dormann of CERT/CC"
          found_during     str      in
[cut]
~~~

Result:

~~~
{"PUBLISHED":435221,"REJECTED":19591} {} {"2000":1437,"1999":320,"2001":1323,"2020":18363,"2002":1690,"2004":1612,"2003":1223,"2005":6708,"2006":6885,"2007":7211,"2009":5732,"2010":4639,"2011":4150,"2016":6457,"2014":7928,"2015":6494,"2021":20177,"2025":48149,"2019":17308,"2013":5187,"2008":5673,"2018":16510,"2026":126346,"2022":24999,"2017":14642,"2023":28847,"2024":39923,"2012":5288}

real	0m0.531s
user	0m0.915s
sys	0m0.037s
2017,14642,126.8,68,65.3
2018,16510,12.8,75,60.7
2019,17308,4.8,99,60.8
2020,18363,6.1,123,56.8
2021,20177,9.9,161,48.4
2022,24999,23.9,201,47.3
2023,28847,15.4,262,45.3
2024,39923,38.4,307,53.1
2025,48149,20.6,365,56.6
2026,126346,162.4,446,45.6
~~~

## Turn 3 (13:51:41 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat questions/2.md; bin/sangam look data/cve.jsonl | cut -c1-260 | sed -n '/^  cveMetadata/,$p;/^    adp/,$p' | head -120
~~~

Result:

~~~
2026 is far above 2025. Who is behind that jump?

Compare each assigner (`assignerShortName`) between 2025 and 2026, again only records with `state` `PUBLISHED` and with the year taken from `datePublished`. An assigner with no records in one of the two years counts as 0 there. List the 15 assigners whose number of records rose the most in absolute terms:

`assigner,records_2025,records_2026,increase,share`

- share: the assigner's increase in percent of the net increase of the whole list from 2025 to 2026 (all published records of 2026 minus all of 2025), one decimal, half up

Largest increase first; ties by assigner name in ascending order. No header, no percent signs.

Save the output as out/2.txt.
    adp                    list     in 92.820%
      each                 record   
        providerMetadata   record   
          orgId            str      "0b0ca135-0b70-47e7-9f44-1890c2a1c46c" to "af854a3a-2127-422b-91ae-364da2661108", often "af854a3a-2127-422b-91ae-364da2661108", "134c704f-9b21-4f2e-91b3-4a467353bcc0", "0b142b55-0307-4c5a-b3c9-f314f3fb7c5e", "0b0ca135-0b70-4
          shortName        str      "CISA-ADP" to "siemens-SADP", often "CVE", "CISA-ADP", "siemens-SADP", "redhat-SADP"
          dateUpdated      str      "2024-06-04T17:11:50.560Z" to "2026-12-28T13:05:32.221Z"
        title              str      in 99.510%, "389-ds-base: 389-ds-base: integer overflo" to "zlib: zlib: Arbitrary code execution via ", often "CVE Program Container", "CISA ADP Vulnrichment"
        references         list     in 54.700%
          each             record   
        problemTypes       list     in 10.026%
          each             record   
        affected           list     in 4.723%
          each             record   
        metrics            list     in 49.291%
          each             record   
        timeline           list     in 0.538%
          each             record   
        x_adpType          str      in 0.706%, always "supplier"
        datePublic         str      in 0.233%, "2024-01-31T20:01:00.000Z" to "2026-06-29T13:22:44.674Z"
        descriptions       list     in 0.251%
          each             record   
        solutions          list     in 0.174%
          each             record   
        workarounds        list     in 0.138%
          each             record   
        x_generator        record   in 0.326%
          engine           str      "ADPogram 0.0.1" to "sadp-cli 1.0.0", often "sadp-cli 1.0.0", "ADPogram 0.0.1"
        tags               list     in 0.017%
          each             str      always "x_bundling-flagged-by-CVE-Program"
  cveMetadata              record   
  cveMetadata              record   
    assignerOrgId          str      "001d69cf-3fc9-4203-93fb-9865b54e05b2" to "ffb98d57-deaa-4918-a669-5225ccc13e39", often "8254265b-2729-46b6-b9e3-3dfca2d5bfca", "a0819718-46f1-4df5-94e2-005712e83aaa", "21595511-bba5-4825-b968-b78d1f9984a3", "416baaa9-dc9f-4
    assignerOrgId          str      "001d69cf-3fc9-4203-93fb-9865b54e05b2" to "ffb98d57-deaa-4918-a669-5225ccc13e39", often "8254265b-2729-46b6-b9e3-3dfca2d5bfca", "a0819718-46f1-4df5-94e2-005712e83aaa", "21595511-bba5-4825-b968-b78d1f9984a3", "416baaa9-dc9f-4
    assignerShortName      str      "1E" to "zte", often "mitre", "GitHub_M", "Patchstack", "Linux", "microsoft"
    assignerShortName      str      "1E" to "zte", often "mitre", "GitHub_M", "Patchstack", "Linux", "microsoft"
    cveId                  str      "CVE-1999-0001" to "CVE-2027-20604"
    cveId                  str      "CVE-1999-0001" to "CVE-2027-20604"
    datePublished          str      in 98.396%, "1999-09-29T00:00:00.000Z" to "2026-12-28T13:03:46.125Z"
    datePublished          str      in 98.396%, "1999-09-29T00:00:00.000Z" to "2026-12-28T13:03:46.125Z"
    dateReserved           str      "1999-06-07T00:00:00.000Z" to "2026-12-28T05:09:50.784Z"
    dateReserved           str      "1999-06-07T00:00:00.000Z" to "2026-12-28T05:09:50.784Z"
    dateUpdated            str      "2001-12-09T10:00:00.000Z" to "2026-12-28T13:05:32.221Z"
    dateUpdated            str      "2001-12-09T10:00:00.000Z" to "2026-12-28T13:05:32.221Z"
    state                  str      "PUBLISHED" to "REJECTED", often "PUBLISHED", "REJECTED"
    state                  str      "PUBLISHED" to "REJECTED", often "PUBLISHED", "REJECTED"
    dateRejected           str      in 4.307%, "2001-12-09T10:00:00.000Z" to "2026-12-28T04:53:33.415Z"
    dateRejected           str      in 4.307%, "2001-12-09T10:00:00.000Z" to "2026-12-28T04:53:33.415Z"
    requesterUserId        str      in 0.151%, "01d7ebfd-4418-401d-b8e4-f5ae3da29160" to "fce08686-75c8-492d-867f-46232ff5c6d5"
    requesterUserId        str      in 0.151%, "01d7ebfd-4418-401d-b8e4-f5ae3da29160" to "fce08686-75c8-492d-867f-46232ff5c6d5"
    serial                 int      in 0.011%, 1 to 1
    serial                 int      in 0.011%, 1 to 1
  dataType                 str      always "CVE_RECORD"
  dataType                 str      always "CVE_RECORD"
  dataVersion              str      "5.0" to "5.2", often "5.1", "5.2", "5.0"
  dataVersion              str      "5.0" to "5.2", often "5.1", "5.2", "5.0"


flow r in json("data/cve.jsonl", {containers: {cna: {affected: [{product = "", vendor = "", versions: [{status, version, lessThanOrEqual = "", versionType = "", lessThan = "", changes: [{at, status}] = []}] = [], defaultStatus = "", repo = "", modules: [str] =
flow r in json("data/cve.jsonl", {containers: {cna: {affected: [{product = "", vendor = "", versions: [{status, version, lessThanOrEqual = "", versionType = "", lessThan = "", changes: [{at, status}] = []}] = [], defaultStatus = "", repo = "", modules: [str] =
~~~

## Turn 4 (13:51:46 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat > out/q2.sgm <<'EOF'
fn tenths(a: int, b: int) -> str {
    let t = int(floor((2000 * a + b) / (2 * b)))
    let s = if t < 0 { "-" } else { "" }
    let u = abs(t)
    return "{s}{int(u / 10)}.{u % 10}"
}
var by = {}
var net = 0
flow r in json("data/cve.jsonl", {cveMetadata: {state = "?", datePublished = "", assignerShortName = "?"}}) {
    let m = r.cveMetadata
    if m.state == "PUBLISHED" {
        let y = m.datePublished.first(4)
        if y == "2025" { by[m.assignerShortName].a += 1; net -= 1 }
        if y == "2026" { by[m.assignerShortName].b += 1; net += 1 }
    }
}
var out = []
for k, v in by.sorted(by: -(it.b - it.a), key).first(15) {
    out.push("{k},{v.a},{v.b},{v.b - v.a},{tenths(v.b - v.a, net)}")
}
write("out/2.txt", out.join("\n") + "\n")
eprint(net)
EOF
bin/sangam run out/q2.sgm; cat out/2.txt; test -s out/2.txt && cat questions/3.md
~~~

Result:

~~~
78197
VulnCheck,1072,15778,14706,18.8
GitHub_M,2866,14347,11481,14.7
Linux,5674,11938,6264,8.0
microsoft,1244,6896,5652,7.2
Chrome,195,4928,4733,6.1
oracle,314,4893,4579,5.9
VulDB,5901,8133,2232,2.9
WPScan,595,2776,2181,2.8
apache,218,2122,1904,2.4
redhat,300,1978,1678,2.1
ibm,606,2156,1550,2.0
Wordfence,3450,4959,1509,1.9
mozilla,208,1215,1007,1.3
apple,730,1547,817,1.0
dell,223,1035,812,1.0
So it is mostly a handful of assigners. Does that also change what kind of flaws we get, or is it just more of the same?

Weaknesses are given as CWE numbers: the `cweId` of the entries in `problemTypes[].descriptions[]`. They can stand in the assigner's own part of the record (`containers.cna`) and in the additions by others (`containers.adp[]`); take both together, and count a CWE number once per record however often it appears there. Use published records of 2025 and 2026 as before.

Take the 20 CWE numbers that occur in the most records of 2026 (ties by CWE number as text, ascending). For each give:

`cwe,records_2025,records_2026,share_2025,share_2026,change,main_assigner,main_records`

- share_2025, share_2026: percent of that year's records that have at least one `cweId`, two decimals
- change: share_2026 minus share_2025 in percentage points, computed from the unrounded shares, two decimals, with a minus sign when negative and no plus sign
- main_assigner, main_records: the assigner (`assignerShortName`) with the most 2026 records of that CWE number, and how many it has

Round half up (for a negative change, round its absolute value). Sort by the unrounded change, largest first; ties by CWE number as text. No header.

Save the output as out/3.txt.
~~~

## Turn 5 (13:51:56 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat > out/q3.sgm <<'EOF'
fn dec2(a: int, b: int) -> str {      // a/b*100, a >= 0
    let t = int(floor((20000 * a + b) / (2 * b)))
    let f = t % 100
    return "{int(t / 100)}.{int(f / 10)}{f % 10}"
}
var n1 = 0
var n2 = 0
var c1 = {}
var c2 = {}
var who = {}
var odd = {}
flow r in json("data/cve.jsonl", {
    cveMetadata: {state = "?", datePublished = "", assignerShortName = "?"},
    containers: {
        cna: {problemTypes: [{descriptions: [{cweId = ""}] = []}] = []} = {},
        adp: [{problemTypes: [{descriptions: [{cweId = ""}] = []}] = []}] = []
    }
}) {
    let m = r.cveMetadata
    let y = m.datePublished.first(4)
    if m.state != "PUBLISHED" or (y != "2025" and y != "2026") { continue }
    var seen = {}
    for p in r.containers.cna.problemTypes { for d in p.descriptions { if d.cweId != "" { seen.add(d.cweId) } } }
    for a in r.containers.adp { for p in a.problemTypes { for d in p.descriptions { if d.cweId != "" { seen.add(d.cweId) } } } }
    if seen.len() == 0 { continue }
    if y == "2025" { n1 += 1 } else { n2 += 1 }
    for c, t in seen {
        if !c.matches(r"^CWE-[1-9]\d*$") { odd[c] += 1 }
        if y == "2025" { c1[c] += 1 } else { c2[c] += 1; who[c][m.assignerShortName] += 1 }
    }
}
var rows = []
for c, k in c2.top(20) {
    let a = c1.get(c, 0)
    rows.push({cwe: c, a: a, b: k, d: k * n1 - a * n2})
}
rows.sort(by: -it.d, it.cwe)
var out = []
for x in rows {
    let ch = dec2(abs(x.d), n1 * n2)
    let sign = if x.d < 0 and ch != "0.00" { "-" } else { "" }
    for w, k in who[x.cwe].top(1) {
        out.push("{x.cwe},{x.a},{x.b},{dec2(x.a, n1)},{dec2(x.b, n2)},{sign}{ch},{w},{k}")
    }
}
write("out/3.txt", out.join("\n") + "\n")
eprint(n1, n2, to_json(odd))
EOF
bin/sangam run out/q3.sgm; cat out/3.txt
~~~

Result:

~~~
42526 114882 {}
CWE-863,485,3863,1.14,3.36,2.22,VulnCheck,824
CWE-416,838,4445,1.97,3.87,1.90,microsoft,1371
CWE-639,394,3106,0.93,2.70,1.78,VulnCheck,902
CWE-284,1253,5340,2.95,4.65,1.70,oracle,3000
CWE-918,556,2872,1.31,2.50,1.19,GitHub_M,836
CWE-122,543,2794,1.28,2.43,1.16,microsoft,1560
CWE-306,469,2590,1.10,2.25,1.15,oracle,659
CWE-125,736,3295,1.73,2.87,1.14,microsoft,739
CWE-22,1076,3968,2.53,3.45,0.92,GitHub_M,993
CWE-787,613,2689,1.44,2.34,0.90,VulnCheck,363
CWE-200,831,3201,1.95,2.79,0.83,GitHub_M,580
CWE-862,2325,7209,5.47,6.28,0.81,Patchstack,1831
CWE-770,365,1865,0.86,1.62,0.77,GitHub_M,520
CWE-400,457,1966,1.07,1.71,0.64,GitHub_M,568
CWE-20,680,2423,1.60,2.11,0.51,Chrome,487
CWE-78,885,2834,2.08,2.47,0.39,VulDB,570
CWE-94,1385,2482,3.26,2.16,-1.10,VulDB,837
CWE-74,2568,2268,6.04,1.97,-4.06,VulDB,1970
CWE-89,3969,4905,9.33,4.27,-5.06,VulDB,1458
CWE-79,7885,11318,18.54,9.85,-8.69,Wordfence,2245
~~~

## Turn 6 (13:51:58 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat questions/4.md; bin/sangam look data/cve.jsonl | sed -n '/^flow/,$p' | head -c 9000
~~~

Result:

~~~
The numbers alone don't tell me what must be patched at once. What matters is what is really attacked, and how much time we have.

CISA, the US agency, keeps a list of vulnerabilities known to be exploited (KEV). In a record it shows up as an entry in `containers.adp[].metrics[]` that has `other.type` equal to `kev`; `other.content.dateAdded` is the day it went on that list. Take the published records that have such an entry with a `dateAdded` of 2024-01-01 or later, whatever year the CVE itself is from.

For each record, the delay is the number of days from the day of publication (the first ten characters of `datePublished`) to `dateAdded`; it is negative if the KEV date is earlier.

Group by vendor: the `vendor` of the entries in `containers.cna.affected[]`, with white space at both ends removed and in lower case. A record counts once for each different vendor it names. Leave out missing and empty vendors and `n/a`. For every vendor with at least 5 such records give:

`vendor|records|median_delay|by_publication|after_30_days`

- median_delay: the median delay in days, one decimal (the mean of the two middle values if the number is even)
- by_publication: records with a delay of 0 or less
- after_30_days: records with a delay of more than 30

Most records first; ties by vendor in ascending order. No header.

Save the output as out/4.txt.
flow r in json("data/cve.jsonl", {containers: {cna: {affected: [{product = "", vendor = "", versions: [{status, version, lessThanOrEqual = "", versionType = "", lessThan = "", changes: [{at, status}] = []}] = [], defaultStatus = "", repo = "", modules: [str] = [], collectionURL = "", packageName = "", programFiles: [str] = [], programRoutines: [{name}] = [], cpes: [str] = [], platforms: [str] = [], packageURL = "", cpe: [str] = [], x_edition = "", x_SWEdition = ""}] = [], descriptions: [{lang, value, supportingMedia: [{base64 = false, type, value}] = []}] = [], problemTypes: [{descriptions: [{description, lang, type = "", cweId = ""}]}] = [], providerMetadata: {dateUpdated = "", orgId, shortName = ""}, references: [{name = "", tags: [str] = [], url}] = [], x_legacyV4Record: {CVE_data_meta: {ASSIGNER, ID, STATE, REQUESTER = "", TITLE = "", DATE_PUBLIC = "", AKA = "", DATE_ASSIGNED = "", UPDATED = "", DATE_REQUESTED = "", STATE_DETAIL = "", vendor_name = "", DATA_ASSIGNED = "", DATE_ASSIGNEDE = ""}, affects: {vendor: {vendor_data: [{product: {product_data: [{product_name, version: {version_data: [{version_value, affected = "", version_affected = "", platform = "", version_name = "", versions_affected = "", configuration = "", version_begin = "", version_number = ""}]}}]}, vendor_name}]}} = {}, data_format, data_type, data_version, description: {description_data: [{lang, value}]}, problemtype: {problemtype_data: [{description: [{lang, value}]}]} = {}, references: {reference_data: [{name = "", refsource = "", url, title = ""}]}, credit = "", generator = "", impact = "", source: {advisory = "", defect: [str] = [], discovery = "", found_during = ""} = {}, exploit = "", configuration = "", solution = "", work_around: [{lang, value = ""}] = [], cve_id = "", timeline: [{lang, time = "", value = ""}] = [], x_advisoryEoL = false, x_affectedList: [str] = [], discoverer = "", CNA_private: {CVE_list: [str] = [], CVE_table_description: [str] = [], internal_comments = "", owner, publish: {month, year, ym}, share_with_CVE: bool, todo: [str] = [], Priority = "", STATE = "", TYPE = "", affectsSummary: {affected: [str], appliesTo: [str], product_versions: [str], unaffected: [str], unknown: [str]} = {}, show_cvss = false, Current_Status = "", affectedKeywords: [str] = []} = {}, workaround: {workaround_data: {description: {description_data: [{lang, value}]}}} = {}, x_likelyAffectedList: [str] = [], containers: {cna: {affected: [{defaultStatus, product, vendor, versions: [{lessThanOrEqual, status, version, versionType}]}], descriptions: [{lang, supportingMedia: [{base64: bool, type, value}], value}], impacts: [{capecId, descriptions: [{lang, value}]}], metrics: [{cvssV3_1: {attackComplexity, attackVector, availabilityImpact, baseScore: float, baseSeverity, confidentialityImpact, integrityImpact, privilegesRequired, scope, userInteraction, vectorString, version}, format, scenarios: [{lang, value}]}], problemTypes: [{descriptions: [{cweId, description, lang, type}]}], providerMetadata: {orgId}, references: [{url}], source: {discovery}, title, x_generator: {engine}}} = {}, cveMetadata: {assignerOrgId, cveId, requesterUserId, serial: int, state} = {}, dataType = "", dataVersion = ""} = {}, rejectedReasons: [{lang, value, supportingMedia: [{base64: bool, type, value}] = []}] = [], datePublic = "", tags: [str] = [], x_generator = "", metrics: [{cvssV3_1: {version, baseScore: float, baseSeverity, vectorString, attackVector = "", attackComplexity = "", privilegesRequired = "", userInteraction = "", scope = "", confidentialityImpact = "", integrityImpact = "", availabilityImpact = "", exploitCodeMaturity = "", remediationLevel = "", reportConfidence = "", temporalScore = 0.0, temporalSeverity = "", availabilityRequirement = "", confidentialityRequirement = "", environmentalScore = 0.0, environmentalSeverity = "", integrityRequirement = "", modifiedAttackComplexity = "", modifiedAttackVector = "", modifiedAvailabilityImpact = "", modifiedConfidentialityImpact = "", modifiedIntegrityImpact = "", modifiedPrivilegesRequired = "", modifiedScope = "", modifiedUserInteraction = ""} = {}, format = "", cvssV4_0: {version, vectorString, attackVector = "", attackComplexity = "", attackRequirements = "", privilegesRequired = "", userInteraction = "", vulnConfidentialityImpact = "", vulnIntegrityImpact = "", vulnAvailabilityImpact = "", subConfidentialityImpact = "", subIntegrityImpact = "", subAvailabilityImpact = "", baseScore: float, baseSeverity, Automatable = "", Recovery = "", Safety = "", providerUrgency = "", valueDensity = "", vulnerabilityResponseEffort = "", exploitMaturity = "", modifi
[cut]
~~~

## Turn 7 (13:52:06 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat > out/q4.sgm <<'EOF'
var by = {}
var chk = {}
var total = 0
flow r in json("data/cve.jsonl", {
    cveMetadata: {cveId, state = "?", datePublished = ""},
    containers: {
        cna: {affected: [{vendor = ""}] = []} = {},
        adp: [{metrics: [{other: {type = "", content: {dateAdded = ""} = {}} = {}}] = []}] = []
    }
}) {
    if r.cveMetadata.state != "PUBLISHED" { continue }
    var added = ""
    var k = 0
    var dates = {}
    for a in r.containers.adp { for m in a.metrics {
        if m.other.type == "kev" {
            k += 1
            let d = m.other.content.dateAdded
            dates.add(d)
            if !d.matches(r"^\d{4}-\d\d-\d\d$") { chk["format {d}"] += 1 }
            if d >= "2024-01-01" and (added == "" or d < added) { added = d }
        }
    } }
    if k > 0 { chk["kev entries {k} distinct dates {dates.len()}"] += 1 }
    if added == "" { continue }
    let days = int((time(added.first(10), "%Y-%m-%d") - time(r.cveMetadata.datePublished.first(10), "%Y-%m-%d")) / 86400)
    total += 1
    var vs = {}
    for a in r.containers.cna.affected {
        let v = a.vendor.trim().lower()
        if v != "" and v != "n/a" { vs.add(v) }
    }
    if vs.len() == 0 { chk["no vendor"] += 1 }
    for v, t in vs { by[v].push(days) }
}
var out = []
for v, ds in by.sorted(by: -it.len(), key) {
    let n = ds.len()
    if n < 5 { continue }
    let s = ds.sorted()
    let med = (s[int((n - 1) / 2)] + s[int(n / 2)]) / 2
    out.push("{v}|{n}|{med:.1}|{len([d for d in s if d <= 0])}|{len([d for d in s if d > 30])}")
}
write("out/4.txt", out.join("\n") + "\n")
eprint(total, to_json(chk))
for v, ds in by.sorted() { eprint(ds.len(), "[{v}]") }
EOF
bin/sangam run out/q4.sgm 2>out/err4; head -c 6000 out/err4; echo; cat out/4.txt
~~~

Result:

~~~
806 {"kev entries 1 distinct dates 1":1859,"no vendor":126}
1 [7-zip]
1 [@tanstack]
5 [acronis]
13 [adobe]
1 [adodb]
2 [advantive]
2 [ahsay]
1 [alfasado inc.]
1 [ami]
14 [apache software foundation]
29 [apple]
1 [aquasecurity]
1 [argoproj]
4 [arista networks]
1 [arm ltd]
1 [array networks]
2 [asus]
3 [atlassian]
1 [avb disc soft]
1 [aviatrix]
1 [balbooa.com]
3 [barracuda networks]
5 [berriai]
4 [beyondtrust]
1 [brocade]
1 [centos-webpanel]
6 [checkpoint]
36 [cisco]
1 [citrix]
2 [citrix netscaler]
1 [citrix session recording]
1 [claris]
2 [cloud software group]
1 [collabora]
2 [commvault]
4 [connectwise]
1 [craft]
3 [craftcms]
3 [crushftp]
3 [d-link]
3 [danfoss]
3 [dassault systèmes]
1 [dd-wrt]
1 [dell]
1 [douglas wilson]
1 [draytek]
4 [drupal]
1 [edimax]
1 [eg secure solutions inc.]
1 [erlang]
5 [f5]
2 [facebook]
23 [fortinet]
1 [fortra]
2 [freepbx]
1 [freetype]
4 [geoserver]
1 [geosolutions-it]
2 [geovision]
1 [git]
1 [gitea]
5 [gitlab]
3 [gladinet]
1 [gnu]
1 [gogs]
35 [google]
1 [gpustack]
2 [grafana]
1 [hewlett packard enterprise (hpe)]
2 [hitachi vantara]
2 [ibm]
1 [icagenda.com]
1 [idunno]
25 [ivanti]
1 [jenkins project]
4 [jetbrains]
4 [jfrog]
1 [joomla! project]
1 [joomlack.fr]
1 [joomlacontenteditor.net]
1 [joomshaper.net]
1 [jquery]
2 [juniper networks]
1 [justice av solutions]
3 [kentico]
1 [kestra-io]
1 [kingsoft]
1 [kludex]
1 [knx association]
2 [langflow]
3 [langflow-ai]
1 [lantronix]
1 [libraesva]
3 [liferay]
14 [linux]
2 [litespeed technologies]
1 [livewire]
1 [marimo-team]
1 [mdaemon]
1 [meta]
2 [metabase]
106 [microsoft]
3 [mikrotik]
1 [mirasvit]
5 [mitel]
1 [mlflow]
1 [mongodb inc.]
1 [motex inc.]
1 [mozilla]
6 [n-able]
1 [n8n-io]
1 [nakivo]
7 [netscaler]
1 [north grid corporation]
1 [notepad-plus-plus]
1 [nrwl]
1 [onlyoffice]
1 [openbsd]
1 [openwave messaging (ireland) limited]
1 [optimizely]
13 [oracle corporation]
13 [palo alto networks]
4 [papercut]
1 [perforce]
3 [php group]
1 [ping identity]
4 [plex]
1 [prettier]
2 [progress software]
3 [progress software corporation]
1 [project-monia]
1 [projectsend]
1 [ptc]
2 [ptzoptics]
5 [qualcomm, inc.]
1 [qualitia co., ltd.]
2 [quantum]
1 [rails]
1 [rarlab]
1 [ray-project]
2 [rejetto]
1 [reviewdog]
2 [roundcube]
2 [samsung electronics]
2 [samsung mobile]
1 [sangoma]
1 [sap se]
4 [sap_se]
1 [sciencelogic]
3 [servicenow]
1 [siemens]
1 [signalwire]
1 [simplehelp]
1 [sitecore]
2 [six apart ltd.]
1 [sky co., ltd.]
1 [smartbedded]
3 [smartertools]
7 [solarwinds]
1 [soliton systems k.k.]
11 [sonicwall]
1 [splunk]
1 [srimax]
1 [sudo project]
1 [synology]
2 [sysaid]
1 [team-telnyx]
1 [teamt5]
3 [telemessage]
1 [the linux foundation]
1 [the linux kernel organization]
1 [tj-actions]
1 [tp-link]
1 [tp-link systems inc.]
2 [trend micro, inc.]
1 [trimble]
1 [triofox]
3 [trueconf]
1 [typo3]
3 [ubiquiti inc]
1 [unrealircd]
1 [vanderbilt university]
1 [vatesfr]
3 [veeam]
1 [vercel]
2 [versa]
2 [vitejs]
8 [vmware]
1 [vrana]
2 [watchguard]
1 [wazuh]
1 [webpros]
2 [wftpserver]
1 [win.rar gmbh]
3 [wordpress]
1 [wordpress foundation]
1 [wso2]
1 [xen-orchestra]
1 [xwiki]
1 [yiiframework]
2 [zammad gmbh]
2 [zimbra]
5 [zyxel]

microsoft|106|0.0|62|27
cisco|36|1.0|17|10
google|35|1.0|13|2
apple|29|2.0|4|11
ivanti|25|2.0|9|7
fortinet|23|7.0|7|9
apache software foundation|14|133.0|0|9
linux|14|104.0|0|13
adobe|13|71.0|0|10
oracle corporation|13|216.0|0|9
palo alto networks|13|3.0|5|3
sonicwall|11|1.0|4|3
vmware|8|19.0|1|3
netscaler|7|7.0|2|1
solarwinds|7|15.0|0|3
checkpoint|6|0.5|3|0
n-able|6|1.0|2|0
acronis|5|1.0|2|0
berriai|5|31.0|1|3
f5|5|0.0|3|2
gitlab|5|110.0|1|3
mitel|5|6.0|0|0
qualcomm, inc.|5|0.0|3|0
zyxel|5|7.0|0|2
~~~

## Turn 8 (13:52:08 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; rm out/err4; cat questions/5.md
~~~

Result:

~~~
For the big vendors the list often comes the same day or a day or two later, so waiting for it is not a plan. Give me the ones from this month that could be next.

I want the published records with `datePublished` on 2026-12-01 or later that meet all of these:

- CISA's assessment, the entry in `containers.adp[].metrics[]` with `other.type` equal to `ssvc`, has in its `other.content.options` the values `Exploitation` = `poc` or `active`, `Automatable` = `yes` and `Technical Impact` = `total`
- not on the KEV list, that is, no entry with `other.type` equal to `kev`
- at least one text in `containers.cna.descriptions[].value` contains the word `unauthenticated`, in upper or lower case, also inside a longer word
- the highest CVSS `baseScore` in the record is 9.8 or more. Look at all entries of `metrics[]` in `containers.cna` and in every `containers.adp[]`, in any CVSS version (the keys that start with `cvss`)

One line each:

`cve|published|score|vendor|product|assigner`

- published: the first ten characters of `datePublished`
- score: that highest base score, one decimal
- vendor, product: from the first entry of `containers.cna.affected[]`, exactly as written
- assigner: `assignerShortName`

Highest score first, then by CVE number: first the year, then the number after it, both as numbers, ascending. No header.

Save the output as out/5.txt.
~~~

## Turn 9 (13:52:23 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; cat > out/q5.sgm <<'EOF'
var rows = []
var chk = {}
flow r in json("data/cve.jsonl", {
    cveMetadata: {cveId, state = "?", datePublished = "", assignerShortName = ""},
    containers: {
        cna: {
            affected: [{vendor = "", product = ""}] = [],
            descriptions: [{value = ""}] = [],
            metrics: [{cvssV2_0: {baseScore = -1.0} = {}, cvssV3_0: {baseScore = -1.0} = {}, cvssV3_1: {baseScore = -1.0} = {}, cvssV4_0: {baseScore = -1.0} = {}}] = []
        } = {},
        adp: [{metrics: [{
            cvssV2_0: {baseScore = -1.0} = {}, cvssV3_0: {baseScore = -1.0} = {}, cvssV3_1: {baseScore = -1.0} = {}, cvssV4_0: {baseScore = -1.0} = {},
            other: {type = "", content: {options: [{Exploitation = "", Automatable = "", Technical_Impact = ""}] = []} = {}} = {}
        }] = []}] = []
    }
}) {
    let m = r.cveMetadata
    if m.state != "PUBLISHED" or m.datePublished < "2026-12-01" { continue }
    chk["december"] += 1
    var kev = false
    var ssvc = false
    var n = 0
    var score = -1.0
    for x in r.containers.cna.metrics { score = max(score, max(max(x.cvssV2_0.baseScore, x.cvssV3_0.baseScore), max(x.cvssV3_1.baseScore, x.cvssV4_0.baseScore))) }
    for a in r.containers.adp { for x in a.metrics {
        score = max(score, max(max(x.cvssV2_0.baseScore, x.cvssV3_0.baseScore), max(x.cvssV3_1.baseScore, x.cvssV4_0.baseScore)))
        if x.other.type == "kev" { kev = true }
        if x.other.type == "ssvc" {
            n += 1
            var e = false
            var u = false
            var t = false
            for o in x.other.content.options {
                if o.Exploitation != "" { chk["E {o.Exploitation}"] += 1 }
                if o.Automatable != "" { chk["A {o.Automatable}"] += 1 }
                if o.Technical_Impact != "" { chk["T {o.Technical_Impact}"] += 1 }
                if o.Exploitation == "poc" or o.Exploitation == "active" { e = true }
                if o.Automatable == "yes" { u = true }
                if o.Technical_Impact == "total" { t = true }
            }
            if e and u and t { ssvc = true }
        }
    } }
    chk["ssvc entries {n}"] += 1
    if !ssvc { continue }
    chk["ssvc match"] += 1
    if kev { chk["ssvc match but kev"] += 1; continue }
    var un = false
    for d in r.containers.cna.descriptions { if d.value.lower().contains("unauthenticated") { un = true } }
    if !un or score < 9.8 { continue }
    let p = m.cveId.split("-")
    var vendor = ""
    var product = ""
    if r.containers.cna.affected.len() > 0 { vendor = r.containers.cna.affected[0].vendor; product = r.containers.cna.affected[0].product }
    rows.push({s: score, y: p[1].int(), k: p[2].int(), line: "{m.cveId}|{m.datePublished.first(10)}|{score:.1}|{vendor}|{product}|{m.assignerShortName}"})
}
rows.sort(by: -it.s, it.y, it.k)
write("out/5.txt", [x.line for x in rows].join("\n") + "\n")
eprint(rows.len())
for k, n in chk.sorted() { eprint(n, k) }
EOF
bin/sangam run out/q5.sgm; cat out/5.txt
bin/sangam run - <<'EOF'
var keys = {}
flow l in lines("data/cve.jsonl") { if l.contains("\"cvss") { for k in l.find_all(r#""cvss\w*":"#) { keys[k] += 1 } } }
for k, n in keys.sorted() { print(n, k) }
EOF
~~~

Result:

~~~
23
12401 A no
3471 A yes
34 E active
13657 E none
2181 E poc
10445 T partial
5427 T total
19287 december
3415 ssvc entries 0
15872 ssvc entries 1
143 ssvc match
14 ssvc match but kev
CVE-2026-96783|2026-12-07|10.0|dromara|MaxKey|GitHub_M
CVE-2026-102659|2026-12-22|10.0|pheditor|pheditor|GitHub_M
CVE-2026-152979|2026-12-15|10.0|sooperset|mcp-atlassian|VulnCheck
CVE-2022-51036|2026-12-17|9.8|Shenzhen Landray Software Co., Ltd.|Landray Office Automation (OA)|VulnCheck
CVE-2026-64854|2026-12-07|9.8|versity|versitygw|GitHub_M
CVE-2026-76636|2026-12-08|9.8|Diamond Key International|Omega 5000|VulnCheck
CVE-2026-86037|2026-12-11|9.8|Receipt-Wrangler|receipt-wrangler|GitHub_M
CVE-2026-129697|2026-12-18|9.8|Myddleware|Myddleware|sba-research
CVE-2026-132152|2026-12-08|9.8|ADTRAN|SmartOS|certcc
CVE-2026-137330|2026-12-02|9.8|vBulletin|vBulletin|VulnCheck
CVE-2026-145051|2026-12-04|9.8|WWBN|AVideo|VulnCheck
CVE-2026-147579|2026-12-08|9.8|bytedance|AIO Sandbox|VulnCheck
CVE-2026-147791|2026-12-09|9.8|OpenL Tablets|OpenL Studio|VulnCheck
CVE-2026-147792|2026-12-09|9.8|OpenL Tablets|OpenL Studio|VulnCheck
CVE-2026-150649|2026-12-12|9.8|letta-ai|letta|VulnCheck
CVE-2026-151973|2026-12-14|9.8|net-snmp|net-snmp|VulnCheck
CVE-2026-154822|2026-12-17|9.8|minthcm|minthcm|VulnCheck
CVE-2026-154827|2026-12-17|9.8|monoscope-tech|monoscope|VulnCheck
CVE-2026-155815|2026-12-21|9.8|yzfly|mcp-python-interpreter|VulnCheck
CVE-2026-155912|2026-12-18|9.8|LinkPi|ENC1|VulnCheck
CVE-2026-156316|2026-12-20|9.8|floci-io|floci|VulnCheck
CVE-2026-157914|2026-12-22|9.8|lucee|Lucee|VulnCheck
CVE-2026-158243|2026-12-22|9.8|kalcaddle|kodbox|VulnCheck
20268 "cvss":
258 "cvssRationale":
19099 "cvssV2_0":
34516 "cvssV3_0":
225271 "cvssV3_1":
58180 "cvssV4_0":
2350 "cvssv3":
~~~

## Turn 10 (13:52:28 UTC)

**Bash**

~~~
cd /tmp/agents/r5-J-sangam-2; bin/sangam run - <<'EOF'
var keys = {}
flow l in lines("data/cve.jsonl") {
    if l.contains("\"datePublished\":\"2026-12") {
        for k in l.find_all(r#""cvss[^"]*":"#) { keys[k] += 1 }
    }
}
for k, n in keys.sorted() { print(n, k) }
EOF
ls out; wc -l out/*.txt
~~~

Result:

~~~
65 "cvssRationale":
1210 "cvssV2_0":
1391 "cvssV3_0":
15079 "cvssV3_1":
7743 "cvssV4_0":
1.txt
2.txt
3.txt
4.txt
5.txt
q1.sgm
q2.sgm
q3.sgm
q4.sgm
q5.sgm
  10 out/1.txt
  15 out/2.txt
  20 out/3.txt
  24 out/4.txt
  23 out/5.txt
  92 total
~~~

## Turn 11 (13:52:32 UTC)

**SubagentHandback**

~~~
{
 "message": "All five questions are done, computed only with Sangam and answered in order; answers are in /tmp/agents/r5-J-sangam-2/out/1.txt to 5.txt (10, 15, 20, 24 and 23 lines), with the programs beside them as q1.sgm to q5.sgm.\nEvery program I kept compiled and ran at the first try; I checked odd values as I went (missing assigners, malformed CWE numbers, duplicate KEV entries, unexpected CVSS key names) and found none that affect an answer.\nQ4: 126 of the 806 KEV records name no usable vendor, so they are in no group. Spellings such as \"netscaler\" and \"citrix netscaler\" stay separate, as the question's rule implies.\nQ5: the word test is literal, so a description that says \"unauthenticated\" in another sense would still count."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

# Run A-sangam-1

**Given to the agent**

Work only inside /tmp/agents/r2-A-sangam-1. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

Do the three data tasks in TASKS.md there by writing programs in Sangam, a new language you haven't seen. Everything known about it is in SKILL.md in the same folder. Run programs only as /tmp/agents/r2-A-sangam-1/bin/sangam, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed by a Sangam program, with its output saved where the task says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which tasks you finished, and anything you're unsure of.

## Turn 1 (12:02:23 UTC)

**Bash**

~~~
cd /tmp/agents/r2-A-sangam-1; cat TASKS.md SKILL.md; ls -laR . | head -50
~~~

Result:

~~~
1. data/nginx.log is a web server log. For each day, in date order, print `DAY REQUESTS ADDRESSES`: the day as the log writes it (17/May/2015), the number of requests and the number of different client addresses. Then print `busiest DAY HOUR COUNT` for the single hour of a single day with the most requests (HOUR as two digits). Save the output as out/1.txt.
2. data/openstack.log holds API requests that look like `"GET /v2/54fadb.../servers/detail HTTP/1.1" status: 200 len: 1893 time: 0.2477829`. Group them by method and path, after replacing every 32-digit hex id and every UUID (8-4-4-4-12 hex digits) in the path with `ID`. Print the 6 most frequent groups as `COUNT MEAN METHOD PATH`, where MEAN is the mean time with 3 decimals; ties by path. Then print `slowest TIME` with the longest time of any request, 3 decimals. Save the output as out/2.txt.
3. data/ssh2k.log is an sshd log. For each source address with at least 20 lines that contain "Failed password", print `ADDRESS COUNT FIRST LAST SECONDS`: the number of such lines, the time of the first and the last (HH:MM:SS), and the seconds between them. Most lines first. Save the output as out/3.txt.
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
        if t.starts_with("class 
[cut]
~~~

## Turn 2 (12:02:26 UTC)

**Bash**

~~~
cd /tmp/agents/r2-A-sangam-1; head -n 3 data/nginx.log; wc -l data/nginx.log data/openstack.log data/ssh2k.log; head -c 1500 data/openstack.log; echo; head -n 12 data/ssh2k.log
~~~

Result:

~~~
93.180.71.3 - - [17/May/2015:08:05:32 +0000] "GET /downloads/product_1 HTTP/1.1" 304 0 "-" "Debian APT-HTTP/1.3 (0.8.16~exp12ubuntu10.21)"
93.180.71.3 - - [17/May/2015:08:05:23 +0000] "GET /downloads/product_1 HTTP/1.1" 304 0 "-" "Debian APT-HTTP/1.3 (0.8.16~exp12ubuntu10.21)"
80.91.33.133 - - [17/May/2015:08:05:24 +0000] "GET /downloads/product_1 HTTP/1.1" 304 0 "-" "Debian APT-HTTP/1.3 (0.8.16~exp12ubuntu10.17)"
  51462 data/nginx.log
   1999 data/openstack.log
   1999 data/ssh2k.log
  55460 total
nova-api.log.1.2017-05-16_13:53:08 2017-05-16 00:00:00.008 25746 INFO nova.osapi_compute.wsgi.server [req-38101a0b-2096-447d-96ea-a692162415ae 113d3a99c3da401fbd62cc2caa5b96d2 54fadb412c4e40cdbaed9335e4c35a9e - - -] 10.11.10.1 "GET /v2/54fadb412c4e40cdbaed9335e4c35a9e/servers/detail HTTP/1.1" status: 200 len: 1893 time: 0.2477829
nova-api.log.1.2017-05-16_13:53:08 2017-05-16 00:00:00.272 25746 INFO nova.osapi_compute.wsgi.server [req-9bc36dd9-91c5-4314-898a-47625eb93b09 113d3a99c3da401fbd62cc2caa5b96d2 54fadb412c4e40cdbaed9335e4c35a9e - - -] 10.11.10.1 "GET /v2/54fadb412c4e40cdbaed9335e4c35a9e/servers/detail HTTP/1.1" status: 200 len: 1893 time: 0.2577181
nova-api.log.1.2017-05-16_13:53:08 2017-05-16 00:00:01.551 25746 INFO nova.osapi_compute.wsgi.server [req-55db2d8d-cdb7-4b4b-993b-429be84c0c3e 113d3a99c3da401fbd62cc2caa5b96d2 54fadb412c4e40cdbaed9335e4c35a9e - - -] 10.11.10.1 "GET /v2/54fadb412c4e40cdbaed9335e4c35a9e/servers/detail HTTP/1.1" status: 200 len: 1893 time: 0.2731631
nova-api.log.1.2017-05-16_13:53:08 2017-05-16 00:00:01.813 25746 INFO nova.osapi_compute.wsgi.server [req-2a3dc421-6604-42a7-9390-a18dc824d5d6 113d3a99c3da401fbd62cc2caa5b96d2 54fadb412c4e40cdbaed9335e4c35a9e - - -] 10.11.10.1 "GET /v2/54fadb412c4e40cdbaed9335e4c35a9e/servers/detail HTTP/1.1" status: 200 len: 1893 time: 0.2580249
nova-api.log.1.2017-05-16_13:53:08 2017-05-16 00:00:03.091 25746 INFO nova.osapi_compute.wsgi.server [req-939eb332-c1c1-4e67-99b8-8695f8f1980a 113d3a99c3da401fbd62cc2ca
Dec 10 06:55:46 LabSZ sshd[24200]: reverse mapping checking getaddrinfo for ns.marryaldkfaczcz.com [173.234.31.186] failed - POSSIBLE BREAK-IN ATTEMPT!
Dec 10 06:55:46 LabSZ sshd[24200]: Invalid user webmaster from 173.234.31.186
Dec 10 06:55:46 LabSZ sshd[24200]: input_userauth_request: invalid user webmaster [preauth]
Dec 10 06:55:46 LabSZ sshd[24200]: pam_unix(sshd:auth): check pass; user unknown
Dec 10 06:55:46 LabSZ sshd[24200]: pam_unix(sshd:auth): authentication failure; logname= uid=0 euid=0 tty=ssh ruser= rhost=173.234.31.186 
Dec 10 06:55:48 LabSZ sshd[24200]: Failed password for invalid user webmaster from 173.234.31.186 port 38926 ssh2
Dec 10 06:55:48 LabSZ sshd[24200]: Connection closed by 173.234.31.186 [preauth]
Dec 10 07:02:47 LabSZ sshd[24203]: Connection closed by 212.47.254.145 [preauth]
Dec 10 07:07:38 LabSZ sshd[24206]: Invalid user test9 from 52.80.34.196
Dec 10 07:07:38 LabSZ sshd[24206]: input_userauth_request: invalid user test9 [preauth]
Dec 10 07:07:38 LabSZ sshd[24206]: pam_unix(sshd:auth): check pass; user unknown
Dec 10 07:07:38 LabSZ sshd[24206]: pam_unix(sshd:auth): authentication failure; logname= uid=0 euid=0 tty=ssh ruser= rhost=ec2-52-80-34-196.cn-north-1.compute.amazonaws.com.cn
~~~

## Turn 3 (12:02:50 UTC)

**Bash**

~~~
cd /tmp/agents/r2-A-sangam-1
cat > 1.sgm <<'EOF'
struct Day { n: int, ips: {str: bool} }

// 17/May/2015 -> 20150517
fn order(d: str) -> int {
    let p = d.split("/")
    return p[2].int() * 10000 + ("JanFebMarAprMayJunJulAugSepOctNovDec".find(p[1]) / 3 + 1) * 100 + p[0].int()
}

fn main(log: str) reads log {
    var days: {str: Day} = {}
    var hours: {str: int} = {}
    flow r in scan(log, "{ip} {} [{day}:{hour}:{}") {
        days[r.day].n += 1
        days[r.day].ips[r.ip] |= true
        hours["{r.day} {r.hour}"] += 1
    }
    for d in days.keys().sorted(by: order(it)) { print("{d} {days[d].n} {days[d].ips.len()}") }
    let best = hours.keys().sorted(by: -hours[it], order(it.split(" ")[0]), it)[0]
    print("busiest {best} {hours[best]}")
}
EOF
cat > 2.sgm <<'EOF'
struct G { n: int, t: float }

fn is_hex(b: int) -> bool { return (b >= 48 && b <= 57) || (b >= 97 && b <= 102) || (b >= 65 && b <= 70) }

fn hex_run(s: str, at: int) -> int {
    var i = at
    while i < s.len() && is_hex(s.byte(i)) { i += 1 }
    return i - at
}

fn uuid_at(s: str, at: int) -> bool {
    var i = at
    for k, w in [8, 4, 4, 4, 12] {
        if hex_run(s, i) != w { return false }
        i += w
        if k < 4 {
            if i >= s.len() || s.byte(i) != 45 { return false }
            i += 1
        }
    }
    return true
}

fn normal(s: str) -> str {
    var out = ""
    var i = 0
    while i < s.len() {
        let run = hex_run(s, i)
        if uuid_at(s, i) {
            out += "ID"
            i += 36
        } else if run == 32 {
            out += "ID"
            i += 32
        } else {
            let step = max(run, 1)
            out += s[i..i + step]
            i += step
        }
    }
    return out
}

test "normal" {
    assert normal("/v2/54fadb412c4e40cdbaed9335e4c35a9e/servers/detail") == "/v2/ID/servers/detail"
    assert normal("/a/req38101a0b-2096-447d-96ea-a692162415ae.json") == "/a/reqID.json"
    assert normal("/x/54fadb412c4e40cdbaed9335e4c35a9e0") == "/x/54fadb412c4e40cdbaed9335e4c35a9e0"
}

fn main(log: str) reads log {
    var by: {str: G} = {}
    var slow = 0.0
    var all = 0
    flow r in scan(log, "{}\"{method} {path} HTTP/{}\" status: {} len: {} time: {time:float}") {
        let k = "{r.method} {normal(r.path)}"
        by[k].n += 1
        by[k].t += r.time
        slow max= r.time
        all += 1
    }
    for k in by.keys().sorted(by: -by[it].n, it.split(" ")[1], it).first(6) {
        print("{by[k].n} {by[k].t / float(by[k].n):.3} {k}")
    }
    print("slowest {slow:.3}")
    eprint("requests {all}, groups {by.len()}")
    for k, g in by { eprint("{g.n} {k}") }
}
EOF
cat > 3.sgm <<'EOF'
struct A { n: int, first: str, last: str }

fn secs(day: str, t: str) -> int {
    let p = t.split(":")
    return day.int() * 86400 + p[0].int() * 3600 + p[1].int() * 60 + p[2].int()
}

fn main(log: str) reads log {
    var by: {str: A} = {}
    var days: {str: int} = {}
    for line in lines(log) {
        if line.contains("Failed password") {
            let w = line.words()
            let from = line.split(" from ")
            let ip = from[from.len() - 1].words()[0]
            let stamp = "{w[1]} {w[2]}"
            if !by.has(ip) { by[ip] = A { n: 0, first: stamp, last: stamp } }
            by[ip].n += 1
            by[ip].last = stamp
            days["{w[0]} {w[1]}"] += 1
        }
    }
    for ip in by.keys().sorted(by: -by[it].n, it) {
        let a = by[ip]
        if a.n >= 20 {
            let f = a.first.split(" ")
            let l = a.last.split(" ")
            print("{ip} {a.n} {f[1]} {l[1]} {secs(l[0], l[1]) - secs(f[0], f[1])}")
        }
    }
    for d, n in days { eprint("{d}: {n} failed lines") }
    for ip, a in by { eprint("{ip} {a.n}") }
}
EOF
bin/sangam test 2.sgm
bin/sangam run 1.sgm data/nginx.log > out/1.txt; cat out/1.txt
bin/sangam run 2.sgm data/openstack.log > out/2.txt; cat out/2.txt
bin/sangam run 3.sgm data/ssh2k.log > out/3.txt; cat out/3.txt
~~~

Result:

~~~
1 passed, 0 failed
17/May/2015 1966 118
18/May/2015 2855 252
19/May/2015 2831 276
20/May/2015 2851 289
21/May/2015 2881 280
22/May/2015 2879 254
23/May/2015 2892 259
24/May/2015 2853 262
25/May/2015 2839 283
26/May/2015 2879 218
27/May/2015 2887 288
28/May/2015 2852 239
29/May/2015 2836 247
30/May/2015 2876 260
31/May/2015 2863 267
01/Jun/2015 2837 238
02/Jun/2015 2864 230
03/Jun/2015 2825 263
04/Jun/2015 896 101
busiest 30/May/2015 12 138
note: `scan` skipped 983 lines that didn't match; the first: data/openstack.log:7:1: doesn't match the pattern (at `nova-compute.log.1.2017-05-16_13:55:31 2017-05-16 00:00:04.5`)
requests 1017, groups 28
698 GET /v2/ID/servers/detail
43 POST /v2/ID/os-server-external-events
22 GET /openstack/2012-08-10/meta_data.json
22 GET /openstack/2013-10-17
44 GET /openstack/2013-10-17/vendor_data.json
22 DELETE /v2/ID/servers/ID
20 GET /openstack/2013-10-17/user_data
35 GET /openstack/2013-10-17/meta_data.json
21 POST /v2/ID/servers
21 GET /v2/ID/servers/ID
12 GET /latest/meta-data/
10 GET /latest/meta-data/block-device-mapping/
9 GET /latest/meta-data/block-device-mapping/ami
8 GET /latest/meta-data/block-device-mapping/root
7 GET /latest/meta-data/placement/
1 GET /v2/ID/servers/detail?all_tenants=True&changes-since=2017-05-16T05%3A54%3A58.530160%2B00%3A00
1 GET /v2/ID/servers/detail?all_tenants=True&changes-since=2017-05-16T05%3A55%3A11.521167%2B00%3A00&host=cp-1.slowvm1.tcloud-pg0.utah.cloudlab.us
1 GET /v2/ID/flavors/2
1 GET /v2/ID/images/ID
4 GET /latest/meta-data/placement/availability-zone
3 GET /latest/meta-data/local-ipv4
3 GET /latest/meta-data/reservation-id
2 GET /latest/meta-data/local-hostname
2 GET /latest/meta-data/security-groups
2 GET /latest/meta-data/ami-launch-index
1 GET /latest/meta-data/public-hostname
1 GET /latest/meta-data/hostname
1 GET /latest/meta-data/ami-id
698 0.264 GET /v2/ID/servers/detail
44 0.161 GET /openstack/2013-10-17/vendor_data.json
43 0.097 POST /v2/ID/os-server-external-events
35 0.139 GET /openstack/2013-10-17/meta_data.json
22 0.235 GET /openstack/2012-08-10/meta_data.json
22 0.103 GET /openstack/2013-10-17
slowest 0.712
Dec 10: 520 failed lines
173.234.31.186 2
52.80.34.196 5
202.100.179.208 2
5.36.59.76 2
112.95.230.3 26
123.235.32.19 7
183.136.162.51 2
191.210.223.172 1
195.154.37.122 2
103.207.39.165 1
175.102.13.6 1
5.188.10.180 18
103.207.39.212 3
106.5.5.195 2
185.190.58.151 17
103.99.0.122 46
187.141.143.180 80
103.207.39.16 3
104.192.3.34 2
60.2.12.12 5
119.4.203.64 6
183.62.140.253 286
88.147.143.242 1
183.62.140.253 286 10:54:29 11:04:43 614
187.141.143.180 80 09:12:48 09:20:02 434
103.99.0.122 46 09:11:21 11:04:45 6804
112.95.230.3 26 07:27:52 07:28:51 59
~~~

## Turn 4 (12:02:57 UTC)

**Bash**

~~~
cd /tmp/agents/r2-A-sangam-1
bin/sangam run - <<'EOF'
fn main() reads "data/openstack.log", "data/ssh2k.log", "data/nginx.log" {
    var a = 0; var b = 0; var c = 0
    for l in lines("data/openstack.log") {
        if l.contains(" HTTP/1") { a += 1 }
        if l.contains("time: ") && l.contains("status: ") { b += 1 }
    }
    print(a, b)
    for l in lines("data/ssh2k.log") { if l.contains("Failed password") && l.contains("repeated") { print(l) } }
    var hours: {str: int} = {}
    for l in lines("data/nginx.log") { c += 1; hours[l.split("[")[1].first(14)] += 1 }
    print(c)
    for h in hours.keys().sorted(by: -hours[it]).first(3) { print(h, hours[h]) }
}
EOF
ls -l out; tail -c 200 data/nginx.log
~~~

Result:

~~~
1017 1017
Dec 10 07:13:56 LabSZ sshd[24227]: message repeated 5 times: [ Failed password for root from 5.36.59.76 port 42393 ssh2]
Dec 10 08:39:59 LabSZ sshd[24408]: message repeated 5 times: [ Failed password for root from 106.5.5.195 port 50719 ssh2]
51462
30/May/2015:12 138
28/May/2015:09 136
23/May/2015:14 135
total 12
-rw-r--r-- 1 root root 425 Dec 28 12:02 1.txt
-rw-r--r-- 1 root root 284 Dec 28 12:02 2.txt
-rw-r--r-- 1 root root 158 Dec 28 12:02 3.txt
t_2 HTTP/1.1" 304 0 "-" "Debian APT-HTTP/1.3 (0.9.7.9)"
79.136.114.202 - - [04/Jun/2015:07:06:35 +0000] "GET /downloads/product_1 HTTP/1.1" 404 334 "-" "Debian APT-HTTP/1.3 (0.8.16~exp12ubuntu10.22)"
~~~

## Turn 5 (12:03:05 UTC)

**SubagentHandback**

~~~
{
 "message": "All three tasks are finished with Sangam programs only (1.sgm, 2.sgm, 3.sgm in /tmp/agents/r2-A-sangam-1); output is in out/1.txt, out/2.txt and out/3.txt. All three ran without a compile error on the first try.\nChecks, also in Sangam: all 51,462 nginx lines were counted; all 1,017 OpenStack request lines matched, and the other 983 lines are not requests; the busiest hour (30/May/2015 12, 138 requests) has no tie.\nTask 2 choice: query strings stay part of the path. Only two requests have one, both `servers/detail?...`; dropping them would make the top group 700, not 698.\nTask 3 choice: \"message repeated 5 times: [ Failed password ...\" counts as one line, as the task says. It affects only two addresses, both far below 20 either way."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

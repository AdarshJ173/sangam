---
name: sangam
description: Answer questions about large local data files by writing a small Sangam program and running it at once - count, group, filter, join, sort or convert logs, JSON lines, JSON, CSV and text, from megabytes to many gigabytes. Use when a file is too big for Python, awk or jq to be quick, when the same file will be asked several questions, or when the user mentions Sangam or a .sgm file. Needs the `sangam` command (Linux on x86-64).
---

# Sangam

A statically typed language for programs you write once and run at once. It looks like Rust and Python,
compiles in about a millisecond, and uses every core for a `flow` loop.

Take Python instead when the files are small (tens of megabytes) or the job needs a library or a parser for some
language: there you won't notice the speed. **Ask everything you know you want in one program**: one pass over
the file can fill any number of maps. For a later question on the same file just write the next program.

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
// JSON lines: several questions in one pass, which costs one read of the file.
struct User { id: int }
struct Event { ts: str, level: str, service: str, user: User, ms: float, error: str = "" }   // other keys are ignored
struct Stat { n: int, errors: int, worst: float, ms: [float], users: {int: bool} }

fn main(log: str) reads log {
    var by: {str: Stat} = {}
    var causes: {str: int} = {}
    var hours: {str: int} = {}
    flow e in json(log, Event) {
        by[e.service].n += 1                      // a missing key starts at zero, empty or its default
        by[e.service].worst max= e.ms
        by[e.service].ms.push(e.ms)
        by[e.service].users[e.user.id] |= true    // {K: bool} is the set
        hours[e.ts[..13]] += 1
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
    for c in causes.keys().sorted(by: -causes[it], it).first(10) { print("{causes[c]} {c}") }
    for h in hours.keys().sorted() { print("{h} {hours[h]}") }
}
```

## A JSON document, or keys you can't name

<!-- examples/package_json.sgm -->
```rust
// A whole JSON document: one object or an array, indented or not. `{str: str}` holds keys you can't name.
struct Package { name: str, dependencies: {str: str} = {}, dev_dependencies: {str: str} = {} }

fn main(path: str) reads path {
    for p in json(path, Package) {                // one record here; an array gives one for each element
        print("{p.name}: {p.dependencies.len()} dependencies")
        for name in p.dependencies.keys().sorted() {
            let v = p.dependencies[name]
            if !v.starts_with("^") and !v.starts_with("~") { print("pinned {name} {v}") }
        }
    }
    let r = from_json(r#"{"name": "inline", "dependencies": {"left-pad": "1.3.0"}}"#, Package)   // from text
    print(r.name, r.dependencies["left-pad"])
}
```

## Patterns and times

<!-- examples/log_dates.sgm -->
```rust
// Patterns and times. `r"..."` keeps backslashes, and `r#"..."#` may hold quotes too. `captures` gives [whole, group 1, ...], or [] without a match.
struct Seen { n: int, first: int = int_max, last: int = 0 }

fn main(log: str) reads log {
    var by: {str: Seen} = {}
    var kinds: {str: int} = {}
    flow line in lines(log) {
        let m = line.captures(r#"^(\S+) .*\[([^\]]+)\] "(\w+) (\S+)"#)
        if m.len() == 0 { continue }
        let t = time(m[2])                        // seconds since 1970; knows ISO, log and mail formats
        let key = "{format_time(t, "%Y-%m-%d")} {m[1]}"
        by[key].n += 1
        by[key].first min= t
        by[key].last max= t
        kinds["{m[3]} {m[4].replace_all(r"\d+", "N")}"] += 1
    }
    for k in by.keys().sorted() { print("{k}: {by[k].n} requests in {by[k].last - by[k].first} s") }
    for k in kinds.keys().sorted(by: -kinds[it], it) { print("{kinds[k]:>4}  {k}") }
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
        if t.starts_with("def ") {
            if line.starts_with("def ") { class = "(module)" }
            let open = t.find("(")                // -1 when it isn't there
            let args = t[open + 1..t.find(")")].split(",")
            defs[class].push(Def { name: t[4..open], line: i + 1, args: args.len() })
        }
    }
    for c, ds in defs {                           // maps keep insertion order
        for d in ds { print("{c}.{d.name} line {d.line}, {d.args} args") }
    }
}
```

## Two inputs

<!-- examples/join_files.sgm -->
```rust
// Two inputs: build a map from the first, look things up in it while reading the second.
struct User { id: int }
struct Event { user: User, ms: float }

fn main(names: str, log: str) reads names, log {
    var name: {int: str} = {}
    for line in lines(names) {
        let kv = line.split("=")
        if kv.len() == 2 { name[kv[0].int()] = kv[1].trim() }
    }
    var ms: {str: float} = {}
    flow e in json(log, Event) { ms[name.get(e.user.id, "unknown")] += e.ms }
    for n in ms.keys().sorted(by: -ms[it]) { print("{n} {ms[n]:.1}") }
}
```

## Write a file

<!-- examples/convert.sgm -->
```rust
// Read JSON lines and write a CSV. `writes` declares the output, as `reads` does the input.
struct User { id: int }
struct Event { ts: str, level: str, user: User, ms: float }

fn main(log: str, out: str) reads log writes out {
    var rows = ["hour,user,ms"]
    flow e in json(log, Event) {
        if e.level != "info" { rows.push("{e.ts[11..13]},{e.user.id},{e.ms}") }
    }
    write(out, rows.join("\n") + "\n")
    print("{rows.len() - 1} rows")
}
```

## Functions and tests

<!-- examples/tests.sgm -->
```rust
// `sangam test tests.sgm` runs these.
fn slug(s: str) -> str {
    return s.trim().lower().replace(" ", "-")
}
fn clamp(x: int, lo: int, hi: int) -> int { return max(lo, min(x, hi)) }
fn add_all(mut xs: [int], by: int) {              // `mut` in the signature and at the call
    for i in 0..xs.len() { xs[i] += by }
}

test "helpers" {
    assert slug("  Hello World ") == "hello-world"
    assert clamp(12, 0, 10) == 10
    var xs = [1, 2, 3]
    add_all(mut xs, 10)
    assert xs == [11, 12, 13]
    assert [x * 2 for x in xs if x > 11] == [24, 26]
    assert "7x".int_or(-1) == -1
    let size = if xs.sum() > 30 { "big" } else { "small" }
    assert size == "big"
}
```

## `flow` or `for`

`flow` runs its body on all cores. Inside it, a variable from outside can only be **merged into**: `+=`,
`-=`, `max=`, `min=`, `|=`, `&=`, `.push(x)`, the same through `m[key]`, `m[key].field` or `xs[i]`, and
`out[i] = x` where `i` is the loop's own index. It can't read that variable, `print`, or `break`, and it
has no line numbers. When a step needs an earlier one, use `for`. Every loop above works with either word.

## Everything built in

- Types: `int` (64-bit), `float`, `bool`, `str`, `[T]`, `{K: V}`, `struct`. No null, tuples, sets,
  closures, classes, `match` or imports.
- `let` is fixed, `var` can change. An empty literal needs its type: `var xs: [int] = []`. One statement a
  line, or `;` between them.
- `int` and `float` never mix: `float(n) / 2.0`. `int / int` drops the fraction. `int(x)`, `float(x)` and
  `str(x)` convert.
- `&& || !` or `and or not`. Strings compare by bytes with `<` and `==`.
- Strings use double quotes. `"{expr}"` inserts a value, `"{x:.2}"` gives two decimals, `"{n:>6}"` and
  `"{s:<20}"` pad, `"\{"` is a plain brace.
  `r"C:\new"` and `r#"{"a": 1}"#` are raw: no escapes, no `{expr}`, any number of lines.
- `if`, `else if`, `else`, also as a value: `let t = if a > b { "x" } else { "y" }`. `for`, `while`,
  `loop`, `break`, `continue`. Ranges `0..n` and `1..=n`. Comprehensions `[f(x) for x in xs if c]`.
- str: `len contains starts_with ends_with find split lines words trim lower upper replace repeat byte
  first(n) last(n) int float int_or float_or`, pieces `s[2..5]`. `find` gives -1 when absent. Positions are
  bytes; `s.byte(i)` is a number (`"a"` is 97) and `s[i..i + 1]` is one character. A piece outside the
  string stops the program.
- str, patterns: `s.matches(r"^\d+$")`, `s.captures(r"(\w+)=(\d+)")` is `[whole, group 1, ...]` or `[]`,
  `s.find_all(p)`, `s.replace_all(p, "$2-$1")`, `s.split_all(p)`. `split`, `replace` and `find` take plain text.
- times: `time(s)` reads ISO, web log, mail and syslog times as seconds, `time(s, "%d.%m.%Y")` others;
  `time_ms`, `format_time(t, "%Y-%m")`, `now()`.
- array: `len push pop first(n) last(n) contains index_of join sum max min sort sorted reverse clear
  remove(i)`, pieces `xs[1..]`. Sort by keys with `it`: `xs.sort(by: -it.n, it.name)`. `x in xs` works.
- map: `len has get(key, default) keys values remove clear`, `for k, v in m`, `m[k] += 1`. Reading a
  missing `m[k]` stops the program: use `get` or `has`. Outside a `flow`, `m[k].n` of a missing key is the default. Maps keep insertion order.
- Files: `lines(path)`, `json(path, Struct)`, `csv(path, Struct)`, `scan(path, "pattern")`, `read(path)`,
  `files(pattern)`, `write(path, text)`, `append(path, text)`. Loop over the first four;
  `[r.x for r in json(path, R)]` makes an array. A path may hold `*` and `**`, not
  `[ab]`; it may end in `.gz`; `-` is standard input.
- `json` reads objects one after another, or an array of them, indented or not. A field may be a struct, an
  array or a map. A key that may be absent or null needs a default, and takes it. `from_json(text, T)` reads a string.
- A field has the key's or column's exact name, capitals too, with `_` for spaces and signs:
  `dev-dependencies` is `dev_dependencies`, `userId` is `userId`, `order id` is `order_id`.
- `csv`: an empty cell needs a default, as in `age: float = -1.0`. The separator may be `,`, `;` or a tab.
- `json(path, R, skip: true)` and `csv(path, R, skip: true)` pass over records that don't fit.
- `main` names what it touches: `reads log`, `reads dir`, `reads "a.txt", "b.txt"`, `writes out`. Only
  `main` does. Its parameters are `int`, `float`, `bool` or `str`.
- Functions: `print eprint len abs min max sqrt floor ceil round exp ln log2 log10 sin cos tan atan2 pow
  hash to_json fail`. `print(a, b)` puts a space between values.
- `struct P { x: int, y: float = 0.0 }`, made with `P { x: 1 }`. Assigning or passing copies. A
  parameter is changed only with `mut`, written at both ends: `fn f(mut xs: [int])`, `f(mut xs)`.

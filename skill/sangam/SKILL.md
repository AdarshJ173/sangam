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
sangam look app.jsonl                      # one to two seconds for each GB
sangam look app.jsonl user                 # one field of nested JSON, with all that is in it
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
for r in failed { print(r.time[12..17], r.ip, r.method, r.path) }        # `push` keeps the order of the file
```

## The last or best record for each key

<!-- examples/last_state.sgm -->
```rust
# The last or the best record for each key.
var last = {}
flow e in json("data/app.jsonl", {ts, level, service, user: {id: int}, ms: float}) {
    last[e.user.id] = e                           # the last one in the file stays, in a `flow` too
}
for id, e in last.sorted().first(3) { print(id, e.service, e.level, e.ts) }
var slowest = {}
flow e in json("data/app.jsonl", {service, ms: float, ts}) {
    if e.ms > slowest[e.service].ms { slowest[e.service] = e }           # `<` for the smallest; the first of a group always goes in
}
for s, e in slowest.sorted(by: -it.ms) { print(s, e.ms, e.ts) }
```

## Entries of several lines

<!-- examples/crashes.sgm -->
```rust
# Entries of several lines (stack traces, `git log`, mail): `blocks` gives each as one text. Say what an entry's
# first line starts with: a plain text such as "commit ", or a pattern.
var top = {}
flow entry in blocks("data/crashes.log", r"\d{4}-\d\d-\d\d ") {
    if !entry.contains(" ERROR ") { continue }
    let kind = entry.captures(r": (\w+): ")[1]
    let at = entry.captures(r'File "([^"]+)", line (\d+)')
    top["{kind} at {at[1]}:{at[2]}"] += 1
}
for where, n in top.most_common(10) { print("{n:>5}  {where}") }
```

## Search a source tree

<!-- examples/search_source.sgm -->
```rust
# Search a whole tree. `files(pattern)` lists files in name order; `**` goes into directories, `*` stays in one.
var hits = {}
flow path in files("data/**/*.{py,rs}") {
    for i, line in lines(path) {                  # `i` starts at 0 in each file
        if line.contains("TODO") { hits[path].push("{i + 1}: {line.trim().first(60)}") }
    }
}
for p, found in hits { for f in found { print("{p}:{f}") } }
for p, found in hits { print("{found.len():>5}  {p}") }                  # width 5, to the right; `{p:<30}` pads on the right
```

## Parse text by hand

<!-- examples/parse_text.sgm -->
```rust
# Hand-written parsing: remember where you are in `var`s and use an ordinary `for`.
var class = "(module)"
var defs = {}
for i, line in lines("data/shop.py") {
    let t = line.trim()
    if t.starts_with("class ") { class = t.replace("class ", "").replace(":", "") }
    if t.starts_with("def ") {
        if line.starts_with("def ") { class = "(module)" }
        let open = t.find("(")                    # -1 when it isn't there
        let args = t[open + 1..t.find(")")].split(",")
        defs[class].push({name: t[4..open], line: i + 1, args: args.len()})
    }
}
for c, ds in defs {                               # maps keep insertion order
    for d in ds { print("{c}.{d.name} line {d.line}, {d.args} args") }
}
```

## Two inputs

<!-- examples/join_files.sgm -->
```rust
# Two inputs: build a map from the first, look things up in it while reading the second.
var name = {}
for line in lines("data/names.txt") {
    let kv = line.split("=")
    if kv.len() == 2 { name[kv[0].int()] = kv[1].trim() }
}
var ms = {}
flow e in json("data/app.jsonl", {user: {id: int}, ms: float}) { ms[name.get(e.user.id, "unknown")] += e.ms }
for n, t in ms.top(100) { print("{n} {t:.1}") }
```

## Write a file

<!-- examples/convert.sgm -->
```rust
# Read JSON lines and write a CSV.
var rows = ["hour,user,ms"]
flow e in json("data/app.jsonl", {ts, level, user: {id: int}, ms: float}) {
    if e.level != "info" { rows.push("{e.ts[11..13]},{e.user.id},{e.ms}") }
}
write("/tmp/sangam-skill.csv", rows.join("\n") + "\n")
print(rows.len() - 1, "rows")
```

## Functions and tests

<!-- examples/tests.sgm -->
```rust
# `sangam test tests.sgm` runs these.
fn slug(s: str) -> str {
    return s.trim().lower().replace(" ", "-")
}
fn clamp(x: int, lo: int, hi: int) -> int { return max(lo, min(x, hi)) }
fn add_all(mut xs: [int], by: int) {              # `mut` in the signature and at the call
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
`-=`, `max=`, `min=`, `|=`, `&=`, `.push(x)`, `.add(x)`, the same through `m[key]`, `m[key].field` or `xs[i]`,
`last[key] max= r.date` on text as well as numbers (empty text is skipped), `m[key] = x` (the last one in the file stays), `if x.f > m[key].f { m[key] = x }` (the best one stays), and `out[i] = x` where `i` is the loop's own index. It can't read
that variable, `print`, or `break`, and it has no line numbers over one file. When a step needs an earlier one,
use `for`. Every `flow` above works with `for` too.

## Everything built in

- Types: `int` (64-bit), `float`, `bool`, `str`, `[T]`, `{K: V}`, `struct`. No null, tuples, closures, classes,
  `match` or imports. Map keys are `int`, `float`, `str` or `bool`. A set is a map to `true`: `seen.add(x)`, `x in seen`, `seen.len()`.
- `let` is fixed, `var` can change, and both come before the first use: `n = 0` alone is an error. `var by = {}`
  and `var xs = []` get their type from what goes in: `by[k] += 1`, `by[k].n += 1`, `by[a][b] += x`,
  `by[k].push(x)`, `xs.push({name: k, n: 3})`. One statement a line, or `;` between them.
- A record in a loop's `{name, n: int, ok = false, note = ""}`: a bare name is `str`, a default gives the type.
- Numbers work as in Python: `7 / 2` is `3.5`, an `int` becomes a `float` beside one, and a `var total = 0` that
  floats are added to is a float. `a // b` is Python's whole division:
  `xs[xs.len() // 2]`, `hist[int(ms) // 50 * 50]`. `x ** 2` is a power,
  and `-7 % 3` is `2`. After a value `//` always divides; comments start with `#`. `int(x)`, `float(x)`, `str(x)` and `round(x, 2)` convert; `round(x)` is an int.
- `&& || !` or `and or not`, `x in xs`, `x not in xs`. `if name { .. }` asks whether text, an array or a map isn't
  empty. A field that no `min=` or `max=` has reached prints as `null` and stops the program when it is used (so does one whose largest value is `-inf`):
  `s.get("fastest", 0)`. Strings compare by bytes with `<` and `==`.
- Much of Python's spelling works too: `xs[:3]`, `xs[-1]`, `s[:-1]`, `a if c else b`, `{k: v for k, v in m}`, `sorted(xs, key=lambda r: -r.n)`,
  `enumerate(xs)`, `len(xs)`, `f"{x}"`, `s.strip()`, `", ".join(xs)`, `xs.append(x)`. Blocks still need braces.
- Strings use double quotes. `"{expr}"` inserts a value, `"{x:.2}"` gives two decimals, `"{n:>6}"` and
  `"{s:<20}"` pad, `"\{"` is a plain brace.
  `r"C:\new"` and `r#"{"a": 1}"#` are raw: no escapes, no `{expr}`, any number of lines.
- `if`, `else if`, `else`, also as a value: `let t = if a > b { "x" } else { "y" }`. `for`, `while`,
  `loop`, `break`, `continue`. Ranges `0..n` and `1..=n`. Comprehensions `[f(x) for x in xs if c]`.
- str: `len contains starts_with ends_with find rfind split lines words trim lower upper title replace repeat count
  first(n) last(n) int float int_or float_or isdigit isalpha isupper byte`, `split(sep, n)` with at most `n` cuts,
  `strip("x")`, `lstrip`, `rstrip`. `find` gives -1 when absent. `s.len()` and positions count characters, `s.byte_len()` bytes: `s[2:5]` is a piece, cut short at the
  string's end, `s[0]` and `s[-1]` are one character, and `s.byte(i)`, counted in bytes, is a number (`"a"` is 97).
- str, patterns: `s.matches(r"^\d+$")`, `s.captures(r"(\w+)=(\d+)")` is `[whole, group 1, ...]` or `[]`,
  `s.find_all(p)`, `s.replace_all(p, "$2-$1")`, `s.split_all(p)`. `split`, `replace` and `find` take plain text.
- times: `time(s)` reads ISO, web log, mail, git and `date` times as seconds (a syslog time has no year: `time("2026 " + s, "%Y %b %d %H:%M:%S")`), `time(s, "%d.%m.%Y")` others;
  `time_ms`, `format_time(t, "%Y-%m")`, `now()`.
- array: `len push pop first(n) last(n) contains index_of join sum max min sort sorted reverse clear
  remove(i)`, pieces `xs[1..]`. Sort by keys with `it`: `xs.sort(by: -it.n, it.name)`. `x in xs` works.
- map: `len has get(key, default) keys values remove clear add`, `for k, v in m`, `m[k] += 1`. To loop in order:
  `m.sorted()` by key, `m.top(n)` biggest values first and ties by key, `m.sorted(by: -it.n, key).first(10)` where
  `it` is the value. Reading a missing `m[k]` stops the program: use `get` or `has`. Outside a `flow`, `m[k].n` of a
  missing key is the default. Maps keep insertion order.
- Files: `lines(path)`, `json(path, {fields})`, `csv(path, {fields})` (a struct's name works too), `scan(path, "pattern")`, `blocks(path, "start")`, `read(path)`,
  `files(pattern)`, `write(path, text)`, `append(path, text)`. Loop over the first five;
  `[r.x for r in json(path, R)]` makes an array. A path may hold `*`, `**`,
  `?`, `[a-z]` and `{c,h}`; names that start with a dot are left out, and a note says how many, unless you say `files(pattern, hidden: true)`; it may end in `.gz` (over
  128 MB of text goes into a temporary file first); `-` is standard input. JSON values that no field asks for are passed over without being checked.
- `json` reads objects one after another, or an array of them, indented or not. A field may be a struct, an
  array or a map. A key that may be absent or null needs a default, and takes it: `user: {name, city = "?"} = {}` for a record, whose own fields may have defaults too. `from_json(text, T)` reads a string.
- A field has the key's or column's exact name, capitals too, with `_` for spaces and signs:
  `dev-dependencies` is `dev_dependencies`, `userId` is `userId`, `order id` is `order_id`, `Date/Time` is `Date_Time`, `Growth (%)` is `Growth`, `2nd` is `_2nd`. The very name comes first when both are there.
- When no record has a field that has a default, a note on standard error says so: check its spelling.
- `csv`: an empty cell needs a default, as in `age: float = -1.0`. The separator may be `,`, `;` or a tab.
- `json(path, {a, b}, skip: true)` and `csv` with the same pass over records that don't fit.
- Only a program that takes arguments needs `main`, which names what it touches: `reads log`, `reads "a.txt", "b.txt"`,
  `writes out`. Its parameters are `int`, `float`, `bool` or `str`. Without `main` a program may read anything, and write
  where its text says: `write("out/{region}.csv", text)` allows any `out/*.csv`.
- Functions: `print eprint len abs min max sqrt floor ceil round exp ln log2 log10 sin cos tan atan2 pow
  hash to_json fail`. `json_parts(text)` gives any JSON object's fields, or an array's elements, as JSON text by name. `print(a, b)` puts a space between values.
- `struct P { x: int, y: float = 0.0 }`, made with `P { x: 1 }`. Assigning, passing or putting into a list copies,
  so `var g = groups[k]` and then `g.push(x)` is an error: write `groups[k].push(x)`, or `groups[k].copy()` for a copy on purpose. A
  parameter is changed only with `mut`, written at both ends: `fn f(mut xs: [int])`, `f(mut xs)`.

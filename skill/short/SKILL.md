---
name: sangam
description: Answer questions about large local data files by writing a small Sangam program and running it at once - count, group, filter, join, sort or convert logs, JSON lines, JSON, CSV and text, from megabytes to many gigabytes. Use when a file is too big for Python, awk or jq to be quick, when the same file will be asked several questions, or when the user mentions Sangam or a .sgm file. Needs the `sangam` command (Linux on x86-64).
---

# Sangam

Write the Python you would write, indentation and all. It compiles in a millisecond. What differs:

1. **Files are read by `json`, `csv`, `lines`, `scan` and `blocks`**, which name the fields they need. There is no `open` and no `json.loads`.
2. **`flow` is a `for` on all cores.** Use it for the big file. Inside, variables from outside can only be added to: `+=`,
   `max=`, `min=` (numbers or text), `append`, `add`, `|=`, all of them through `m[key].field` too, `last[k] = r` and
   `if r.ms > best[k].ms: best[k] = r` (the first of a group always goes in). No reading them, no `print`, no `break`.
3. **`by = {}` gets its type from what goes in**: `by[k] += 1`, `by[k].n += 1`, `by[k].append(x)`, `by[k].add(x)`, `by[a][b] += 1`,
   `by[a, b] += 1`. A missing key or field starts at zero or empty; one that no
   `min=` or `max=` reached stops the program when read: `s.get("fastest", 0)`.
4. **`b = a` copies** arrays, maps and records, and so does `g = groups[k]`. Changing the copy is an error unless you wrote `a.copy()`:
   write `groups[k].append(x)`. A function changes its argument only with `mut` at both ends: `def f(mut xs: [int])`, `f(mut xs)`.
5. No classes, no `None`, no modules but `re` and `math`, no `lambda` outside `key=`.

```sh
sangam look app.jsonl            # start here: reads the whole file, shows fields, types, gaps, values and the loop to use
sangam run - <<'EOF'
by = {}
flow r in json("app.jsonl", {service, level, ms: float, user: {id: int}, error = ""}):
    by[r.service].n += 1
    by[r.service].ms.append(r.ms)
    by[r.service].users.add(r.user.id)
    if r.level == "error":
        by[r.service].errors += 1
for name, s in sorted(by.items(), key=lambda kv: -kv[1].n)[:10]:
    ms = sorted(s.ms)
    median = (ms[len(ms) // 2] + ms[(len(ms) - 1) // 2]) / 2
    print(f"{name}: {s.n:,} events, {s.errors / s.n:.1%} errors, median {median:.1f}, {len(s.users)} users")
EOF
```

**Ask everything you want to know in one program**: one pass fills any number of maps. For the next question write the next
program; there is nothing to load, and what one read is kept on disk for the others.

## Reading files

```python
flow r in json(path, {name, n: int, score = 0.0, tags: [str] = [], user: {id: int} = {}, sizes: {str: int} = {}}): ..
flow r in csv(path, {region, qty: int, price: float = 0.0}): ..
flow line in lines(path): ..                        # `m = re.search(r"^(\S+) .*? (\d{3})$", line)`, `if m: codes[m[2]] += 1`
flow r in scan(path, "{ip} - {} [{time}] \"{method} {path} {}\" {status:int} {}"): ..    # a web log; `{}` skips a piece
flow c in blocks(path, "commit "): ..               # entries of several lines, as one text each; a pattern works too: r"\d{4}-\d\d-"
for i, line in lines(path): ..                      # in order, with a line number; for what depends on earlier lines
flow p in files("src/**/*.{c,h}"): ..               # and inside it `for i, line in lines(p): ..`
```

- A bare name is `str`. A field that may be missing, null or empty needs a default, which also gives the type.
- A column `order id`, `dev-deps`, `Date/Time`, `Growth (%)` or `2nd` is `order_id`, `dev_deps`, `Date_Time`, `Growth`, `_2nd`. Keys keep their capitals.
- `path` may hold `*`, `**` and `{a,b}` (names that start with a dot are left out, with a note; `files(p, hidden=True)` gives them too), may end in `.gz`, and `-` is standard input. JSON may be lines, one array or one document.
- `, skip: true` after the fields passes over records that don't fit. `json_parts(text)` gives a JSON object's fields as text by name.
- `write("out/{region}.csv", text)`, `append(..)`, `read(path)`.

## Small differences from Python

- `"{x}"` inserts values in every string, with or without the `f`; a plain brace is `\{`.
- A match is the array `[whole, group 1, ..]`, so `m[1]` or `m.group(1)`, and `[]` if there is none. Patterns have no look-ahead, look-behind or back references.
- Times: `time(s)` turns ISO, web log, mail, git and `date` times into seconds; a syslog time has no year, so `time("2026 " + s, "%Y %b %d %H:%M:%S")`; `time(s, "%d.%m.%Y")` others; `format_time(t, "%Y-%m-%d %H:%M")`.
- Reading a missing `m[k]` stops the program; `m.get(k, 0)`, `k in m`. `m.top(10)` is `most_common(10)` with ties by key; `m.sorted()` goes by key.
- Sets are maps to `true`: `sorted(a & b)`, `a | b`, `a - b`, `len(a)`. Arrays and maps print as JSON.
- `#` starts a comment; `//` divides, as in Python. `None` and `try` don't exist: give fields and variables a start value.
- `s.byte_len()` is the size in bytes. `len(s)` counts characters, as in Python.
- `b = a` copies a list, map or record. Changing `b` or `a` after that is an error, since Python would change both: write
  `groups[k].append(x)`, or `b = a.copy()` for a copy on purpose. What is put into a list or map (`rows.append(cur)`, `{"x": a}`) is copied
  as it is then: changing `cur` afterwards doesn't change `rows`.
- Parameters need types: `def f(a: int, b: [str], c: {str: float}) -> (int, str):`. `def main(path: str, top: int = 10) reads path:` takes
  arguments: `sangam run job.sgm app.jsonl --top 5`.
- `{ .. }` around a block works in place of `:` and indentation. Errors name the line and usually the fix; `sangam fix job.sgm` applies it.

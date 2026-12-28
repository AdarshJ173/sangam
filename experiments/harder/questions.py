"""The twenty questions of README.md, each as a Sangam program and as SQL for a table `t`."""

MARKS = (1, 2, 5, 10)

# DuckDB's types for the parts of `deps` that the questions use.
DEPS = "STRUCT(name VARCHAR, kind VARCHAR, package VARCHAR)[]"

# A renamed dependency has the package's own name in `package`.
PCT = "fn pct(xs: [int], p: int) -> int { return xs[int((xs.len() * p + 99) / 100) - 1] }\n"
UTC = "strftime(pubtime at time zone 'UTC', '%Y')"
D = "deps: [{name, kind = \"\", package = \"\"}] = []"


def crates(f):
    j = lambda fields: f'flow r in json("{f}", {{{fields}}})'
    return [
        ("different packages by year", f'''
var by = {{}}
{j("name, pubtime")} {{ by[r.pubtime.first(4)].add(r.name) }}
for y, s in by.sorted() {{ print(y, s.len()) }}
''', f"select {UTC} y, count(distinct name) from t group by 1 order by 1"),

        ("most different dependents", f'''
var by = {{}}
{j("name, " + D)} {{
    for d in r.deps {{
        let p = if d.package {{ d.package }} else {{ d.name }}
        if d.kind != "dev" and p != r.name {{ by[p].add(r.name) }}
    }}
}}
for p, s in by.sorted(by: -it.len(), key).first(10) {{ print(p, s.len()) }}
''', """select coalesce(d.package, d.name) p, count(distinct name) n from (select name, unnest(deps) d from t)
where d.kind is distinct from 'dev' and coalesce(d.package, d.name) <> name group by 1 order by n desc, p limit 10"""),

        ("percentiles of versions", PCT + f'''
var n = {{}}
{j("name")} {{ n[r.name] += 1 }}
let xs = n.values().sorted()
print(pct(xs, 50), pct(xs, 90), pct(xs, 99))
''', "select quantile_disc(n, 0.5), quantile_disc(n, 0.9), quantile_disc(n, 0.99) from (select count(*) n from t group by name)"),

        ("percentiles of dependencies by year", PCT + f'''
var by = {{}}
{j("pubtime, " + D)} {{ by[r.pubtime.first(4)].push(r.deps.len()) }}
for y, v in by.sorted() {{
    let xs = v.sorted()
    print(y, pct(xs, 50), pct(xs, 90))
}}
''', f"select {UTC} y, quantile_disc(len(deps), 0.5), quantile_disc(len(deps), 0.9) from t group by 1 order by 1"),

        ("yanked and still needed", f'''
var live = {{}}
var all = {{}}
var by = {{}}
{j("name, yanked: bool, " + D)} {{
    all.add(r.name)
    if !r.yanked {{ live.add(r.name) }}
    for d in r.deps {{
        let p = if d.package {{ d.package }} else {{ d.name }}
        if p != r.name {{ by[p].add(r.name) }}
    }}
}}
var out = {{}}
for p in all.keys() {{ if p not in live and p in by {{ out[p] = by[p].len() }} }}
for p, n in out.top(10) {{ print(p, n) }}
''', """with y as (select name from t group by name having bool_and(yanked)),
d as (select distinct name, coalesce(d.package, d.name) p from (select name, unnest(deps) d from t))
select p, count(*) n from d join y on d.p = y.name where d.name <> d.p group by p order by n desc, p limit 10"""),

        ("dependencies of the latest version", f'''
var last = {{}}
{j("name, vers, pubtime, " + D)} {{
    let at = "{{r.pubtime}} {{r.vers}}"
    if at > last[r.name].at {{ last[r.name] = {{at: at, deps: [if d.package {{ d.package }} else {{ d.name }} for d in r.deps]}} }}
}}
var by = {{}}
for name, v in last {{
    var seen = {{}}
    for p in v.deps {{ if p not in seen {{ seen.add(p); by[p] += 1 }} }}
}}
for p, n in by.top(10) {{ print(p, n) }}
''', """with l as (select name, deps from t qualify row_number() over (partition by name order by pubtime desc, vers desc) = 1)
select p, count(*) n from (select distinct name, coalesce(d.package, d.name) p from (select name, unnest(deps) d from l)) group by p order by n desc, p limit 10"""),

        ("alpha, beta, rc", f'''
var by = {{}}
{j("name, vers")} {{
    let m = r.vers.lower().captures(r"^[^-]*-(alpha|beta|rc)")
    if m.len() > 0 {{ by[m[1]].n += 1; by[m[1]].names.add(r.name) }}
}}
for k, v in by.sorted() {{ print(k, v.n, v.names.len()) }}
''', "select regexp_extract(lower(vers), '^[^-]*-(alpha|beta|rc)', 1) k, count(*), count(distinct name) from t where k <> '' group by 1 order by 1"),

        ("async and tokio since 2021", f'''
var by = {{}}
{j("name, pubtime")} {{
    if r.name.contains("async") or r.name.contains("tokio") {{
        by[r.name].n += 1
        by[r.name].first min= r.pubtime
    }}
}}
var out = {{}}
for p, v in by {{ if v.first >= "2021" {{ out[p] = v.n }} }}
for p, n in out.top(10) {{ print(p, n) }}
''', f"""select name, count(*) n from t where contains(name, 'async') or contains(name, 'tokio')
group by name having min({UTC}) >= '2021' order by n desc, name limit 10"""),

        ("longest gap between versions", f'''
var by = {{}}
{j("name, pubtime")} {{ by[r.name].push(time(r.pubtime)) }}
var gap = {{}}
for p, v in by {{
    let xs = v.sorted()
    for i in 1..xs.len() {{ gap[p] max= xs[i] - xs[i - 1] }}
}}
for p, s in gap.top(10) {{ print(p, int(s / 86400)) }}
''', """select name, max(g) // 86400 from (select name, epoch(pubtime)::bigint - lag(epoch(pubtime)::bigint) over (partition by name order by pubtime) g from t)
where g is not null group by name order by max(g) desc, name limit 10"""),

        ("year by year", f'''
var by = {{}}
{j("name, pubtime, yanked: bool, " + D)} {{
    let y = r.pubtime.first(4)
    by[y].n += 1
    by[y].names.add(r.name)
    if r.yanked {{ by[y].yanked += 1 }}
    by[y].deps += r.deps.len()
}}
for y, v in by.sorted() {{ print(y, v.n, v.names.len(), v.yanked / v.n, v.deps / v.n) }}
''', f"select {UTC} y, count(*), count(distinct name), avg(yanked::int), avg(len(deps)) from t group by 1 order by 1"),
    ]


def covid(f):
    c = lambda fields: f'flow r in csv("{f}", {{{fields}}})'
    NONE = "-1e18"
    return [
        ("percentiles of new cases by continent", f'''
var by = {{}}
{c(f'continent = "", new_cases = {NONE}')} {{ if r.continent and r.new_cases > {NONE} {{ by[r.continent].push(r.new_cases) }} }}
for k, v in by.sorted() {{
    let xs = v.sorted()
    print(k, xs[int((xs.len() * 50 + 99) / 100) - 1], xs[int((xs.len() * 90 + 99) / 100) - 1])
}}
''', "select continent, quantile_disc(new_cases, 0.5), quantile_disc(new_cases, 0.9) from t where continent is not null group by 1 order by 1"),

        ("days with new cases", f'''
var by = {{}}
{c("location, date, new_cases = 0.0")} {{ if r.new_cases > 0 {{ by[r.location].add(r.date) }} }}
for p, s in by.sorted(by: -it.len(), key).first(10) {{ print(p, s.len()) }}
''', "select location, count(distinct date) n from t where new_cases > 0 group by 1 order by n desc, location limit 10"),

        ("most deaths per million in each continent", f'''
var last = {{}}
{c(f'continent = "", location, date, total_deaths_per_million = {NONE}')} {{
    if r.continent and r.total_deaths_per_million > {NONE} {{
        if r.date > last[r.location].date {{ last[r.location] = r }}
    }}
}}
var best = {{}}
for p, r in last {{ if r.continent not in best or r.total_deaths_per_million > best[r.continent].total_deaths_per_million {{ best[r.continent] = r }} }}
for k, r in best.sorted() {{ print(k, r.location, r.total_deaths_per_million) }}
''', """with l as (select continent, location, arg_max(total_deaths_per_million, date) d from t where continent is not null and total_deaths_per_million is not null group by 1, 2)
select continent, arg_max(location, d), max(d) from l group by 1 order by 1"""),

        ("highest seven rows", f'''
var by = {{}}
{c("location, date, new_cases = 0.0")} {{ by[r.location].push({{date: r.date, n: r.new_cases}}) }}
var best = {{}}
for p, v in by {{
    let xs = v.sorted(by: it.date)
    var sum = 0.0
    for i in 0..xs.len() {{
        sum += xs[i].n
        if i >= 7 {{ sum -= xs[i - 7].n }}
        best[p] max= sum
    }}
}}
for p, n in best.top(10) {{ print(p, n) }}
''', """select location, max(s) m from (select location, sum(new_cases) over (partition by location order by date rows between 6 preceding and current row) s from t)
group by 1 order by m desc nulls last, location limit 10"""),

        ("places above their continent's median", f'''
var last = {{}}
{c(f'continent = "", location, date, total_deaths_per_million = {NONE}')} {{
    if r.continent and r.total_deaths_per_million > {NONE} {{
        if r.date > last[r.location].date {{ last[r.location] = r }}
    }}
}}
var by = {{}}
for p, r in last {{ by[r.continent].push(r.total_deaths_per_million) }}
for k, v in by.sorted() {{
    let xs = v.sorted()
    let mid = xs[int((xs.len() * 50 + 99) / 100) - 1]
    print(k, [x for x in xs if x > mid].len(), xs.len())
}}
''', """with l as (select continent, location, arg_max(total_deaths_per_million, date) d from t where continent is not null and total_deaths_per_million is not null group by 1, 2),
m as (select continent, quantile_disc(d, 0.5) mid from l group by 1)
select continent, count(*) filter (d > mid), count(*) from l join m using (continent) group by 1 order by 1"""),

        ("India beside the United States", f'''
var by = {{}}
{c("location, date, new_cases = 0.0")} {{
    if r.location == "India" {{ by[r.date.first(7)].india += r.new_cases }}
    if r.location == "United States" {{ by[r.date.first(7)].us += r.new_cases }}
}}
for m, v in by.sorted() {{ print(m, v.india, v.us, if v.us > 0 {{ v.india / v.us }} else {{ -1.0 }}) }}
''', """with m as (select location, strftime(date, '%Y-%m') k, coalesce(sum(new_cases), 0) n from t where location in ('India', 'United States') group by 1, 2)
select coalesce(a.k, b.k) k, coalesce(a.n, 0), coalesce(b.n, 0), case when b.n > 0 then coalesce(a.n, 0) / b.n else -1 end
from (from m where location = 'India') a full join (from m where location = 'United States') b on a.k = b.k order by 1"""),

        ("wealth and vaccination", f'''
var by = {{}}
{c(f"location, gdp_per_capita = {NONE}, people_fully_vaccinated_per_hundred = {NONE}")} {{
    if r.gdp_per_capita > {NONE} and r.people_fully_vaccinated_per_hundred > {NONE} {{
        by[r.location].x max= r.gdp_per_capita
        by[r.location].y max= r.people_fully_vaccinated_per_hundred
    }}
}}
let ps = by.values()
let mx = sum(p.x for p in ps) / ps.len()
let my = sum(p.y for p in ps) / ps.len()
var xy = 0.0
var xx = 0.0
var yy = 0.0
for p in ps {{
    xy += (p.x - mx) * (p.y - my)
    xx += (p.x - mx) ** 2
    yy += (p.y - my) ** 2
}}
print(ps.len(), xy / sqrt(xx * yy))
''', """select count(*), corr(x, y) from (select max(gdp_per_capita) x, max(people_fully_vaccinated_per_hundred) y from t
where gdp_per_capita is not null and people_fully_vaccinated_per_hundred is not null group by location)"""),

        ("rows that aren't places", f'''
var by = {{}}
{c("iso_code, location")} {{ if r.iso_code.starts_with("OWID_") {{ by[r.location] += 1 }} }}
print(sum(by.values()), by.len())
for p, n in by.top(10) {{ print(p, n) }}
''', """with b as (select location, count(*) n from t where starts_with(iso_code, 'OWID_') group by 1)
select sum(n) || ' ' || count(*) from b union all select x from (select location || ' ' || n x from b order by n desc, location limit 10)"""),

        ("half of all cases", f'''
var by = {{}}
{c("location, date, new_cases = 0.0")} {{
    by[r.location].sum += r.new_cases
    if r.new_cases > 0 {{ by[r.location].days.push({{date: r.date, n: r.new_cases}}) }}
}}
for p, v in by.sorted(by: -it.sum, key).first(10) {{
    var so_far = 0.0
    for d in v.days.sorted(by: it.date) {{
        so_far += d.n
        if so_far >= v.sum / 2 {{ print(p, d.date); break }}
    }}
}}
''', """with s as (select location, sum(new_cases) n from t group by 1 order by n desc nulls last, location limit 10),
r as (select location, date, sum(new_cases) over (partition by location order by date) so_far from t where location in (select location from s))
select location, min(date) from r join s using (location) where so_far >= n / 2 group by location, n order by n desc, location"""),

        ("month by month", f'''
var by = {{}}
{c("location, date, new_cases = 0.0, new_deaths = 0.0, positive_rate = 0.0")} {{
    let m = r.date.first(7)
    by[m].cases += r.new_cases
    by[m].deaths += r.new_deaths
    by[m].rate max= r.positive_rate
    if r.new_cases > 0 {{ by[m].places.add(r.location) }}
}}
for m, v in by.sorted() {{ print(m, v.cases, v.deaths, v.rate, v.places.len()) }}
''', """select strftime(date, '%Y-%m') m, coalesce(sum(new_cases), 0), coalesce(sum(new_deaths), 0), coalesce(max(positive_rate), 0), count(distinct location) filter (new_cases > 0) from t group by 1 order by 1"""),
    ]


def same(a, b):
    """Line by line and word by word, numbers to a millionth."""
    def eq(x, y):
        try:
            x, y = float(x), float(y)
            return abs(x - y) <= 1e-6 * max(1, abs(x), abs(y))
        except ValueError:
            return x == y
    a, b = (x.replace("|", " ").split() for x in (a, b))
    return len(a) == len(b) and all(map(eq, a, b))

"""35 different questions, one after another, about a real file: Sangam on the raw file, each question a new
process and nothing prepared, against DuckDB loading the file first. Run from the repository's root:

    python3 bench/real/fetch.py covid crates
    python experiments/followups/run.py          # needs the duckdb package

Every answer is compared. DuckDB gets two times: a process for each question, as an agent would run it, and
the query alone in a process that stays open, which leaves out its start.
"""
import json, os, shutil, subprocess, sys, tempfile, time
import duckdb

S = os.path.abspath("target/release/sangam")
MARKS = (1, 2, 5, 10, 20, 35)

def group(file, kind, fields, key, value, where, sql_key, sql_value, sql_where, agg):
    """Top 5 keys by a sum or a largest value, or by how many rows."""
    op = "max=" if agg == "max" else "+="
    loop = f'by[{key}] {op} {value}'
    if where:
        loop = f"if {where} {{ {loop} }}"
    start = "0.0" if "float" in value or "f." in value else "0"
    p = f'var by: {{str: {"float" if start == "0.0" else "int"}}} = {{}}\nflow r in {kind}("{file}", {{{fields}}}) {{ {loop} }}\nfor k, n in by.top(5) {{ print(k, n) }}\n'
    q = f"select {sql_key} k, {agg}({sql_value}) n from t {'where ' + sql_where if sql_where else ''} group by 1 order by n desc nulls last, k limit 5"
    return p, q

def crates(f):
    g = lambda *a: group(f, "json", *a)
    q = [
        g("name, yanked: bool", "r.name", "1", "r.yanked", "name", "1", "yanked", "sum"),
        g("name", "r.name", "1", "", "name", "1", "", "sum"),
        g('name, links = ""', "r.links", "1", 'r.links != ""', "links", "1", "links is not null", "sum"),
        g('rust_version = ""', "r.rust_version", "1", 'r.rust_version != ""', "rust_version", "1", "rust_version is not null", "sum"),
        g("vers", "r.vers", "1", "", "vers", "1", "", "sum"),
        g("pubtime", "r.pubtime.first(4)", "1", "", "strftime(pubtime at time zone 'UTC', '%Y')", "1", "", "sum"),
        g("pubtime, yanked: bool", "r.pubtime.first(7)", "1", "r.yanked", "strftime(pubtime at time zone 'UTC', '%Y-%m')", "1", "yanked", "sum"),
        g("name, v = 1", "r.name", "1", "r.v == 2", "name", "1", "v = 2", "sum"),
        g("name", "r.name.first(3)", "1", "", "name[:3]", "1", "", "sum"),
        g("name", "r.name", "r.name.len()", "", "name", "length(name)", "", "max"),
        g("vers", "r.vers.first(2)", "1", 'r.vers.starts_with("0.")', "vers[:2]", "1", "starts_with(vers, '0.')", "sum"),
        g("name, vers", "r.name", "1", 'r.vers.contains("alpha")', "name", "1", "contains(vers, 'alpha')", "sum"),
        g("name, vers", "r.name", "1", 'r.vers.starts_with("0.0.")', "name", "1", "starts_with(vers, '0.0.')", "sum"),
        g('name, rust_version = ""', "r.name", "1", 'r.rust_version.starts_with("1.8")', "name", "1", "starts_with(rust_version, '1.8')", "sum"),
        g('name, links = "", yanked: bool', "r.links", "1", 'r.yanked and r.links != ""', "links", "1", "yanked and links is not null", "sum"),
        g("cksum", "r.cksum.first(2)", "1", "", "cksum[:2]", "1", "", "sum"),
        g("name, deps: [{name}] = []", "r.name", "r.deps.len()", "", "name", "len(deps)", "", "max"),
        g("name, pubtime", "r.name", "1", 'r.pubtime.starts_with("2024")', "name", "1", "strftime(pubtime at time zone 'UTC', '%Y') = '2024'", "sum"),
        g("name", "r.name", "1", 'r.name.starts_with("serde")', "name", "1", "starts_with(name, 'serde')", "sum"),
        g("name", "r.name", "1", 'r.name.contains("json")', "name", "1", "contains(name, 'json')", "sum"),
        g("pubtime", "r.pubtime[11..13]", "1", "", "strftime(pubtime at time zone 'UTC', '%H')", "1", "", "sum"),
        g("vers, yanked: bool", "r.vers", "1", "r.yanked", "vers", "1", "yanked", "sum"),
        g('rust_version = "", yanked: bool', "r.rust_version", "1", 'r.yanked and r.rust_version != ""', "rust_version", "1", "yanked and rust_version is not null", "sum"),
        g('rust_version = "", pubtime', "r.pubtime.first(7)", "1", 'r.rust_version != ""', "strftime(pubtime at time zone 'UTC', '%Y-%m')", "1", "rust_version is not null", "sum"),
        g("name, vers", "r.name", "r.vers.len()", "", "name", "length(vers)", "", "max"),
        g("name, yanked: bool", "r.name.first(1)", "1", "!r.yanked", "name[:1]", "1", "not yanked", "sum"),
        g("name, vers", "r.name", "1", 'r.vers.starts_with("1.")', "name", "1", "starts_with(vers, '1.')", "sum"),
        g('name, links = ""', "r.name", "1", 'r.links.contains("ssl")', "name", "1", "contains(links, 'ssl')", "sum"),
        g("pubtime, v = 1", "r.pubtime.first(4)", "1", "r.v == 2", "strftime(pubtime at time zone 'UTC', '%Y')", "1", "v = 2", "sum"),
        g("vers", "r.vers", "1", 'r.vers.contains("rc")', "vers", "1", "contains(vers, 'rc')", "sum"),
        g("name", "r.name", "1", 'r.name.ends_with("-sys")', "name", "1", "ends_with(name, '-sys')", "sum"),
        g("name, yanked: bool", "r.name", "1", 'r.yanked and r.name.contains("async")', "name", "1", "yanked and contains(name, 'async')", "sum"),
        g("pubtime", "r.pubtime.first(10)", "1", "", "strftime(pubtime at time zone 'UTC', '%Y-%m-%d')", "1", "", "sum"),
        g('name, rust_version = "", vers', "r.rust_version", "1", 'r.vers.starts_with("0.1") and r.rust_version != ""', "rust_version", "1", "starts_with(vers, '0.1') and rust_version is not null", "sum"),
        g("name, vers, yanked: bool", "r.name", "1", 'r.yanked and r.vers.starts_with("0.")', "name", "1", "yanked and starts_with(vers, '0.')", "sum"),
    ]
    return q

def covid(f):
    ints = "new_cases new_deaths total_cases total_deaths icu_patients total_tests new_tests total_vaccinations people_vaccinated people_fully_vaccinated total_boosters new_vaccinations population".split()
    floats = "stringency_index population_density median_age aged_65_older aged_70_older gdp_per_capita extreme_poverty cardiovasc_death_rate diabetes_prevalence female_smokers male_smokers handwashing_facilities hospital_beds_per_thousand life_expectancy human_development_index positive_rate tests_per_case reproduction_rate excess_mortality".split()
    g = lambda *a: group(f, "csv", *a)
    q = []
    for i, c in enumerate(ints):
        k = ("location", "continent")[i % 2 == 1 and c.startswith("new")]
        q.append(g(f"{k}, {c}: int = 0", f"r.{k}", f"r.{c}", 'r.continent != ""' if k == "continent" else "", k, c, f"{c} is not null" + (" and continent is not null" if k == "continent" else ""), "sum" if c.startswith("new") else "max"))
    for c in floats:
        q.append(g(f"location, {c}: float = -1e9", "r.location", f"float(r.{c})", f"r.{c} > -1e8", "location", c, f"{c} is not null", "max"))
    q += [
        g("date, new_cases: int = 0", "r.date.first(7)", "r.new_cases", "", "strftime(date, '%Y-%m')", "new_cases", "", "sum"),
        g("date, new_deaths: int = 0", "r.date.first(4)", "r.new_deaths", "", "strftime(date, '%Y')", "new_deaths", "", "sum"),
        g('tests_units = ""', "r.tests_units", "1", 'r.tests_units != ""', "tests_units", "1", "tests_units is not null", "sum"),
    ]
    # Mix the kinds, always the same way.
    return [q[i * 13 % 35] for i in range(35)]

def same(a, b):
    a, b = ([l.rsplit(" ", 1) for l in x.strip().split("\n")] for x in (a, b))
    # Keys with equal numbers may come in another order.
    return [round(float(x[1]), 6) for x in a] == [round(float(x[1]), 6) for x in b] and len(set(x[0] for x in a) ^ set(x[0] for x in b)) <= 2 * sum(1 for x in a if x[1] == a[-1][1])

def series(name, f, load, questions):
    tmp = tempfile.mkdtemp()
    env = dict(os.environ, SANGAM_CACHE=tmp + "/cache")
    open(f, "rb").read()  # both find the file in memory
    ours, answers, notes, kept = [], [], [], 0
    for p, _ in questions:
        src = tmp + "/q.sgm"
        open(src, "w").write(p)
        t = time.perf_counter()
        o = subprocess.run([S, "--time", "run", src], env=env, capture_output=True, text=True)
        ours.append(time.perf_counter() - t)
        if o.returncode:
            sys.exit(p + o.stderr)
        answers.append(o.stdout)
        kept += " 0 from kept" not in o.stderr
    disk = sum(os.path.getsize(os.path.join(d, x)) for d, _, fs in os.walk(tmp + "/cache") for x in fs)
    alone = []
    for p, _ in questions[:5]:
        open(src, "w").write(p)
        t = time.perf_counter()
        subprocess.run([S, "--no-cache", "run", src], capture_output=True)
        alone.append(time.perf_counter() - t)
    db = tmp + "/db"
    t = time.perf_counter()
    c = duckdb.connect(db)
    c.execute(f"create table t as from {load}")
    c.close()
    loaded = time.perf_counter() - t
    theirs, wrong = [], 0
    for (p, q), a in zip(questions, answers):
        t = time.perf_counter()
        o = subprocess.run([sys.executable, "-c", f"import duckdb\nfor r in duckdb.connect({db!r}, read_only=True).execute({q!r}).fetchall(): print(*r)"], capture_output=True, text=True)
        theirs.append(time.perf_counter() - t)
        if o.returncode:
            sys.exit(q + o.stderr)
        if not same(a, o.stdout):
            wrong += 1
            print("differs:", p, a, q, o.stdout, sep="\n")
    c = duckdb.connect(db, read_only=True)
    open_ = []
    for _, q in questions:
        t = time.perf_counter()
        c.execute(q).fetchall()
        open_.append(time.perf_counter() - t)
    ms = lambda x: round(x * 1000, 1)
    r = {"file": name, "bytes": os.path.getsize(f), "answers_that_differ": wrong, "questions_from_kept_fields": kept,
         "sangam_disk_mb": round(disk / 1e6, 1), "duckdb_disk_mb": round(os.path.getsize(db) / 1e6, 1), "duckdb_load_ms": ms(loaded),
         "sangam_each_ms": [ms(x) for x in ours], "sangam_no_cache_first_5_ms": [ms(x) for x in alone], "duckdb_process_each_ms": [ms(x) for x in theirs], "duckdb_query_each_ms": [ms(x) for x in open_],
         "total_ms": {n: {"sangam": ms(sum(ours[:n])), "duckdb": ms(loaded + sum(theirs[:n])), "duckdb_kept_open": ms(loaded + sum(open_[:n]))} for n in MARKS}}
    shutil.rmtree(tmp)
    return r

if __name__ == "__main__":
    d = "bench/data/real/"
    for name, f, load, qs in [("crates", d + "crates.jsonl", f"read_json('{d}crates.jsonl')", crates), ("covid", d + "covid.csv", f"read_csv('{d}covid.csv')", covid)]:
        if sys.argv[1:] and name not in sys.argv[1:]:
            continue
        print(json.dumps(series(name, f, load, qs(f))))

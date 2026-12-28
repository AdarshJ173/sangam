#!/usr/bin/env python3
"""Many agents on one machine: N processes start together, each with a different question about the same data.

    python3 bench/swarm.py [--jobs table,tree] [--n 1,4,16,64] [--cores 0,2,1,0.25] [--save FILE]

  table  "which ten places have the highest total of COLUMN?", a different column of covid.csv for each process
  tree   "on how many lines of the Linux kernel is WORD?", a different word for each process

Every process compiles its own program where its language needs that, as an agent that has just written it would.
`--cores` sets a container-like limit on processor time for the whole group (a cgroup quota, as `docker --cpus`
does); 0 is no limit. For each we record the time until the last answer, the median time to an answer, CPU time
of all processes, peak memory of the largest process, and the bytes that `read` calls returned. Tools that map
files into memory (Sangam, Blood) read them without such calls, so that last number says nothing about them.
"""
import argparse, collections, json, os, random, re, shutil, statistics, subprocess, sys, tempfile, threading, time

from edits import TOP

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
SGM = os.environ.get("SANGAM", f"{ROOT}/target/release/sangam")
PY = os.environ.get("BENCH_PYTHON", "python3")
BLOOD = shutil.which("blood") or os.path.expanduser("~/.blood/bin/blood")
GROUP = "/sys/fs/cgroup/cpu/sangam-swarm"
CSV, TREE, DB = f"{HERE}/data/real/covid.csv", f"{HERE}/data/real/linux", f"{HERE}/data/covid.db"
# Text columns, and five whose sums end so close to a half or to each other that correct tools print different last digits.
SKIP = ("iso_code", "continent", "location", "date", "tests_units", "new_people_vaccinated_smoothed_per_hundred", "gdp_per_capita", "diabetes_prevalence", "human_development_index", "excess_mortality")
WORDS = """kmalloc_array kzalloc kfree_rcu spin_lock_irqsave mutex_lock_interruptible copy_from_user copy_to_user get_user put_user schedule_timeout msleep_interruptible
 usleep_range ioremap_wc iounmap dma_alloc_coherent dma_map_single dma_unmap_sg request_irq free_irq request_threaded_irq platform_get_resource platform_driver_register
 pci_enable_device pci_set_master pci_read_config_dword of_property_read_u32 of_find_node_by_name devm_kzalloc devm_clk_get devm_regulator_get clk_prepare_enable clk_disable_unprepare
 regmap_update_bits regmap_read gpiod_set_value gpiod_get_optional i2c_smbus_read_byte_data spi_sync_transfer netif_carrier_on netif_tx_wake_queue skb_put_data skb_reserve alloc_skb
 dev_kfree_skb_any napi_schedule napi_complete_done register_netdev ether_addr_copy atomic_dec_and_test refcount_inc_not_zero kref_put wake_up_interruptible wait_event_timeout
 queue_delayed_work cancel_delayed_work_sync init_completion list_for_each_entry_safe hlist_add_head rb_insert_color radix_tree_lookup xa_store idr_alloc bitmap_zero find_next_bit
 test_and_set_bit put_unaligned_le32 get_unaligned_be16 WARN_ON_ONCE BUILD_BUG_ON""".split()
COLUMNS = [c for c in open(CSV).readline().strip().split(",") if c not in SKIP] if os.path.exists(CSV) else []

SANGAM_TABLE = """struct Row { location: str, COL: float = 0.0 }
fn main(data: str) reads data {
    var by: {str: float} = {}
    flow r in csv(data, Row) { by[r.location] += r.COL }
    var places = by.keys()
    places.sort(by: -by[it], it)
    for p in places.first(10) { print("{by[p]:.0} {p}") }
}
"""
PYTHON_TABLE = """import csv, sys
by = {}
with open(sys.argv[1], newline="") as f:
    for r in csv.DictReader(f):
        by[r["location"]] = by.get(r["location"], 0.0) + float(r["COL"] or 0)
for k, v in sorted(by.items(), key=lambda x: (-x[1], x[0]))[:10]:
    print(f"{v:.0f} {k}")
"""
DUCKDB_TABLE = """duckdb -batch -noheader -list -separator ' ' -c "
select round(v)::bigint, location from (select location, coalesce(sum(COL), 0) v from read_csv('$1', types={COL: 'DOUBLE'}) group by location order by v desc, location limit 10);"
"""
DUCKDB_LOADED = """duckdb -batch -readonly -noheader -list -separator ' ' "$1" -c "
select round(v)::bigint, location from (select location, coalesce(sum(COL::double), 0) v from covid group by location order by v desc, location limit 10);"
"""
POLARS_TABLE = """import sys, polars as pl
r = pl.scan_csv(sys.argv[1], schema_overrides={"COL": pl.Float64}, infer_schema_length=0).group_by("location").agg(pl.col("COL").sum()).sort(["COL", "location"], descending=[True, False]).head(10).collect()
for k, v in r.rows():
    print(f"{v:.0f} {k}")
"""
AWK_TABLE = """LC_ALL=C awk -F, 'NR == 1 { for (i = 1; i <= NF; i++) at[$i] = i; p = at["location"]; c = at["COL"]; next } { s[$p] += $c }
  END { for (k in s) printf "%.0f %s\\n", s[k], k }' "$1" | LC_ALL=C sort -k1,1nr -k2 | head -n 10
"""
SANGAM_TREE = """fn main(dir: str) reads dir {
    var n = 0
    flow path in files(dir + "/**") {
        for l in lines(path) { if l.contains("WORD") { n += 1 } }
    }
    print(n)
}
"""
PYTHON_TREE = """import os, sys
n = 0
for d, ds, fs in os.walk(sys.argv[1]):
    if ".git" in ds:
        ds.remove(".git")
    for f in fs:
        p = os.path.join(d, f)
        if not os.path.islink(p):
            with open(p, "rb") as h:
                b = h.read()
            if b"WORD" in b:
                n += sum(b"WORD" in l for l in b.split(b"\\n"))
print(n)
"""


def blood_table(col):
    """The covid job's program, with this question's column in place of its two."""
    at = open(CSV).readline().strip().split(",").index(col)
    s = open(f"{HERE}/jobs/covid/main.blood").read()
    i, j = s.index("        for _ in 0..2 {"), s.index("        at = e + 1")
    s = s[:i] + f"""        for _ in 0..2 {{ at = d.find_byte(at, e, ',') + 1 }}
        let c1 = d.find_byte(at, e, ',')
        let from = c1 + 1
        for _ in 0..{at - 3} {{ from = d.find_byte(from, e, ',') + 1 }}
        let path = std.text.from_utf8_slice(d[at..c1]) ?? ""
        let v = std.num.parse_f64(std.text.from_utf8_slice(d[from..d.find_byte(from, e, ',')]) ?? "") ?? 0.0
        add(mut p, path, v, 0.0)
""" + s[j:]
    return s.replace(" ${std.text.fmt_f64_fixed(all.stats[i].worst, 0)}", "")


def programs(job, n):
    """name -> for each of the n processes, (files to write, command)"""
    q = (COLUMNS if job == "table" else WORDS)
    more = [i // len(q) for i in range(n)]
    q = [q[i % len(q)] for i in range(n)]
    arg = CSV if job == "table" else TREE
    # With more processes than columns, the later ones ask for the first eleven places instead of ten.
    top = lambda t, k: re.sub(TOP[0][0], rf"\g<1>{10 + k}", t) if k else t
    fill = lambda t: [top(t.replace("COL", x).replace("WORD", x), k) for x, k in zip(q, more)]
    P = {}
    P["Sangam"] = [({"q.sgm": s}, [SGM, "run", "q.sgm", arg]) for s in fill(SANGAM_TABLE if job == "table" else SANGAM_TREE)]
    P["Python"] = [({"q.py": s}, [PY, "-I", "q.py", arg]) for s in fill(PYTHON_TABLE if job == "table" else PYTHON_TREE)]
    if job == "table":
        P["DuckDB"] = [({"q.sh": s}, ["sh", "q.sh", arg]) for s in fill(DUCKDB_TABLE)]
        P["DuckDB, loaded first"] = [({"q.sh": s}, ["sh", "q.sh", DB]) for s in fill(DUCKDB_LOADED)]
        P["Polars"] = [({"q.py": s}, [PY, "q.py", arg]) for s in fill(POLARS_TABLE)]
        P["mawk"] = [({"q.sh": s}, ["sh", "q.sh", arg]) for s in fill(AWK_TABLE)]
        if os.path.exists(BLOOD) and n <= 16:  # each build takes up to 280 MB, and 64 of them ran this machine out of memory
            P["Blood"] = [({"main.blood": blood_table(c), "package.blood": 'Package { name: "covid", entry: "covid.main" }\n'}, ["sh", "-c", f'{BLOOD} build --release -o q >/dev/null && ./q "$1"', "sh", arg]) for c in q]
            P["Blood, dev build"] = [(f, [c[0], c[1], c[2].replace("--release", "--dev"), *c[3:]]) for f, c in P["Blood"]]
    else:
        P["ripgrep"] = [({}, ["sh", "-c", "rg --no-ignore --hidden -g '!.git' -cF \"$1\" \"$2\" | awk -F: '{ n += $NF } END { print n + 0 }'", "sh", w, arg]) for w in q]
        P["GNU grep"] = [({}, ["sh", "-c", 'grep -rhF --exclude-dir=.git "$1" "$2" | wc -l', "sh", w, arg]) for w in q]
        P["git grep"] = [({}, ["sh", "-c", 'git -C "$2" grep -hF "$1" | wc -l', "sh", w, arg]) for w in q]
    return P


def swarm(todo, cores, limit):
    base = tempfile.mkdtemp(prefix="swarm-")
    env = dict(os.environ, XDG_CACHE_HOME=f"{base}/cache", PYTHONDONTWRITEBYTECODE="1", LC_ALL="C.UTF-8", PATH=f"{os.path.dirname(shutil.which(PY))}:{os.environ['PATH']}")
    for k in ("AI_AGENT", "CLAUDECODE"):  # some tools print other things when an agent runs them
        env.pop(k, None)
    if os.path.isdir(f"{HERE}/data/blood-ready"):
        shutil.copytree(f"{HERE}/data/blood-ready", f"{base}/cache", symlinks=True)  # Blood's compiled standard library
    if cores:
        os.makedirs(GROUP, exist_ok=True)
        open(f"{GROUP}/cpu.cfs_quota_us", "w").write(str(int(cores * 100000)))
    res, outs = [None] * len(todo), [None] * len(todo)
    dirs = []
    for i, (files, _) in enumerate(todo):
        d = f"{base}/{i}"
        os.mkdir(d)
        dirs.append(d)
        for f, s in files.items():
            open(f"{d}/{f}", "w").write(s)
    go = threading.Barrier(len(todo) + 1)

    def one(i):
        cmd = todo[i][1]
        if cores:
            cmd = ["sh", "-c", f'echo $$ > {GROUP}/cgroup.procs && exec "$@"', "sh", *cmd]
        with open(f"{dirs[i]}/out", "w+b") as o, open(f"{dirs[i]}/err", "w+b") as e:
            go.wait()
            t = time.perf_counter()
            p = subprocess.Popen(cmd, cwd=dirs[i], env=env, stdin=subprocess.DEVNULL, stdout=o, stderr=e, start_new_session=True)
            late = threading.Timer(limit, lambda: os.killpg(p.pid, 9))
            late.start()
            os.waitid(os.P_PID, p.pid, os.WEXITED | os.WNOWAIT)
            t = time.perf_counter() - t
            late.cancel()
            try:
                rchar = int(open(f"/proc/{p.pid}/io").readline().split()[1])
            except (OSError, IndexError):
                rchar = 0
            _, st, ru = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(st)
            o.seek(0)
            e.seek(0)
            outs[i] = o.read().decode(errors="replace").strip()
            res[i] = {"s": t, "cpu": ru.ru_utime + ru.ru_stime, "mb": ru.ru_maxrss // 1024, "read": rchar}
            if p.returncode:
                res[i]["failed"] = f"over {limit} s" if t >= limit else (e.read().decode(errors="replace").strip() or f"exit {p.returncode}")[:200]

    ts = [threading.Thread(target=one, args=(i,)) for i in range(len(todo))]
    for t in ts:
        t.start()
    go.wait()
    t = time.perf_counter()
    for x in ts:
        x.join()
    total = time.perf_counter() - t
    if cores:
        os.rmdir(GROUP)
    shutil.rmtree(base, ignore_errors=True)
    bad = [r["failed"] for r in res if "failed" in r]
    return {"total": round(total, 4), "median": round(statistics.median(r["s"] for r in res), 4), "cpu": round(sum(r["cpu"] for r in res), 3), "mb": max(r["mb"] for r in res), "read_mb": round(sum(r["read"] for r in res) / 1e6),
            **({"failed": len(bad), "why": collections.Counter(bad).most_common(1)[0][0]} if bad else {})}, outs


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--jobs", default="table,tree")
    p.add_argument("--n", default="1,4,16,64")
    p.add_argument("--cores", default="0")
    p.add_argument("--reps", type=int, default=3)
    p.add_argument("--only", default="")
    p.add_argument("--limit", type=float, default=60)
    p.add_argument("--save", default="")
    a = p.parse_args()
    sh = subprocess.getoutput
    if "SANGAM" not in os.environ:  # so that the commit we record is the compiler we run
        subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=ROOT, check=True)
    if os.path.exists(BLOOD) and not os.path.isdir(f"{HERE}/data/blood-ready"):
        with tempfile.TemporaryDirectory() as d:
            shutil.copy(f"{HERE}/jobs/hello/main.blood", d)
            open(f"{d}/package.blood", "w").write('Package { name: "hello", entry: "hello.main" }\n')
            for m in ("--release", "--dev"):
                subprocess.run([BLOOD, "build", m, "-o", "x"], cwd=d, check=True, stdout=subprocess.DEVNULL, env=dict(os.environ, XDG_CACHE_HOME=f"{HERE}/data/blood-ready"))
    path = f"{os.path.dirname(shutil.which(PY))}:{os.environ['PATH']}"
    if not os.path.exists(DB):
        subprocess.run(["sh", f"{HERE}/jobs/covid/duckdb_load.sh", CSV, DB], check=True, env=dict(os.environ, PATH=path))
    sh(f"cat {CSV} {DB} > /dev/null; grep -rqF nothing-has-this-text --exclude-dir=.git {TREE}")  # into the page cache
    rnd = random.Random(1)
    res = {"when": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "compiler": sh(f"git -C {ROOT} log -1 --format=%h -- src Cargo.toml") + ("+" if sh(f"git -C {ROOT} status --short src") else ""), "cores": os.cpu_count(), "rows": []}
    for job in a.jobs.split(","):
        for cores in map(float, a.cores.split(",")):
            for n in map(int, a.n.split(",")):
                P = {k: v for k, v in programs(job, n).items() if not a.only or k in a.only.split(";")}
                print(f"\n{job}, {n} at once, {f'{cores:g} cores' if cores else 'no limit'}\n  {'':18} {'all done':>9} {'median':>8} {'CPU s':>7} {'peak MB':>8} {'read MB':>8}", flush=True)
                got, answers = collections.defaultdict(list), [collections.defaultdict(set) for _ in range(n)]
                for _ in range(a.reps):
                    for name, todo in rnd.sample(list(P.items()), len(P)):
                        if got[name] and (got[name][0]["total"] > 10 or "failed" in got[name][0]):
                            continue
                        r, outs = swarm(todo, cores, a.limit)
                        if "failed" not in r:
                            for i, x in enumerate(outs):
                                answers[i][x].add(name)
                        got[name].append(r)
                for name, rs in got.items():
                    for r in rs:  # an answer is right if most tools gave it
                        r["agrees"] = sum(name in max(by.values(), key=len) for by in answers)
                for name, rs in sorted(got.items(), key=lambda x: statistics.median(r["total"] for r in x[1])):
                    m = lambda k: statistics.median(r[k] for r in rs)
                    note = f"  {rs[0]['failed']} of {n} failed: {rs[0]['why'].splitlines()[0][:90]}" if "failed" in rs[0] else "" if rs[0]["agrees"] == n else f"  {n - rs[0]['agrees']} DIFFERENT ANSWERS"
                    print(f"  {name:18} {m('total') * 1e3:7.0f}ms {m('median') * 1e3:6.0f}ms {m('cpu'):7.2f} {m('mb'):8.0f} {m('read_mb'):8.0f}{note}", flush=True)
                    res["rows"].append({"job": job, "n": n, "cores": cores, "tool": name, "samples": rs})
                if a.save:
                    json.dump(res, open(a.save, "w"), indent=1)


main()

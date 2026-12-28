#!/usr/bin/env python3
"""Writes bench/RESULTS.md from the raw results of run.py and swarm.py.

    python3 bench/table.py RUN.json... [SWARM.json...]

Where several runs have a job, the last one counts, whole: a job's tools are always timed in the same run.
"""
import json, os, statistics, sys

from run import HERE, NAMES

TITLES = {"crates": "Yanked versions by crate, 936 MB of JSON lines", "covid": "Cases by place, 98 MB CSV with 67 columns", "weblog": "Status codes and missing pages, 2.4 MB web log", "tree": "Lines with one word in the Linux kernel, 97,787 files",
          "hello": "Print a line", "errors": "Server errors by path, 501 MB JSON lines", "csv": "Bytes by path, 510 MB CSV", "access": "Totals by status and method, 509 MB web log", "ips": "Bytes by address, 509 MB web log",
          "grep": "Lines with a word, 509 MB", "nbody": "Planet simulation", "mandel": "Mandelbrot set", "matmul": "Matrix product, 700 x 700", "sieve": "Prime sieve", "fib": "Recursion", "sort": "Sort 5 million integers", "collatz": "Collatz lengths", "memo": "Dependent map updates"}


FLOOR = 35  # MB: what a process inherits from the script that starts it, so smaller ones can't be told apart


def ok(v):
    return [x for x in v if "failed" not in x]


def ms(v, spread=False):
    v = [x["s"] * 1e3 for x in ok(v)]
    if not v:
        return ""
    f = lambda x: f"{x:,.0f}" if x >= 100 else f"{x:.1f}"
    return f(statistics.median(v)) + (f" ({f(min(v))}–{f(max(v))})" if spread and len(v) > 1 else "")


def key(r):
    e = ok(r.get("loop") or r.get("report") or [])
    return statistics.median(x["s"] for x in e) if e else 1e9


def job_table(job, j):
    rows = sorted(j["rows"].items(), key=lambda x: key(x[1]))
    out = [f"### {TITLES[job]}", "", f"Compiler `{j['compiler']}`, {j['when'][:16].replace('T', ' ')} UTC.", ""]
    if wrong := outliers(j):
        out += [f"**{', '.join(NAMES[n] for n in wrong)} printed a different answer** from all the others here.", ""]
    disk = any(r.get("disk") for r in j["rows"].values())
    out += ["| Tool | Answer after an edit | … of the report only | First run |" + (" … input on disk |" if disk else "") + " First build | Rebuild | CPU s | Peak MB |", "|---|--:|--:|--:|--:|--:|--:|--:|" + "--:|" * disk]
    for n, r in rows:
        run = ok(r["run"])
        name = f"**{NAMES[n]}**" if n == "sangam" else NAMES[n]
        if not run:
            out.append(f"| {name} | failed: {r['run'][0]['failed'][:120].replace('|', '/')} | | | | | | |" + " |" * disk)
            continue
        med = lambda k: statistics.median(x[k] for x in run)
        out.append(f"| {name} | {ms(r.get('loop', []))} | {ms(r.get('report', []))} | {ms(r['run'], True)} |{f" {ms(r.get('disk', []), True)} |" if disk else ''} {ms(r.get('cold', []))} | {ms(r.get('rebuild', []))} | {med('cpu'):.2f} | {'≤ ' if med('mb') <= FLOOR else ''}{med('mb'):,.0f} |")
    again = j["rows"].get("sangam", {}).get("again")
    if again and ok(again):
        kept = f" They left {j['kept_mb']:,} MB on disk." if j.get("kept_mb") else ""
        series = ok(j["rows"]["sangam"].get("series", []))
        steps = f" The program and then five edits of its reading part, one after another: {', '.join(ms([x]) for x in series)} ms.{kept}" if series else ""
        out += ["", f"Sangam, run again unchanged: {ms(again, True)} ms.{steps}"]
    if load := ok(j["rows"].get("ducktab", {}).get("load", [])):
        out += ["", f"Loading the file into DuckDB first took {ms(load)} ms and {statistics.median(x['cpu'] for x in load):.1f} CPU s, and the database is {load[0]['stored_mb']:,} MB. The row above leaves that out."]
    return out + [""]


def outliers(j):
    """Tools whose answer differs from the one most tools gave."""
    return sorted({n for by in j["disagree"].values() for names in sorted(by.values(), key=len)[:-1] for n in names})


def standing(jobs):
    """Where Sangam comes among all tools, for the two questions that matter."""
    out = ["| Job | Data | Answer after an edit | First run, building left out |", "|---|---|---|---|"]
    for job, j in jobs.items():
        cells = []
        for v in (lambda r: ok(r.get("loop") or r.get("report") or []), lambda r: ok(r["run"])):
            k = lambda r: statistics.median(x["s"] for x in v(r)) if v(r) else 1e9
            s = k(j["rows"]["sangam"])
            rest = sorted((k(r), NAMES[n], n) for n, r in j["rows"].items() if n not in ("sangam", "ducktab"))
            if s == 1e9:
                cells.append("**fails**")
            elif not rest or rest[0][0] == 1e9:
                cells.append("no rival")
            else:
                b, who, n = rest[0]
                f = max(b / s, s / b)
                a, c = ([x["s"] for x in v(j["rows"][t])] for t in ("sangam", n))
                cells.append(f"level with {who}, {s * 1e3:.0f} against {b * 1e3:.0f} ms" if min(a) <= max(c) and min(c) <= max(a) and f < 1.25 else f"wins, {f:.1f}x faster than {who}" if s < b else f"**loses**, {f:.1f}x slower than {who}")
        if not ok(j["rows"]["sangam"].get("loop") or []):
            cells[0] += " (only the report was changed)"
        if "sangam" in outliers(j):
            cells[0] += "; its answer is wrong"
        out.append(f"| {TITLES[job]} | {'real' if j['real'] else 'generated'} | {cells[0]} | {cells[1]} |")
    return out


def swarm_table(d):
    out = []
    for job, what in (("table", "Each process asks for the ten highest places by a different column of the 98 MB CSV"), ("tree", "Each process counts a different word in the Linux kernel source")):
        rows = [r for r in d["rows"] if r["job"] == job]
        for cores in sorted({r["cores"] for r in rows}, key=lambda c: -c if c else -99):
            rs = [r for r in rows if r["cores"] == cores]
            ns = sorted({r["n"] for r in rs})
            out += [f"### {what}, {f'limited to {cores:g} of a core' if 0 < cores < 1 else f'limited to {cores:g} cores' if cores > 1 else 'limited to 1 core' if cores else 'all ' + str(d['cores']) + ' cores'}", "", "Seconds until the last answer, and in brackets the processor seconds of all processes together.", "",
                    "| Tool | " + " | ".join(f"{n} at once" for n in ns) + " |", "|---|" + "--:|" * len(ns)]
            def cell(t, n):
                s = next((r["samples"] for r in rs if r["tool"] == t and r["n"] == n), None)
                if not s:
                    return ""
                if "failed" in s[0]:
                    return f"{s[0]['failed']} failed"
                m = lambda k: statistics.median(x[k] for x in s)
                return f"{m('total'):.2f} ({m('cpu'):.1f})" + ("" if s[0]["agrees"] == n else " wrong answers")
            def order(t):
                s = [r["samples"][0]["total"] for r in rs if r["tool"] == t and r["n"] == ns[-1]]
                return s[0] if s else 1e9
            for t in sorted({r["tool"] for r in rs}, key=order):
                out.append(f"| {'**Sangam**' if t == 'Sangam' else t} | " + " | ".join(cell(t, n) for n in ns) + " |")
            out.append("")
    return out


def main():
    files = [json.load(open(p)) for p in sys.argv[1:]]
    runs, swarms = [f for f in files if "jobs" in f], [f for f in files if "rows" in f]
    d = runs[-1] | {"jobs": {}}
    for f in runs:
        for k, j in f["jobs"].items():
            if k in d["jobs"] and not any(r.get("loop") for r in j["rows"].values()):  # only runs with the input on disk: they join the others
                for t, r in j["rows"].items():
                    if t in d["jobs"][k]["rows"] and f["compiler"] == d["jobs"][k]["compiler"]:
                        d["jobs"][k]["rows"][t]["disk"] = r.get("disk", [])
                continue
            d["jobs"][k] = {"compiler": f["compiler"], "when": f["when"]} | j
    d["jobs"] = {k: d["jobs"][k] for k in TITLES if k in d["jobs"]}
    real = {k: v for k, v in d["jobs"].items() if v["real"]}
    gen = {k: v for k, v in d["jobs"].items() if not v["real"]}
    v = d["versions"]
    out = ["# Results", "", f"Measured on {d['cores']} cores of a virtual machine ({d['cpu']}). Each job names the compiler commit it ran with.",
           "All tools ran on that machine, with the same input, and printed the same answer unless it says otherwise. Times are medians in milliseconds, with the fastest and slowest run in brackets.",
           "\"Answer after an edit\" is what someone waits for after changing the program: building it again, where the language needs that, and running it. \"First run\" leaves building out.",
           "Before an edit every program has run once. Sangam keeps results and fields from that run on disk and uses them again; no other tool here keeps anything. Its first run starts with nothing kept, compiling included.",
           "The input is in memory already, except under \"input on disk\": there it was dropped from memory first, though file names and what the virtual machine's host remembers were not.",
           "Peak memory counts the parts of a file that a tool maps into memory, so tools that map files (Sangam, Rust, Go, Blood) look larger than tools that read them.",
           "`run.py` has the details. Losses and failures stay in.", ""]
    if missing := [t for t in list(TITLES) if t not in d["jobs"]]:
        out += [f"**Partial:** not in this round: {', '.join(missing)}.", ""]
    out += ["## Where Sangam stands", "", "Against the fastest other tool that starts from the raw file, on each job. Level means that some of either's runs overlap and the medians are within a quarter. \"After an edit\" is Sangam's best case: it still has what the first run of the program left on disk. The last column is without that.", ""] + standing(d["jobs"]) + [""]
    if real:
        out += ["## Real data", ""] + [l for k, j in real.items() for l in job_table(k, j)]
    for s in swarms:
        head = ["## Many agents at once", "", f"Compiler at commit `{s['compiler']}`, on the real data. `swarm.py` has the questions and programs.", "Every question is a new process, as when separate agents ask. Starting DuckDB takes most of the time of its loaded rows; one open DuckDB that all agents share would be faster, and isn't tried here.", ""]
        out += ([] if head[2] in out else head) + swarm_table(s)
    if gen:
        out += ["## Generated data and pure computing", "", "Made by `gen.py`, whose block of 60,000 records repeats, so these say less about real use.",
                "The computing jobs show what each compiler makes of plain code. Sangam's uses vector instructions by itself where it can; none of the C, Rust or Go programs does so by hand, and one tuned that way could be faster.", ""] + [l for k, j in gen.items() for l in job_table(k, j)]
    out += ["## Not measured", "",
            "- Compilers newer than the one named above. Work on Sangam went on after this round.",
            "- The Linux search with several processes on 2, 1 and a quarter of a core.",
            "- For the two generated jobs marked \"only the report was changed\", an edit of the loop that reads the file. `edits.py` has it, but it wasn't timed.",
            "- Any other machine. All of this comes from one virtual machine with 4 cores.", ""]
    out += ["## Versions", "", ", ".join(x if " " in x and "," not in k or "-" in x else f"{k} {x}" for k, x in v.items()) + ".", ""]
    open(f"{HERE}/RESULTS.md", "w").write("\n".join(out))


main()

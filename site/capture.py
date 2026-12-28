#!/usr/bin/env python3
"""Asks the real compiler what it says about the site's small programs, and keeps the answers in data/compiler.json.
Runs site/programs on the real files (bench/real/fetch.py gets them) and keeps what they print in data/examples.json.

    cargo build --release && python3 site/capture.py

Run it again when messages or the language change. The site's build only reads the file, so it needs no compiler.
"""
import json, os, re, statistics, subprocess, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
S = os.path.join(ROOT, "target/release/sangam")
WORK = os.path.join(ROOT, "skill/sangam")  # its data/ folder holds the small files that the examples read

# One loop, and lines to try in it. `after` is what the program prints once the loop is over.
RULE = [
    ("add", "by[r.service] += r.ms", "by = {}", "for s, ms in by.top(3): print(s, ms)"),
    ("max", "worst max= r.ms", "worst = 0.0", "print(worst)"),
    ("push", "if r.ms > 200: slow.append(r.service)", "slow = []", "print(len(slow), \"slow\")"),
    ("assign", "last = r.service", "last = \"\"", "print(last)"),
    ("read", "if n > 10: n += 1", "n = 0", "print(n)"),
    ("break", "if r.ms > 200: break", "", "print(\"done\")"),
    ("print", "print(r.service)", "", "print(\"done\")"),
]
FRONT = '''by = {}
flow r in json("crates.jsonl", {name, yanked = false}):
    by[r.name].versions += 1
    if r.yanked:
        by[r.name].yanked += 1
most = sorted(by.items(), key=lambda kv: -kv[1].yanked)
for name, v in most[:5]:
    print(name, v.yanked, v.versions)'''


def run(program, where, *options):
    p = subprocess.run([S, *options, "run", "-"], input=program, capture_output=True, text=True, cwd=where)
    clean = lambda t: t.replace("--> -:", "--> program:").rstrip()
    return p.returncode, clean(p.stdout), clean(p.stderr)


def main():
    out = {"compiler": subprocess.run(["git", "-C", ROOT, "log", "-1", "--format=%h", "--", "src"], capture_output=True, text=True).stdout.strip(), "date": time.strftime("%Y-%m-%d", time.gmtime()), "rule": []}
    for name, line, before, after in RULE:
        program = "\n".join(x for x in (before, 'flow r in json("data/app.jsonl", {service, ms: float}):', "    " + line, after) if x)
        code, o, e = run(program, WORK, "--no-cache")
        out["rule"].append({"id": name, "line": line, "program": program, "ok": code == 0, "says": o if code == 0 else e})
    times = []
    for _ in range(21):
        _, _, e = run(FRONT.replace("crates.jsonl", "data/app.jsonl").replace("{name, yanked = false}", "{service, slow = false}").replace("r.name", "r.service").replace("r.yanked", "r.slow"), WORK, "--no-cache", "--time")
        times.append(float(re.search(r"compile ([\d.]+) ms", e).group(1)))
    out["compile_ms"] = statistics.median(times)
    big = os.path.join(ROOT, "bench/data/real")
    old = os.path.join(HERE, "data/compiler.json")
    front = {"program": FRONT, "output": None}
    if os.path.exists(os.path.join(big, "crates.jsonl")):
        code, o, e = run(FRONT, big, "--no-cache")
        assert code == 0, e
        front["output"] = o
    elif os.path.exists(old):
        front["output"] = json.load(open(old))["front"]["output"]
    out["front"] = front
    # What `look` says about the big file: the fields of a record, without those nested in them, and the loop at the end.
    if os.path.exists(os.path.join(big, "crates.jsonl")):
        p = subprocess.run([S, "look", "crates.jsonl"], capture_output=True, text=True, cwd=big, check=True).stdout.rstrip()
        lines = p[: p.index("\nflow ")].rstrip().split("\n")
        kept = [l.rstrip() for l in lines if not l.startswith("   ")]
        out["look"] = {"output": "\n".join(kept), "left_out": len(lines) - len(kept)}
    elif os.path.exists(old):
        out["look"] = json.load(open(old))["look"]
    json.dump(out, open(old, "w"), indent=1, ensure_ascii=False)
    for r in out["rule"]:
        print("ok " if r["ok"] else "no ", r["line"], "\n   ", r["says"].splitlines()[0])
    print("compile", out["compile_ms"], "ms; front page output:", front["output"])


def examples():
    data = os.path.join(ROOT, "bench/data/real")
    if not all(os.path.exists(os.path.join(data, x)) for x in ("crates.jsonl", "covid.csv", "weblog.log", "linux/COPYING")):
        return print("site/programs not run: python3 bench/real/fetch.py gets their files")
    out = {}
    for p in sorted(os.listdir(os.path.join(HERE, "programs"))):
        program = open(os.path.join(HERE, "programs", p)).read()
        code, o, e = run(program, data, "--no-cache")
        assert code == 0, (p, e)
        out[p[:-4]] = {"program": program.rstrip(), "output": o}
    json.dump({"compiler": subprocess.run(["git", "-C", ROOT, "log", "-1", "--format=%h", "--", "src"], capture_output=True, text=True).stdout.strip(), "date": time.strftime("%Y-%m-%d", time.gmtime()), "programs": out}, open(os.path.join(HERE, "data/examples.json"), "w"), indent=1, ensure_ascii=False)
    print(len(out), "programs run on the real files")


main()
examples()

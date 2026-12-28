#!/usr/bin/env python3
"""Five ways in which a stored thing once gave a wrong answer, tried on the present compiler. Writes paper/data/store.json.

    cargo build --release && python3 paper/check_store.py      # about a minute, 600 MB in a temporary folder

Each case runs programs with a store of their own and compares the last answer with a run that uses no store. The first four
were found by an automated review (issues 2, 3, 4 and 8 of the repository), whose commands these follow.
"""
import gzip, json, os, random, re, shutil, subprocess, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
BIN = f"{ROOT}/target/release/sangam"
D = tempfile.mkdtemp(prefix="sangam-store-")
out = {}


def ask(store, p, *opt, bin=BIN, **env):
    o = subprocess.run([bin, *opt, "run", "-"], input=p, capture_output=True, text=True, cwd=D, env={**os.environ, "SANGAM_CACHE": f"{D}/{store}", **env})
    assert o.returncode == 0, o.stderr
    return o.stdout.strip(), o.stderr


def say(case, right, **more):
    out[case] = {"right": bool(right), **more}
    print(case, out[case], flush=True)


# Several compressed files at once, each with its name in every line.
os.mkdir(f"{D}/gz")
for k in range(24):
    r = random.Random(k)
    with gzip.open(f"{D}/gz/{k:02}.log.gz", "wt", 1) as f:
        f.write("".join(f"f{k:02} {r.getrandbits(60)}\n" for _ in range(100_000)))
time.sleep(2.5)
wrong = 0
for q in range(1, 7):
    p = f'var n = {{}}\nflow l in lines("gz/*.gz") {{ n[l.first(3)] += {q} }}\nprint(n.len(), [v for v in n.values() if v != 100000 * {q}].len())'
    wrong += ask("a", p)[0] != "24 0"
say("gzip", not wrong, wrong=wrong, asked=6)

# A changed CSV header, seen by a program that reads plain lines.
p = 'var n = 0\nflow l in lines("h.csv") { if l.matches(r"^[A-Z]+,") { n += 1 } }\nprint(n)'
for h in ("amount", "VOLUME"):
    with open(f"{D}/h.csv", "w") as f:
        f.write(f"{h},n\n" + "".join(f"n{i % 5},{i}\n" for i in range(2_000_000)))
    time.sleep(2.5)
    ask("b", f'var n = 0\nflow r in csv("h.csv", {{{h}, n: int}}) {{ n += r.n }}\nprint(n)')
    kept, fresh = ask("b", p)[0], ask("b", p, "--no-cache")[0]
say("header", kept == fresh, kept=kept, fresh=fresh)

# Two questions about a log with an int field, then one with float.
N = 33_000_000
with open(f"{D}/s.log", "w") as f:
    f.writelines(f"user{i % 5} {i % 7}.5\n" if i % 3 == 0 else f"user{i % 5} {i % 7}\n" for i in range(N))
time.sleep(2.5)
scan = lambda t, body: f'var n = 0\nflow r in scan("s.log", "{{who}} {{ms:{t}}}") {{ {body} }}\nprint(n)'
ask("c", scan("int", "n += r.ms")), ask("c", scan("int", "n max= r.ms"))
kept = int(ask("c", scan("float", "n += 1"))[0])
say("types", kept == N, kept=kept, fresh=N)

# Fields that another build of the compiler left behind must not be used. All of them would be, if any were.
for i in (1, 2, 3):
    e = ask("d", scan("float", f"if r.ms > {i} {{ n += 1 }}"), "--time")[1]
total, own = map(int, re.search(r"(\d+) chunks run, 0 reused, (\d+) from kept", e).groups())
assert own == total, e  # the third question of the same build finds everything
shutil.copy(BIN, f"{D}/other")
os.utime(f"{D}/other", (1e9, 1e9))
e = ask("d", scan("float", "if r.ms > 4 { n += 1 }"), "--time", bin=f"{D}/other")[1]
other = int(re.search(r"(\d+) from kept", e)[1])
say("build", other < total, chunks=total, taken=other)

# The same loop with a pattern that is made elsewhere in the program.
with open(f"{D}/words", "w") as f:
    f.write("ab 12\ncd 3\n" * 1000)
bad = 0
for x in (r"\d+", "[a-z]+", r"\d"):
    p = f'import re\npat = re.compile(r"{x}")\nn = {{}}\nflow l in lines("words"):\n    for x in pat.findall(l): n[x] += 1\nprint(n)'
    bad += ask("e", p, SANGAM_SHARE_ALL="1")[0] != ask("e", p, "--no-cache")[0]
say("pattern", not bad, wrong=bad, asked=3)

shutil.rmtree(D)
commit = subprocess.getoutput(f"git -C {ROOT} log -1 --format=%h -- src Cargo.toml")
json.dump({"when": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "compiler": commit, "cases": out}, open(f"{HERE}/data/store.json", "w"), indent=1)

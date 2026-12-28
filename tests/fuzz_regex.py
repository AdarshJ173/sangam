#!/usr/bin/env python3
"""Random patterns on random text: every match and every group must be what Python's `re` finds. `\\w` and
`\\b` go by ASCII letters, and an empty match right after another match isn't one, as in Go and Rust.

    python3 tests/fuzz_regex.py [patterns] [seed]
"""
import re._parser as sp
import json, os, random, re, signal, subprocess, sys, tempfile, warnings

SGM = os.environ.get("SANGAM") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "../target/release/sangam")
PROG = r'''struct Q { p: str, t: str, all: bool }
fn main(f: str) reads f {
    var out: [str] = []
    flow q in json(f, Q) {
        var o = ""
        if q.all { for m in q.t.find_all(q.p) { o += "<{m}>" } }
        for g in q.t.captures(q.p) { o += "({g})" }
        out.push(to_json("{q.t.matches(q.p)} {o}"))
    }
    for l in out { print(l) }
}
'''


def atom(r, deep, groups):
    k = r.random()
    if deep > 0 and k < 0.3:
        x = alt(r, deep - 1, groups)
        if r.random() < 0.6:
            groups[0] += 1
            return f"({x})"
        return f"(?:{x})"
    return r.choice(["a", "b", "ab", "1", "_", " ", "-", r"\w", r"\d", r"\s", r"\W", r"\D", "[ab1]", "[^a]", "[a-c_]", r"[\w-]", r"[^\s\"]", ".", "é", "[é-ü]", r"\.", "/"])


def seq(r, deep, groups):
    o = ""
    for _ in range(r.choice([1, 1, 2, 3, 4])):
        x = r.choice([r"\b", "^", "$", r"\B"]) if r.random() < 0.06 else atom(r, deep, groups)
        if r.random() < 0.4 and x not in (r"\b", "^", "$", r"\B"):
            if len(x) > 1 and x[0] not in "([\\" and x != "é":
                x = f"(?:{x})"
            x += r.choice(["*", "+", "?", "{2}", "{1,3}", "{0,2}"]) + r.choice(["", "", "?"])
        o += x
    return o


def alt(r, deep, groups):
    return "|".join(seq(r, deep, groups) for _ in range(r.choice([1, 1, 1, 2, 3])))


def nested(p):
    """Python keeps the group of an empty last round, others don't: leave out repeats of what can be empty."""
    def bad(t):
        for op, a in t:
            n = str(op)
            if n in ("MAX_REPEAT", "MIN_REPEAT"):
                if a[2].getwidth()[0] == 0 or bad(a[2]):
                    return True
            elif n == "SUBPATTERN" and bad(a[3]) or n == "BRANCH" and any(bad(x) for x in a[1]):
                return True
        return False
    return bad(sp.parse(p))


def stop(*_):
    raise TimeoutError


if __name__ == "__main__":
    warnings.simplefilter("ignore")
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 3000
    signal.signal(signal.SIGALRM, stop)
    r = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 0)
    qs, want = [], []
    while len(qs) < count:
        g = [0]
        p = alt(r, 2, g)
        if nested(p):
            continue
        full = sp.parse(p).getwidth()[0] > 0
        for _ in range(3):
            t = "".join(r.choice(["a", "b", "ab", "1", "12", "_", " ", "-", "c", "é", "ö", "/", ".", '"', "aab"]) for _ in range(r.choice([0, 1, 3, 8, 20, 60])))
            if not t and r"\B" in p:
                continue  # Python finds no `\B` in empty text, later versions do.
            c = re.compile(p, re.ASCII)
            # Python can take for ever where Sangam can't.
            signal.setitimer(signal.ITIMER_REAL, 0.05)
            try:
                o = "".join(f"<{(m.group(1) if c.groups == 1 else m.group()) or ''}>" for m in c.finditer(t)) if full else ""
                m = c.search(t)
                signal.setitimer(signal.ITIMER_REAL, 0)
            except TimeoutError:
                continue
            o += "".join(f"({x or ''})" for x in (m.group(), *m.groups())) if m else ""
            qs.append({"p": p, "t": t, "all": full})
            want.append(f"{'true' if m else 'false'} {o}")
    d = tempfile.mkdtemp(prefix="sangam-regex-")
    open(f"{d}/q.jsonl", "w").write("".join(json.dumps(q) + "\n" for q in qs))
    open(f"{d}/q.sgm", "w").write(PROG)
    x = subprocess.run([SGM, "run", "--no-cache", f"{d}/q.sgm", f"{d}/q.jsonl"], capture_output=True, text=True)
    got = [json.loads(l) for l in x.stdout.splitlines()]
    if x.returncode or len(got) != len(want):
        sys.exit(f"exit code {x.returncode}, {len(got)} of {len(want)} lines ({d})\n{x.stderr[:600]}")
    bad = [(q, w, g) for q, w, g in zip(qs, want, got) if w != g]
    for q, w, g in bad[:6]:
        print(json.dumps(q, ensure_ascii=False), "\n   Python:", w[:200], "\n   Sangam:", g[:200])
    print(f"{len(qs)} searches, {len(bad)} differ; {sum(w[0] == 't' for w in want)} matched")
    sys.exit(len(bad) > 0)

#!/usr/bin/env python3
"""Random numeric flows: the vector and the scalar version must agree on every bit and every error.

    python3 tests/fuzz_flows.py [programs] [seed]
"""
import concurrent.futures as cf, os, random, re, subprocess, sys, tempfile

SGM = os.environ.get("SANGAM") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "../target/release/sangam")


class Gen:
    def __init__(s, seed):
        s.r = random.Random(seed)
        s.n = 0
        s.depth = 0

    def name(s):
        s.n += 1
        return f"v{s.n}"

    def pick(s, vs, ty):
        c = [v for v, t, _ in vs if t == ty]
        return s.r.choice(c) if c else None

    def int(s, vs, d=0):
        r = s.r
        k = r.random()
        if d > 3 or k < 0.35:
            return s.pick(vs, "int") if r.random() < 0.75 else str(r.choice([0, 1, 2, 3, 5, 7, 8, 10, 63, 100] * 3 + [1000003, 4611686018427387904, 9007199254740993]))
        a, b = s.int(vs, d + 1), s.int(vs, d + 1)
        if k < 0.6:
            return f"({a} {r.choice('+-')} {b})"
        if k < 0.68:
            return f"({a} * {r.choice([b, '3', '7', '-5', '8', '12'])})"
        if k < 0.76:
            b = r.choice(['2', '7', '16', '13', '1000', 'n', b])
            return f"int({a} / {b})" if r.random() < 0.5 else f"({a} % {b})"
        if k < 0.82:
            return f"({a} {r.choice(['&', '|', '^'])} {b})"
        if k < 0.86:
            return f"({a} {r.choice(['<<', '>>'])} {r.choice(['1', '5', b])})"
        if k < 0.9:
            return f"{r.choice(['min', 'max'])}({a}, {b})"
        if k < 0.92:
            return f"abs({a})"
        if k < 0.96:
            return f"(if {s.bool(vs, d + 1)} {{ {a} }} else {{ {b} }})"
        return s.index(vs, d, "ia")

    def index(s, vs, d, arr):
        r = s.r
        i = s.pick(vs, "int")
        e = r.choice([i] * (r.random() < 0.2) + [ f"abs({i} % m)", f"abs({s.int(vs, d + 2)} % m)", f"abs({i}) % m", f"(i + 3) % m", f"max(0, min({i}, m - 1))"])
        return f"{arr}[{e}]"

    def float(s, vs, d=0):
        r = s.r
        k = r.random()
        if d > 3 or k < 0.35:
            return s.pick(vs, "float") if r.random() < 0.7 else r.choice(["0.0", "1.0", "0.5", "-2.25", "1e300", "3.7"])
        a, b = s.float(vs, d + 1), s.float(vs, d + 1)
        if k < 0.7:
            return f"({a} {r.choice('+-*/')} {b})"
        if k < 0.76:
            return f"{r.choice(['sqrt', 'abs', 'floor', 'ceil', 'round'])}({a})"
        if k < 0.82:
            return f"{r.choice(['min', 'max'])}({a}, {b})"
        if k < 0.9:
            return f"float({s.int(vs, d + 1)})"
        if k < 0.94:
            return f"(if {s.bool(vs, d + 1)} {{ {a} }} else {{ {b} }})"
        return s.index(vs, d, "fa")

    def bool(s, vs, d=0):
        r = s.r
        k = r.random()
        if k < 0.1 and s.pick(vs, "bool"):
            return s.pick(vs, "bool")
        if k < 0.6 or d > 3:
            return f"{s.int(vs, d + 2)} {r.choice(['==', '!=', '<', '<=', '>', '>='])} {s.int(vs, d + 2)}"
        if k < 0.8:
            return f"{s.float(vs, d + 2)} {r.choice(['==', '!=', '<', '<=', '>', '>='])} {s.float(vs, d + 2)}"
        if k < 0.85:
            return "(" + s.index(vs, d, "ba") + ")"
        if k < 0.9:
            return f"!({s.bool(vs, d + 1)})"
        return f"({s.bool(vs, d + 1)} {r.choice(['&&', '||'])} {s.bool(vs, d + 1)})"

    def expr(s, vs, ty):
        return getattr(s, ty)(vs)

    def block(s, vs, ind, loop, top):
        r = s.r
        vs = list(vs)
        out = []
        for _ in range(r.randint(3, 7) if ind == 2 else r.randint(1, 3)):
            k = r.random()
            p = "    " * ind
            if k < 0.3:
                ty = r.choice(["int", "int", "float", "float", "bool"])
                v = s.name()
                mut = r.random() < 0.6
                out.append(f"{p}{'var' if mut else 'let'} {v} = {s.expr(vs, ty)}")
                vs.append((v, ty, mut))
            elif k < 0.55:
                m = [(v, t) for v, t, mu in vs if mu]
                if m:
                    v, t = r.choice(m)
                    op = "=" if t == "bool" else r.choice(["=", "=", "+=", "-=", "max="] + (["*=", "/="] if t == "float" else []))
                    out.append(f"{p}{v} {op} {s.expr(vs, t)}")
            elif k < 0.7:
                out.append(f"{p}if {s.bool(vs)} {{")
                out += s.block(vs, ind + 1, loop, top)
                if r.random() < 0.4:
                    out.append(f"{p}}} else {{")
                    out += s.block(vs, ind + 1, loop, top)
                out.append(p + "}")
            elif k < 0.78 and s.depth < 2:
                s.depth += 1
                v = s.name()
                if r.random() < 0.5:
                    hi = r.choice(["3", "n % 5", s.pick(vs, "int") + " % 7"])
                    out.append(f"{p}for {v} in 0..{hi} {{")
                    out += s.block(vs + [(v, "int", False)], ind + 1, True, top)
                else:
                    out.append(f"{p}var {v} = 0")
                    out.append(f"{p}while {v} < {r.choice(['4', 'n % 6', s.pick(vs, 'int') + ' % 9'])}{r.choice(['', ' && ' + s.bool(vs)])} {{")
                    out.append(f"{p}    {v} += 1")
                    out += s.block(vs + [(v, "int", False)], ind + 1, True, top)
                out.append(p + "}")
                s.depth -= 1
            elif k < 0.82 and ind > 2:
                out.append(p + r.choice(["continue"] + (["break"] if loop else [])))
                break
            else:
                a = r.choice(["cnt", "cnt", "sum", "hi", "lo", "bits", "any", "all", "fhi"])
                if a in ("cnt", "sum"):
                    out.append(f"{p}{a} += {s.int(vs) if a == 'sum' else r.choice(['1', s.int(vs) + ' % 100'])}")
                elif a in ("hi", "lo"):
                    out.append(f"{p}{a} {'max' if a == 'hi' else 'min'}= {s.int(vs)}")
                elif a == "bits":
                    out.append(f"{p}bits |= {s.int(vs)}")
                elif a == "fhi":
                    out.append(f"{p}fhi max= {s.float(vs)}")
                else:
                    out.append(f"{p}{a} {'|=' if a == 'any' else '&='} {s.bool(vs)}")
        if ind == 2:
            s.seen = vs
        return out

    def program(s):
        r = s.r
        o = ["fn sq(x: int) -> int { return x * x }", "fn clip(x: float, y: float) -> float {", "    if x < y { return y }", "    if x > 100.0 { return 100.0 }", "    return x + y", "}", "fn main() {"]
        n, m = r.choice([1, 5, 9, 37, 100, 333]), r.choice([1, 8, 50, 200])
        o += [f"    let n = {n}", f"    let m = {m}", f"    let ia = [i * 7919 % 211 - 100 for i in 0..{m}]", f"    let fa = [float(i * 31 % 17) - 8.5 for i in 0..{m}]", f"    let ba = [i % 3 == 0 for i in 0..{m}]"]
        o += ["    var cnt = 0", "    var sum = 0", "    var hi = 0", "    var lo = 0", "    var bits = 0", "    var fhi = 0.0", "    var fsum = 0.0", "    var any = false", "    var all = true"]
        count = r.choice(["n", "n * m", "n * n", "2000"])
        base = r.choice(["0", "0", "0", "3", "-7"])
        o += [f"    var out = [0; max(0, {count})]", f"    var fout = [0.5; max(0, {count})]", f"    var bout = [false; max(0, {count})]", f"    flow i in {base}..{count} {{"]
        vs = [("i", "int", False), ("i", "int", False), ("n", "int", False), ("m", "int", False)]
        if r.random() < 0.6:
            d = r.choice(["n", "m", "100"])
            o += [f"        let q = int(i / {d})", f"        let c = i % {d}"]
            vs += [("q", "int", False), ("c", "int", False)]
        if r.random() < 0.2:
            # Numbers near the limits, so that some lanes overflow and others don't.
            o.append(f"        let big = {r.choice(['i * 27670116110564327', '9223372036854775000 + i % 900', '-9223372036854775000 - i % 850', '(i % 9 - 4) * 2305843009213693951'])}")
            vs += [("big", "int", False)] * 2
        o.append("        let f0 = float(i) * 0.25")
        vs.append(("f0", "float", False))
        if r.random() < 0.3:
            o.append("        let s0 = sq(i % 50) + 1")
            o.append("        let c0 = clip(f0, 7.5)")
            vs += [("s0", "int", False), ("c0", "float", False)]
        body = s.block(vs, 2, False, True)
        o += body
        # Everything computed shows in the output.
        vs = s.seen
        of = lambda t: [v for v, x, _ in vs if x == t]
        if r.random() < 0.5:
            o.append(f"        fsum += {s.float(vs)}")
        if base == "0":
            o.append(f"        out[i] = {' ^ '.join(of('int'))}")
            o.append(f"        fout[i] = {' + '.join(of('float'))}")
            if of("bool"):
                o.append(f"        bout[i] = {' == '.join(f'({v})' for v in of('bool')[:2])}")
        else:
            o.append(f"        bits |= {' ^ '.join(of('int'))}")
        o += ["    }", '    print("{cnt} {sum} {hi} {lo} {bits} {fhi} {fsum} {any} {all}")', "    print(out)", "    print(fout)", "    print(bout)", "}"]
        return "\n".join(o) + "\n"


def one(seed):
    src = Gen(seed).program()
    f = f"{TMP}/{seed}.sgm"
    open(f, "w").write(src)
    res, wide = [], (0, 0)
    for env in ({}, {"SANGAM_NO_AVX512": "1"}):
        try:
            r = subprocess.run([SGM, "run", "--time", "--no-cache", "--threads", "1" if seed % 3 == 0 else "4", f], capture_output=True, env={**os.environ, **env}, timeout=20)
            # The last line but the errors says how many chunks the vector version finished.
            err = [l for l in r.stderr.decode().splitlines() if not l.startswith("compile ")]
            t = re.search(r"; (\d+) chunks run, \d+ reused, .*?(\d+) in vectors", r.stderr.decode())
            if t and not env:
                wide = (int(t[2]), int(t[1]))
            res.append((r.returncode, r.stdout, "\n".join(err)))
        except subprocess.TimeoutExpired:
            res.append(("timeout", b"", ""))
    bad = res[0] != res[1] or res[0][0] not in (0, 101, 1)
    if not bad:
        os.unlink(f)
    return seed, bad, res, wide


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 500
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    TMP = tempfile.mkdtemp(prefix="sangam-fuzz-")
    done = {}
    some = whole = 0
    fails = 0
    with cf.ThreadPoolExecutor(os.cpu_count()) as ex:
        for seed, bad, res, wide in ex.map(one, range(first, first + count)):
            done[res[0][0]] = done.get(res[0][0], 0) + 1
            some += wide[0] > 0
            whole += wide[0] > 0 and wide[0] == wide[1]
            if bad:
                fails += 1
                if fails <= 3:
                    print(f"seed {seed} differs ({TMP}/{seed}.sgm)")
                    for r in res:
                        print("  ", r[0], r[1][:150], r[2][:400])
    print(f"{count} programs, {fails} differ; exit codes {done}; the vector version ran some chunks in {some}, all in {whole}")
    # A program that the compiler turns down tests nothing. The language has changed under this script before.
    if done.get(1, 0) * 5 > count:
        print(f"{done[1]} of {count} programs don't compile: bring the generator up to date")
        fails += 1
    if count >= 100 and not some:
        print("no chunk ran in vectors, or the timing line reads differently now")
        fails += 1
    sys.exit(fails > 0)

#!/usr/bin/env python3
"""An independent judge for the random programs of `fuzz_flows.py`: that script compares Sangam with itself, so a
mistake made before the vector and the scalar version part ways shows in neither. Here each program is also turned
into Python, whose whole numbers are made to stop where 64 bits end, and the results must agree: every element of
the three arrays to the last bit, every total of whole numbers, and whether the program stops with an error.

    python3 tests/fuzz_judge.py [programs] [seed]

Not judged: programs that don't compile, those of over 4,000 iterations, the largest float where a NaN was among
them (which one wins depends on the order), and sums of floats closer than to 9 digits.
"""
import concurrent.futures as cf, math, os, re, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fuzz_flows import Gen, SGM


class Stop(Exception):
    pass


def fit(x):
    if not -1 << 63 <= x < 1 << 63:
        raise Stop
    return I(x)


def wrap(x):
    return I((x + (1 << 63)) % (1 << 64) - (1 << 63))


def fdiv(a, b):
    if b == 0:
        return math.nan if a == 0 or a != a else math.copysign(math.inf, a) * math.copysign(1, b)
    try:
        return a / b
    except OverflowError:
        return math.copysign(math.inf, a) * math.copysign(1, b)


class I(int):
    """A 64-bit whole number; with a float it becomes one."""
    def _op(whole, real):
        def f(a, b):
            b = to_int(b) if isinstance(b, W) else b
            return whole(int(a), int(b)) if isinstance(b, I) else real(F(int(a)), F(b))
        return f
    __add__ = _op(lambda a, b: fit(a + b), lambda a, b: a + b)
    __sub__ = _op(lambda a, b: fit(a - b), lambda a, b: a - b)
    __mul__ = _op(lambda a, b: fit(a * b), lambda a, b: a * b)
    __truediv__ = _op(lambda a, b: Q(a, b), lambda a, b: a / b)

    def __mod__(a, b):
        if b == 0:
            raise Stop
        return I(int(a) % int(b))

    __and__ = lambda a, b: I(int(a) & int(b))
    __or__ = lambda a, b: I(int(a) | int(b))
    __xor__ = lambda a, b: I(int(a) ^ int(b))
    __lshift__ = lambda a, b: wrap(int(a) << (int(b) & 63))
    __rshift__ = lambda a, b: I(int(a) >> (int(b) & 63))
    __neg__ = lambda a: fit(-int(a))
    __hash__ = int.__hash__


class F(float):
    def _op(f, name):
        def g(a, b):
            if isinstance(a, W) and isinstance(b, (W, I)):
                return getattr(to_int(a), name)(to_int(b))
            return F(f(float(a), float(b)))
        return g
    __add__ = _op(lambda a, b: a + b, "__add__")
    __sub__ = _op(lambda a, b: a - b, "__sub__")
    __truediv__ = _op(fdiv, "__truediv__")
    __mul__ = _op(lambda a, b: a * b, "__mul__")
    __neg__ = lambda a: F(-float(a))


class W(F):
    """What `round` gives: a whole number, but where a float is wanted it needn't fit in 64 bits."""


class Q(F):
    """One whole number divided by another: a float, unless `int` asks for the whole part."""
    def __new__(cls, a, b):
        q = F.__new__(cls, fdiv(float(a), float(b)))
        q.whole = a, b
        return q


class A(list):
    def __getitem__(s, i):
        if not 0 <= i < len(s):
            raise Stop
        return list.__getitem__(s, i)


def to_int(x):
    if isinstance(x, Q):
        a, b = x.whole
        if b == 0:
            raise Stop
        return fit(abs(a) // abs(b) * (1 if (a < 0) == (b < 0) else -1))
    if isinstance(x, I):
        return x
    if x != x or abs(x) == math.inf:
        raise Stop
    return fit(math.trunc(float(x)))


def whole(f, kind=F):
    return lambda x: kind(math.copysign(f(float(x)), x) if math.isfinite(x) else x)


def pair(a, b):
    return (to_int(a), to_int(b)) if isinstance(a, (I, W)) and isinstance(b, (I, W)) else (F(a), F(b))


def least(a, b):
    a, b = pair(a, b)
    return a if a < b else b


def most(a, b):
    a, b = pair(a, b)
    return a if a > b else b


def clip(x, y):
    x, y = F(x), F(y)
    return y if x < y else F(100.0) if x > 100.0 else x + y


NAMES = {"settle": lambda x: to_int(x) if isinstance(x, W) else x, "I": I, "F": F, "A": A, "int": to_int, "float": F, "min": least, "max": most, "sq": lambda x: x * x, "clip": clip,
         "abs": lambda x: fit(abs(int(to_int(x)))) if isinstance(x, (I, W)) else F(abs(float(x))), "sqrt": lambda x: F(math.sqrt(x)) if x >= 0 else F(math.nan if x != 0 else x),
         "floor": whole(math.floor), "ceil": whole(math.ceil), "round": whole(round, W), "math": math, "Stop": Stop}


def expr(s):
    """Sangam's words for an expression in Python's: `(if c { a } else { b })`, `&&`, numbers of the types above."""
    out, i = "", 0
    while i < len(s):
        if s.startswith("(if ", i):
            parts, at, depth, i = [], i + 4, 0, i + 4
            while len(parts) < 3:
                c = s[i]
                depth += c in "([" or c == "{"
                depth -= c in ")]" or c == "}"
                if c == "{" and depth == 1 or c == "}" and depth == 0:
                    if s[at:i].strip() != "else":
                        parts.append(expr(s[at:i]))
                    at = i + 1
                i += 1
            assert s[i] == ")", s
            i += 1
            out += f"(({parts[1]}) if ({parts[0]}) else ({parts[2]}))"
            continue
        m = re.compile(r"\d+\.\d+|\d+e\d+|\d+|[A-Za-z_]\w*|&&|\|\||!=|.").match(s, i)
        t = m[0]
        i = m.end()
        if re.fullmatch(r"\d+", t):
            t = f"I({t})"
        elif t[0].isdigit():
            t = f"F({t})"
        out += {"&&": " and ", "||": " or ", "!": " not ", "true": "True", "false": "False"}.get(t, t)
    return out.strip()


def python(src):
    """The program as Python, or None if it is too long to be worth it."""
    n, m = int(re.search(r"let n = (\d+)", src)[1]), int(re.search(r"let m = (\d+)", src)[1])
    base, count = re.search(r"flow i in (-?\d+)\.\.(.*?) \{", src).groups()
    if eval(count, {"n": n, "m": m}) > 4000:
        return None
    o = [f"n, m = I({n}), I({m})", f"ia = A(I(i * 7919 % 211 - 100) for i in range({m}))", f"fa = A(F((i * 31 % 17) - 8.5) for i in range({m}))", f"ba = A(i % 3 == 0 for i in range({m}))",
         "cnt = sum = hi = lo = bits = I(0)", "fhi, fsum, any, all, nan = F(0.0), F(0.0), False, True, False", f"size = {count}", "out, fout, bout = [I(0)] * size, [F(0.5)] * size, [False] * size",
         f"for i in range({base}, {count}):", "    i = I(i)"]
    lines = src.split("\n")
    body = lines[next(k for k, l in enumerate(lines) if l.startswith("    flow ")) + 1:]
    for l in body:
        ind, t = l[4:len(l) - len(l.lstrip())], l.strip()
        if l == "    }":
            break
        if t in ("}", ""):
            continue
        if t == "} else {":
            o += [ind + "else:", ind + "    pass"]
        elif x := re.fullmatch(r"(if|while) (.*) \{", t):
            o += [f"{ind}{x[1]} {expr(x[2])}:", ind + "    pass"]
        elif x := re.fullmatch(r"for (\w+) in 0\.\.(.*) \{", t):
            o += [f"{ind}for {x[1]} in map(I, range({expr(x[2])})):", ind + "    pass"]
        elif t in ("break", "continue"):
            o.append(ind + t)
        else:
            x = re.fullmatch(r"(?:let |var )?([\w\[\]]+) (max|min|[-+*/|&])?= (.*)", t)
            name, op, e = x[1], x[2], expr(x[3])
            if name == "fhi":
                o.append(f"{ind}nan |= (t := F({e})) != t")
                e = "t"
            if op in ("max", "min"):
                e = f"{op}({name}, {e})"
            elif op and name in ("any", "all"):
                # Both sides are always worked out.
                e = f"[{e}, {name}]"
                e = f"True in {e}" if op == "|" else f"False not in {e}"
            elif op:
                e = f"{name} {op} ({e})"
            o.append(f"{ind}{name} = {'F' if name in ('fout[i]', 'fsum', 'fhi') else 'settle' if t[:4] in ('let ', 'var ') else ''}({e})")
    return "\n".join(o)


def judge(src):
    scope = dict(NAMES)
    try:
        exec(python(src), scope)
    except Stop:
        return None
    s = scope
    return [s["cnt"], s["sum"], s["hi"], s["lo"], s["bits"], None if s["nan"] else s["fhi"], s["fsum"], s["any"], s["all"]], s["out"], s["fout"], s["bout"]


def value(t):
    return {"true": True, "false": False}.get(t) if t in ("true", "false") else float(t) if re.search(r"[.eEnN]", t) else int(t)


def same(a, b):
    return a == b and (a != 0 or math.copysign(1, a) == math.copysign(1, b)) or a != a and b != b


def one(seed):
    src = Gen(seed).program()
    if python(src) is None:
        return seed, "long", ""
    f = f"{TMP}/{seed}.sgm"
    # An array prints as JSON does, which has no word for what isn't a number.
    open(f, "w").write(src.replace("    print(fout)", '    print("[" + ",".join(["{x}" for x in fout]) + "]")'))
    r = subprocess.run([SGM, "run", "--no-cache", f], capture_output=True, text=True, timeout=20)
    if r.returncode == 1:
        return seed, "not compiled", ""
    want = judge(src)
    if want is None or r.returncode:
        ok = want is None and r.returncode == 101
        return seed, "stopped" if ok else "bad", f"exit code {r.returncode}, Python {'stops' if want is None else 'goes on'}\n{r.stderr[:300]}"
    l = r.stdout.split("\n")
    totals = [value(x) for x in l[0].split(" ")]
    for name, a, b in zip(("out", "fout", "bout"), [[value(x) for x in y[1:-1].split(",") if x] for y in l[1:4]], want[1:]):
        for i, (x, y) in enumerate(zip(a, b, strict=True)):
            if not (same(x, float(y)) if name == "fout" else x == y):
                return seed, "bad", f"{name}[{i}] is {x}, Python has {y!r}"
    for name, x, y in zip(("cnt", "sum", "hi", "lo", "bits", "fhi", "fsum", "any", "all"), totals, want[0]):
        near = name == "fsum" and (not math.isfinite(x) or not math.isfinite(y) or math.isclose(x, y, rel_tol=1e-9, abs_tol=1e-9 * sum(abs(v) for v in want[2] if math.isfinite(v)) + 1e-9))
        if y is not None and not near and x != y:
            return seed, "bad", f"{name} is {x}, Python has {y!r}"
    return seed, "agree", ""


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 400
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    TMP = tempfile.mkdtemp(prefix="sangam-judge-")
    done = {}
    with cf.ProcessPoolExecutor(os.cpu_count()) as ex:
        for seed, what, why in ex.map(one, range(first, first + count), chunksize=8):
            done[what] = done.get(what, 0) + 1
            if what == "bad" and done[what] <= 4:
                print(f"seed {seed}: {why}\n   {TMP}/{seed}.sgm")
    print(f"{count} programs: {done}")
    if done.get("agree", 0) + done.get("stopped", 0) < count // 3:
        sys.exit("too few programs were judged")
    sys.exit("bad" in done)

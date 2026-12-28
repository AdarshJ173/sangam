#!/usr/bin/env python3
"""Random CSV files, many of them broken: the indexed reader and the byte-by-byte one must agree on
every value and every error, on every kind of processor.

    python3 tests/fuzz_csv.py [files] [seed]
"""
import concurrent.futures as cf, os, random, subprocess, sys, tempfile

SGM = os.environ.get("SANGAM") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "../target/release/sangam")
MODES = [{"SANGAM_SLOW_CSV": "1"}, {}, {"SANGAM_NO_AVX512": "1"}, {"SANGAM_NO_AVX512": "1", "SANGAM_NO_AVX2": "1"}]


def text(r, sep, odd):
    k = r.random()
    w = "".join(r.choice("abcxyz 0159-._/é") for _ in range(r.choice([0, 1, 3, 5, 8, 20, 70])))
    if k < 0.7:
        return w
    if k < 0.95 or not odd:
        return '"' + w + r.choice(["", sep, '""', "\n", sep + '""' + sep, "\r\n"]) + w[:3] + '"'
    return r.choice([w + '"', '"' + w, '"' + w + '"x', "a" + '"b"', '""' + w, '"'])


def number(r, ty, odd):
    k = r.random()
    if odd and k < 0.02:
        return r.choice(["", " 5", "5 ", "1e3", "+4", "0x1", "--1", ".", "5.", ".5", "1.2.3", "99999999999999999999", "nan", '"7"', '""'])
    v = r.choice([r.randrange(10), r.randrange(1000), r.randrange(10**8), r.randrange(10**15)]) * r.choice([1, 1, 1, -1])
    return str(v) if ty == "int" else r.choice([str(v), f"{v / 1000:.3f}", f"{v}.{r.randrange(100)}", f"{r.random()}", f"{r.expovariate(0.02):.2f}"])


def one(seed):
    r = random.Random(seed)
    sep = r.choice([",", ",", ",", "\t", ";", "|"])
    n = r.choice([1, 2, 3, 6, 12, 40, 90]) if sep == "," else r.choice([2, 5, 20])
    tys = [r.choice(["str", "str", "int", "float", "junk", "junk"]) for _ in range(n)]
    want = [i for i in range(n) if tys[i] != "junk"][: r.choice([1, 3, 8])] or [0]
    for i in want:
        tys[i] = "str" if tys[i] == "junk" else tys[i]
    odd = r.random() < 0.4
    nl = r.choice(["\n", "\n", "\r\n"])
    rows = []
    for _ in range(r.choice([0, 1, 5, 60, 700])):
        c = []
        for i, t in enumerate(tys):
            if t in ("int", "float"):
                c.append(number(r, t, odd) if r.random() > 0.05 or i not in want else "")
            else:
                c.append(text(r, sep, odd) if r.random() < 0.7 else "")
        if odd and r.random() < 0.003:
            c = c[:-1] if r.random() < 0.5 else c + ["1"]
        rows.append(sep.join(c) + ("" if r.random() > 0.02 else nl))
    data = sep.join(f"c{i}" for i in range(n)) + nl + nl.join(rows) + r.choice([nl, ""])
    order = want[:]
    r.shuffle(order)
    zero = {"str": '"-"', "int": "7", "float": "0.5"}
    fields = ", ".join(f"c{i}: {tys[i]}" + (f" = {zero[tys[i]]}" if r.random() < 0.9 else "") for i in order)
    skip = ", skip: true" if r.random() < 0.3 else ""
    src = f"struct R {{ {fields} }}\nfn main(f: str) reads f {{\n    var out: [str] = []\n    flow r in csv(f, R{skip}) {{\n        out.push(\"" + "|".join(f"{{r.c{i}}}" for i in order) + '")\n    }\n    for l in out { print("[{l}]") }\n    print(out.len())\n}\n'
    d, p = f"{TMP}/{seed}.csv", f"{TMP}/{seed}.sgm"
    open(d, "w", newline="").write(data)
    open(p, "w").write(src)
    res = []
    for m in MODES:
        x = subprocess.run([SGM, "run", "--no-cache", p, d], capture_output=True, env={**os.environ, **m}, timeout=20)
        res.append((x.returncode, x.stdout, x.stderr))
    bad = any(x != res[0] for x in res) or res[0][0] not in (0, 101)
    if not bad:
        os.unlink(d)
        os.unlink(p)
    return seed, bad, res


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 500
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    TMP = tempfile.mkdtemp(prefix="sangam-csv-")
    fails, codes = 0, {}
    with cf.ThreadPoolExecutor(os.cpu_count()) as ex:
        for seed, bad, res in ex.map(one, range(first, first + count)):
            codes[res[0][0]] = codes.get(res[0][0], 0) + 1
            if bad:
                fails += 1
                if fails <= 3:
                    print(f"seed {seed} differs ({TMP}/{seed}.csv)")
                    for x in res:
                        print("  ", x[0], x[1][-120:], x[2][:300])
    print(f"{count} files, {fails} differ; exit codes {codes}")
    sys.exit(fails > 0)

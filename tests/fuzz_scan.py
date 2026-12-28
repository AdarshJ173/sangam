#!/usr/bin/env python3
"""Random `scan` patterns and lines, many of them not matching: the reader that works on bit masks and
the byte-by-byte one must agree, on every kind of processor.

    python3 tests/fuzz_scan.py [files] [seed]
"""
import concurrent.futures as cf, os, random, subprocess, sys, tempfile

SGM = os.environ.get("SANGAM") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "../target/release/sangam")
MODES = [{"SANGAM_SLOW_CSV": "1"}, {}, {"SANGAM_NO_AVX512": "1"}, {"SANGAM_NO_AVX512": "1", "SANGAM_NO_AVX2": "1"}]


def one(seed):
    r = random.Random(seed)
    n = r.choice([1, 2, 3, 5, 8])
    seps = [r.choice([" ", " ", " - ", '"', '\\" ', "] ", ":", ", ", "|", "=>", "1", " key=", "--- longer text ---", " [", ".", "e"]) for _ in range(n)]
    tys = [r.choice(["str", "str", "int", "float", ""]) for _ in range(n)]
    lead, tail = r.choice(["", "", "", "> ", "["]), r.random() < 0.7
    pat = lead
    for i in range(n):
        pat += ("{}" if not tys[i] else f"{{f{i}{'' if tys[i] == 'str' else ':' + tys[i]}}}") + (seps[i] if i + 1 < n or not tail else "")
    raw = [s.replace('\\"', '"') for s in seps]
    rows = []
    for _ in range(r.choice([1, 20, 400])):
        l = lead if r.random() < 0.97 else "x"
        for i in range(n):
            t = tys[i]
            if t == "int":
                l += str(r.choice([r.randrange(9), r.randrange(10**5), -r.randrange(100), r.randrange(10**12)])) if r.random() < 0.97 else r.choice(["", "x", "5 "])
            elif t == "float":
                l += r.choice([f"{r.random() * 100:.3f}", str(r.randrange(99)), f"{r.random()}", "-1.5", "2e3"]) if r.random() < 0.97 else "."
            else:
                l += "".join(r.choice("abc -\"].:x1é") for _ in range(r.choice([0, 1, 4, 9, 30, 70, 150])))
            l += (raw[i] if i + 1 < n or not tail else "") if r.random() < 0.98 else ""
        rows.append(l + (r.choice(["", " ", "zz"]) if r.random() < 0.05 else "") + ("\r" if r.random() < 0.1 else ""))
    got = [i for i in range(n) if tys[i]]
    if not got:
        return seed, False, [(0, b"", b"")]
    show = "|".join(f"{{r.f{i}}}" for i in got)
    src = f'fn main(f: str) reads f {{\n    var out: [str] = []\n    flow r in scan(f, "{pat}") {{ out.push("{show}") }}\n    for l in out {{ print("<{{l}}>") }}\n    print(out.len())\n}}\n'.replace("{{l}}", "{l}")
    d, p = f"{TMP}/{seed}.txt", f"{TMP}/{seed}.sgm"
    open(d, "w", newline="").write("\n".join(rows) + r.choice(["", "\n"]))
    open(p, "w").write(src)
    res = []
    for m in MODES:
        x = subprocess.run([SGM, "run", "--no-cache", p, d], capture_output=True, env={**os.environ, **m}, timeout=20)
        res.append((x.returncode, x.stdout, x.stderr))
    bad = any(x != res[0] for x in res) or res[0][0] not in (0, 1)
    if not bad:
        os.unlink(d)
        os.unlink(p)
    return seed, bad, res


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 500
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    TMP = tempfile.mkdtemp(prefix="sangam-scan-")
    fails, codes, lines = 0, {}, 0
    with cf.ThreadPoolExecutor(os.cpu_count()) as ex:
        for seed, bad, res in ex.map(one, range(first, first + count)):
            codes[res[0][0]] = codes.get(res[0][0], 0) + 1
            lines += res[0][1].count(b"\n<")
            if bad:
                fails += 1
                if fails <= 3:
                    print(f"seed {seed} differs ({TMP}/{seed}.txt)")
                    for x in res:
                        print("  ", x[0], x[1][-120:], x[2][:300])
    print(f"{count} files, {fails} differ; exit codes {codes}; {lines} lines matched")
    sys.exit(fails > 0)

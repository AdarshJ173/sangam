#!/usr/bin/env python3
"""Random JSON records with nested values to step over: strings full of brackets, quotes and rows of
backslashes, spaces, damaged lines. The reader that looks at 64 bytes at a time and the byte-by-byte one
must agree, on every kind of processor, and with Python's json where that accepts all lines.

    python3 tests/fuzz_json.py [files] [seed]
"""
import concurrent.futures as cf, json, os, random, subprocess, sys, tempfile

SGM = os.environ.get("SANGAM") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "../target/release/sangam")
MODES = [{"SANGAM_SLOW_CSV": "1"}, {}, {"SANGAM_NO_AVX512": "1"}, {"SANGAM_NO_AVX512": "1", "SANGAM_NO_AVX2": "1"}]


def value(r, deep):
    k = r.random()
    if deep > 0 and k < 0.45:
        return [value(r, deep - 1) for _ in range(r.choice([0, 1, 2, 5, 20]))]
    if deep > 0 and k < 0.8:
        return {text(r): value(r, deep - 1) for _ in range(r.choice([0, 1, 3, 8]))}
    return text(r) if k < 0.95 else r.choice([None, True, False, 1, -2.5, 1e30])


def text(r):
    return "".join(r.choice(["a", "b ", "{", "}", "[", "]", '"', "\\", "\\\\", ":", ",", "é", "\n", "\t", "/"]) if r.random() < 0.5 else "xyz" for _ in range(r.choice([0, 1, 2, 4, 9, 30, 90])))


def one(seed):
    r = random.Random(seed)
    odd = r.random() < 0.4
    sep = r.choice([(",", ":"), (", ", ": "), (" ,\t", " : ")])
    rows, want = [], []
    for i in range(r.choice([1, 3, 30, 200])):
        o = [("id", i), ("s", text(r)), ("x", r.random())] + [(f"j{k}", value(r, r.choice([1, 2, 4]))) for k in range(r.choice([0, 1, 2, 4]))]
        if r.random() < 0.3:
            r.shuffle(o)
        o = dict(o)
        want.append(f"{o['id']}|{len(o['s'].encode())}")
        l = json.dumps(o, separators=sep, ensure_ascii=r.random() < 0.5)
        if odd and r.random() < 0.05:
            c = r.randrange(len(l) + 1)
            l = r.choice([l[:c], l[c:], l[:c] + r.choice('"\\{}[],') + l[c:], l[:c] + l[c + 1:]])
            rows.append(l)
            want[-1] = None
            continue
        rows.append(l)
    fine = None not in want
    d, p = f"{TMP}/{seed}.jsonl", f"{TMP}/{seed}.sgm"
    open(d, "w", newline="").write("\n".join(rows) + r.choice(["", "\n"]))
    skip = ", skip: true" if r.random() < 0.5 else ""
    open(p, "w").write(f'struct R {{ id: int, s: str }}\nfn main(f: str) reads f {{\n    var out: [str] = []\n    flow r in json(f, R{skip}) {{ out.push("{{r.id}}|{{r.s.len()}}|{{r.s}}") }}\n    for l in out {{ print(l.split("|")[0], l.split("|")[1]) }}\n    print("{{hash(out.join("~"))}}")\n}}\n')
    res = []
    for m in MODES:
        x = subprocess.run([SGM, "run", "--no-cache", p, d], capture_output=True, env={**os.environ, **m}, timeout=20)
        res.append((x.returncode, x.stdout, x.stderr))
    bad = any(x != res[0] for x in res) or res[0][0] not in (0, 101)
    if fine and not bad:
        bad = res[0][1].decode().split("\n")[: len(want)] != [w.replace("|", " ") for w in want]
    if not bad:
        os.unlink(d)
        os.unlink(p)
    return seed, bad, res


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 500
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    TMP = tempfile.mkdtemp(prefix="sangam-json-")
    fails, codes = 0, {}
    with cf.ThreadPoolExecutor(os.cpu_count()) as ex:
        for seed, bad, res in ex.map(one, range(first, first + count)):
            codes[res[0][0]] = codes.get(res[0][0], 0) + 1
            if bad:
                fails += 1
                if fails <= 3:
                    print(f"seed {seed} differs ({TMP}/{seed}.jsonl)")
                    for x in res:
                        print("  ", x[0], x[1][-120:], x[2][:300])
    print(f"{count} files, {fails} differ; exit codes {codes}")
    sys.exit(fails > 0)

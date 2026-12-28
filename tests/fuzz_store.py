#!/usr/bin/env python3
"""Random sequences of different programs over files that change: what comes out with stored results, hashes and
fields must be what comes out without them.

Repeating one program finds little. What went wrong before took two programs that read a file in different ways, or
a change between them.

    python3 tests/fuzz_store.py [files] [seed]
"""
import concurrent.futures as cf, gzip, os, random, re, shutil, subprocess, sys, tempfile, threading, time

SGM = os.environ.get("SANGAM") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "../target/release/sangam")
KINDS = ["csv", "log", "jsonl", "csv", "log", "json", "csv", "log.gz"]
# As long as each other. The last one has the names of the first at other places.
HEADERS = [("key", "val", "tag"), ("KEY", "VAL", "TAG"), ("tag", "val", "key")]
VERSIONS = 3
PROGRAMS = 9


def rows(r, kind, n):
    num = lambda: f"{r.randrange(100)}{r.choice(['', '', '.5'])}"
    if kind == "csv":
        return [f"k{r.randrange(5)},{num()},{r.choice(['a', 'B', '', chr(34) + 'x,y' + chr(34)])}" for _ in range(n)]
    if kind.startswith("json"):
        return ['{"k":"k%d","v":%s%s}' % (r.randrange(5), num(), r.choice(["", ',"w":"a"', ',"w":"zz","u":5'])) for _ in range(n)]
    return [f"{r.choice(['rec', '  x', '  y'])} k{r.randrange(5)} {num()} {r.choice(['GET', 'post'])}" for _ in range(n)]


def text(kind, head, ls):
    if kind == "json":
        return "[\n" + ",\n".join(ls) + "\n]\n"
    return "\n".join(([",".join(head)] if kind == "csv" else []) + ls) + "\n"


def program(r, kind, f, head):
    """One question. K is what it groups by and V the number."""
    k, v, w = head if kind == "csv" else ("k", "v", "w")
    do = r.choice(["n[K] += 1", "n[K] += V", "n[K] max= V", "n[K] min= V", "n[K].append(V)", "n[K] += V * more"])
    # Things that the loop depends on and that stand outside it.
    top = f"import re\nmore = {r.choice([2, 3])}\npat = re.compile(r\"{r.choice(['[A-Z]{2}', '5', '^k1', 'x', '^[A-Z]+,'])}\")\nn = {{}}\n"
    way = r.random()
    if way < 0.6 and kind == "csv" or way < 0.7 and kind.startswith("json"):
        num = r.choice([f"{v}: float", f"{v}: int", f"{v}: str", f"{v} = 1.5", f"{v}: float = 2.5"])
        fs = [k, num] + ([f'{w} = "{r.choice(["", "none"])}"'] if r.random() < 0.4 else []) + (["u = 7"] if kind != "csv" and r.random() < 0.2 else [])
        r.shuffle(fs)
        key, val = f"r.{w if len(fs) > 2 and r.random() < 0.5 and any(x.startswith(w) for x in fs) else k}", f"len(r.{v})" if "str" in num else f"r.{v}"
        loop = f"r in {'csv' if kind == 'csv' else 'json'}(\"{f}\", {{{', '.join(fs)}}}{r.choice(['', ', skip: true'])})"
    elif way < 0.6 and kind.startswith("log"):
        p = r.choice(["{a} {k} {v:float} {m}", "{a} {k} {v:int} {m}", "{a} {k} {v} {m}", "rec {k} {v:float} {m}", "{} {k} {v:float} {}", "{a} k{k:int} {v:float} {m}", "{a} k{k:float} {v:int} {m}"])
        loop, key, val = f'r in scan("{f}", "{p}")', "r.k", "r.v" if "{v:" in p else "len(r.v)"
    elif way < 0.75:
        loop, key, val = f'l in blocks("{f}", "{r.choice(["rec ", "k1", "  x", "{"])}")', "l[:4]", "len(l)"
    else:
        loop = f'l in lines("{f}")'
        key, val = r.choice([("l[:3]", "len(l)"), ("len(l)", 'l.count("k")'), ("l[-3:]", "len(l)")])
        if r.random() < 0.6:
            do = "if pat.search(l): " + do
    return f"{top}flow {loop}:\n    {do.replace('K', key).replace('V', val)}\nfor k, v in sorted(n.items()): print(k, v)\n"


def change(r, kind, head, ls):
    way = r.random()
    if kind == "csv" and way < 0.7:
        # Only the header, and as long as before.
        return r.choice([h for h in HEADERS if h != head]), ls
    if way < 0.8:
        return head, ls + rows(r, kind, r.choice([5, len(ls) // 3]))
    if way < 0.9:
        i = r.choice([0, r.randrange(len(ls))])
        return head, ls[:i] + [re.sub(r"k\d", "k9", ls[i])] + ls[i + 1 :]
    return head, ls[: r.randrange(len(ls) // 2, len(ls))]


def one(seed):
    r = random.Random(seed)
    kind = KINDS[seed % len(KINDS)]
    d = f"{TMP}/{seed}"
    os.mkdir(d)
    f, head = f"{d}/f.{kind}", HEADERS[0]
    # Hashes are kept for files over 256 KB, and fields for files over 1 MB.
    size = r.choice([400_000, 1_300_000, 1_300_000])
    ls = rows(r, kind, 1000)
    ls += rows(r, kind, size * 1000 // sum(len(x) + 1 for x in ls) - 1000)
    env = {**os.environ, "SANGAM_CACHE": f"{d}/store", "SANGAM_SHARE_ALL": "1"}
    asked, before, used, failed = 0, [], 0, 0
    for version in range(VERSIONS):
        b = text(kind, head, ls).encode()
        with open(f, "wb") as o:
            o.write(gzip.compress(b, 1) if kind.endswith("gz") else b)
        # A file that changed within the last two seconds isn't trusted, and then nothing is tested.
        time.sleep(2.05)
        for _ in range(PROGRAMS):
            p = r.choice(before) if before and r.random() < 0.5 else program(r, kind, f, head)
            before.append(p)
            res = []
            for o in (["--time"], ["--time", "--no-cache"]):
                with BUSY:
                    x = subprocess.run([SGM, "--threads", "2", *o, "-e", p], capture_output=True, env=env, timeout=60)
                note, _, took = x.stderr.decode().rpartition("compile ")
                res.append((x.returncode, x.stdout.decode(), note if took else x.stderr.decode()))
                if o == ["--time"]:
                    used += bool(re.search(r"[1-9]\d* (reused|from kept fields)", took))
            asked += 1
            failed += res[1][0] != 0
            if res[0] != res[1]:
                return seed, (version, p, res), asked, used, failed
        head, ls = change(r, kind, head, ls)
    shutil.rmtree(d)
    return seed, None, asked, used, failed


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 60
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    TMP = tempfile.mkdtemp(prefix="sangam-store-")
    BUSY = threading.Semaphore(os.cpu_count() or 1)
    fails = asked = used = failed = 0
    # Most of the time goes into waiting, so the files take turns.
    with cf.ThreadPoolExecutor(24) as ex:
        for seed, bad, a, u, e in ex.map(one, range(first, first + count)):
            asked, used, failed = asked + a, used + u, failed + e
            if bad:
                fails += 1
                if fails <= 3:
                    print(f"file {seed}, version {bad[0]} of it: with the store and without ({TMP}/{seed})\n{bad[1]}")
                    for x in bad[2]:
                        print("  ", x[0], repr(x[1][-200:]), x[2][:300])
    print(f"{count} files, {fails} differ; {asked} questions, {used} of them answered from the store at least in part, {failed} stopped with an error")
    if not fails:
        shutil.rmtree(TMP)
        # Most programs have to run, and many have to use the store. If not, this tests nothing.
        if failed * 3 > asked or used * 6 < asked:
            sys.exit("too few programs ran or used the store: did the language change?")
    sys.exit(fails > 0)

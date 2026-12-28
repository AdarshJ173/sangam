"""Run agents' payments scripts again on the real files and time each top-level statement.

    python3 -I replay.py calls.jsonl data_dir python out.jsonl      (python: one with pandas, numpy and duckdb)

40 sessions, seed 20261228. A session gets one box, as in ../python/runtime.py: user `nobody`, no network, read-only
system, empty memory file systems over /home /root /mnt /tmp /run, empty environment. The data is mounted where the
agents had it. Scripts run in order, one process each, 60 s at most. The box holds nothing of ours but this file.
"""
import ast, collections, json, os, random, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

ROOT = "/home/hussainsultan/workspace/bench-dabstep-example"  # where the published sessions ran
BOX = ("mount --make-rprivate / && mount -t tmpfs none /run && mkdir -p /run/keep && cp $3 /run/replay.py && mount --bind $1 /run/keep && for d in /home /root /mnt /tmp; do mount -t tmpfs none $d; done; "
       "mkdir -p $2/.dabstep_data/data/context $2/.worktrees/baseline /tmp/me && mount --bind /run/keep $2/.dabstep_data/data/context && "
       "mount -o remount,bind,ro $2/.dabstep_data/data/context; cp /run/replay.py /tmp/me/replay.py; chown -R 65534 $2/.worktrees /tmp/me; "
       "umount /run/keep; mount -t tmpfs none /run; mount -o remount,bind,ro / 2>/dev/null; cd /tmp; "
       "exec setpriv --reuid 65534 --regid 65534 --clear-groups --no-new-privs --bounding-set=-all --inh-caps=-all "
       "env -i PATH=/usr/bin:/bin HOME=/tmp $4 -I /tmp/me/replay.py --session")


def child(src, leads):
    """One script. Prints a last line with its statement times and what bringing the repeated state back costs."""
    import contextlib, io, pickle, types
    t0 = time.perf_counter()
    body = ast.parse(src).body
    keys, imp, ns = [], (ast.Import, ast.ImportFrom), {"__name__": "__main__"}
    steps = [ast.unparse(b) for b in body if not isinstance(b, imp)]
    k = next((k for k in range(len(steps), 0, -1) if json.dumps(steps[:k]) in leads), 0)
    out = {"k": k, "steps": len(steps), "lead": 0.0, "imports": 0.0, "rest": 0.0, "load": None, "err": None}
    done, sink = 0, io.StringIO()
    for b in body:
        t = time.perf_counter()
        try:
            with contextlib.redirect_stdout(sink):
                exec(compile(ast.Module([b], []), "s", "exec"), ns)
        except BaseException as e:
            out["err"] = type(e).__name__ + ": " + str(e)[:80]
        d = time.perf_counter() - t
        if isinstance(b, imp):
            out["imports"] += d
        else:
            done += 1
            out["lead" if done <= k else "rest"] += d
            if done == k and not out["err"]:
                keep, out["cannot"] = {}, []
                for n, v in ns.items():
                    if n[:2] == "__" or isinstance(v, (types.ModuleType, types.FunctionType, type, io.IOBase)):
                        continue  # modules and functions come back with the script itself; files here are read and closed
                    try:
                        pickle.dumps(v, 5)
                        keep[n] = v
                    except Exception:
                        out["cannot"].append(type(v).__name__)
                p = pickle.dumps(keep, 5)
                del keep
                t = time.perf_counter()
                back = pickle.loads(p)
                out["load"], out["bytes"] = time.perf_counter() - t, len(p)
                del back
        if out["err"]:
            break
    sys.__stdout__.write("\n@@" + json.dumps(out) + "\n")
    sys.__stdout__.flush()
    os._exit(0)


def session():
    leads = set()
    for i, s in enumerate(json.load(sys.stdin)):
        cwd = s["cwd"]
        os.makedirs(cwd, exist_ok=True)
        if "/.worktrees/" in cwd and not os.path.exists(cwd + "/data"):
            os.symlink(ROOT + "/.dabstep_data/data/context", cwd + "/data")
        json.dump([s["src"], sorted(leads)], open("/tmp/me/in", "w"))
        t = time.perf_counter()
        try:
            p = subprocess.run([sys.executable, "-I", "/tmp/me/replay.py", "--child"], cwd=cwd, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
            r = json.loads(p.stdout.rsplit("@@", 1)[1])
        except subprocess.TimeoutExpired:
            r = {"err": "60 s"}
        except (IndexError, ValueError):
            r = {"err": "no result " + p.stderr[-80:]}
        r["wall"] = time.perf_counter() - t
        r["n"] = i
        print(json.dumps(r), flush=True)
        try:
            st = [ast.unparse(b) for b in ast.parse(s["src"]).body if not isinstance(b, (ast.Import, ast.ImportFrom))]
            leads |= {json.dumps(st[:j]) for j in range(1, len(st) + 1)}
        except SyntaxError:
            pass


def main(calls, data, py, out):
    runs, model = collections.defaultdict(list), collections.Counter()
    tools = collections.Counter()
    for l in open(calls):
        c = json.loads(l)
        if "model" in c:
            model[c["model"]] += c["s"] if c["s"] <= 600 else 0
            continue
        if c.get("t1"):
            tools[c["run"]] += c["t1"] - c["t0"]
        if c.get("scripts") and c.get("t1"):
            runs[c["run"]].append(c)
    names = sorted(set(model) | set(tools))
    pick = random.Random(20261228).sample(names, 40)
    with open(out, "w") as f, ThreadPoolExecutor(2) as pool:
        def one(r):
            cs, at, todo = sorted(runs[r], key=lambda c: c["i"]), ROOT + "/.worktrees/baseline/0", []
            for c in cs:
                m = re.findall(r"(?:^|&&|;|\n)\s*cd\s+[\"']?([^\s\"';&]+)", c["cmd"])
                here = os.path.normpath(os.path.join(at, m[-1])) if m else at
                todo.append({"src": c["scripts"][0]["src"], "cwd": here if here.startswith(ROOT) else at})
            p = subprocess.run(["unshare", "-n", "-p", "-f", "-m", "--mount-proc", "sh", "-c", BOX, "box", data, ROOT, os.path.abspath(__file__), py],
                               input=json.dumps(todo), capture_output=True, text=True)
            res = [json.loads(x) for x in p.stdout.splitlines()]
            if len(res) != len(todo):
                print("box:", r, len(res), len(todo), p.stderr[-300:], file=sys.stderr)
            print(json.dumps({"run": r, "model": model[r], "tools": tools[r], "log": [c["t1"] - c["t0"] for c in cs], "replay": res}), file=f, flush=True)
        list(pool.map(one, pick))


if __name__ == "__main__":
    if sys.argv[1] == "--child":
        child(*json.load(open("/tmp/me/in")))
    elif sys.argv[1] == "--session":
        session()
    else:
        main(*sys.argv[1:])

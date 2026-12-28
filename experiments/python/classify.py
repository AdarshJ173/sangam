"""Sorts the scripts found by extract.py into the classes of PROTOCOL.md. Parses them, never runs them.

    python3 -I classify.py NAME=calls.jsonl ...
"""
import ast, collections, json, sys, warnings

warnings.simplefilter("ignore")
COMMON = set("re json sys os pathlib glob collections itertools functools math csv time datetime string textwrap "
             "random statistics hashlib shutil io typing dataclasses operator bisect heapq base64 struct difflib "
             "fnmatch __future__".split())
PROCESS = set("subprocess socket urllib http ssl threading multiprocessing concurrent asyncio signal pty select "
              "selectors socketserver smtplib ftplib imaplib telnetlib sched _thread ctypes xmlrpc webbrowser".split())
OS_PROCESS = {"system", "popen", "fork", "kill", "execv", "execvp", "execve", "execl", "execlp", "spawnv", "spawnl",
              "posix_spawn", "wait", "waitpid", "_exit", "killpg", "abort", "startfile"}
DYNAMIC = {"eval", "exec", "__import__", "globals", "locals", "compile", "vars", "breakpoint", "input", "setattr"}
DECOR = {"property", "staticmethod", "classmethod", "dataclass", "lru_cache", "cache", "wraps", "total_ordering"}
WRITES = {"write_text", "write_bytes", "unlink", "rename", "replace_file", "mkdir", "touch", "rmdir", "symlink_to",
          "chmod", "remove", "makedirs", "rmtree", "copy", "copyfile", "copytree", "copy2", "move", "removedirs",
          "renames", "truncate", "utime", "link", "symlink"}
FS = {"os", "shutil"}


def root(n):
    while isinstance(n, (ast.Attribute, ast.Call, ast.Subscript)):
        n = n.func if isinstance(n, ast.Call) else n.value
    return n.id if isinstance(n, ast.Name) else None


def classify(src):
    """(class, reason)"""
    try:
        t = ast.parse(src)
    except (SyntaxError, ValueError, RecursionError, MemoryError) as e:
        try:
            import textwrap
            t = ast.parse(textwrap.dedent(src).strip("\n"))
        except Exception:
            return "broken", type(e).__name__
    mods, dyn, proc, writes = set(), None, None, False
    for n in ast.walk(t):
        if isinstance(n, ast.Import):
            mods |= {a.name.split(".")[0] for a in n.names}
        elif isinstance(n, ast.ImportFrom):
            mods.add("." if n.level else n.module.split(".")[0])
        elif isinstance(n, ast.Call):
            f = n.func
            name = f.id if isinstance(f, ast.Name) else f.attr if isinstance(f, ast.Attribute) else ""
            if isinstance(f, ast.Name) and name in DYNAMIC and not (name == "vars" and n.args):
                dyn = dyn or name
            if name == "getattr" and len(n.args) > 1 and not isinstance(n.args[1], ast.Constant):
                dyn = dyn or "getattr"
            if name == "type" and len(n.args) == 3:
                dyn = dyn or "type"
            if isinstance(f, ast.Attribute):
                r = root(f.value)
                if r == "os" and name in OS_PROCESS:
                    proc = "os." + name
                if name in WRITES and (r in FS or name in ("write_text", "write_bytes", "unlink", "mkdir", "touch",
                                                          "rmdir", "rename", "symlink_to")):
                    writes = True
                if name == "replace" and r == "os":
                    writes = True
            if name == "open":
                a = (n.args[1:2] if isinstance(f, ast.Name) else n.args[:1]) + [k.value for k in n.keywords if k.arg == "mode"]
                if any(not isinstance(m, ast.Constant) or (isinstance(m.value, str) and set(m.value) & set("wax+"))
                       for m in a):
                    writes = True
        elif isinstance(n, (ast.AsyncFunctionDef, ast.Await, ast.AsyncFor, ast.AsyncWith)):
            dyn = dyn or "async"
        elif isinstance(n, ast.ClassDef) and n.keywords:
            dyn = dyn or "metaclass"
        if isinstance(n, (ast.FunctionDef, ast.ClassDef)):
            for d in n.decorator_list:
                x = d.func if isinstance(d, ast.Call) else d
                if (x.attr if isinstance(x, ast.Attribute) else getattr(x, "id", "")) not in DECOR | {"setter"}:
                    dyn = dyn or "decorator"
    other = mods - COMMON - PROCESS
    foreign = sorted(m for m in other if m not in sys.stdlib_module_names)
    if foreign:
        return "project", foreign[0]
    if mods & PROCESS or proc:
        return "process", proc or sorted(mods & PROCESS)[0]
    if other:
        return "stdlib-other", sorted(other)[0]
    if dyn:
        return "dynamic", dyn
    return ("fits-write", "") if writes else ("fits-read", "")


ORDER = ["broken", "project", "process", "stdlib-other", "dynamic", "fits-write", "fits-read"]

if __name__ == "__main__":
    print(f"{'source':7}{'runs':>6}{'shell':>7}{'scripts':>9}{'uniq':>6} |" + "".join(f"{o:>13}" for o in ORDER) + " |   FITS   by run")
    why = collections.defaultdict(collections.Counter)
    for a in sys.argv[1:]:
        k, f = a.split("=")
        runs, shell, n, srcs, per = set(), 0, collections.Counter(), set(), collections.defaultdict(list)
        for l in open(f):
            c = json.loads(l)
            if "scripts" not in c:
                continue
            runs.add(c["run"])
            shell += bool(c["cmd"])
            for s in c["scripts"]:
                cl, r = classify(s["src"])
                n[cl] += 1
                why[cl][r] += 1
                srcs.add(s["src"])
                per[c["run"]].append(cl.startswith("fits"))
        t = sum(n.values()) or 1
        mean = sum(sum(v) / len(v) for v in per.values()) / max(1, len(per))
        print(f"{k:7}{len(runs):6}{shell:7}{sum(n.values()):9}{len(srcs):6} |" +
              "".join(f"{n[o]:6} {100 * n[o] / t:5.1f}%" for o in ORDER) +
              f" | {100 * (n['fits-write'] + n['fits-read']) / t:5.1f}%  {100 * mean:5.1f}%")
    for o in ORDER[:5]:
        print(o, why[o].most_common(14))

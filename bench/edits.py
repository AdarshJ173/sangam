"""The edits a rebuild is timed after. Each changes what the program computes, the same way in every language.

`loop` changes the part that reads the data, `report` only what is printed from the result. An edit is a list of
(pattern, replacement) pairs, `{k}` standing for the edit's value; every pair that matches a file is applied, and a
file that none matches is an error. The answers of an edited program are compared across languages like any other.
"""
import re

TOP = [(r"(first\(|min\(|len\(\), |\[:|slice\(0, |limit |head\(|head -n |take\()10\b", r"\g<1>{k}")]
STATUS = [r"\b404\b"]
EDITS = {
    # Real data
    "crates": {"loop": ([2, 3, 4, 5, 6], [(r"yanked \+= 1", "yanked += {k}"), (r"yanked\+\+", "yanked += {k}"), (r"c\.y\+\+", "c.y += {k}"), (r'\+= v\["yanked"\]', '+= {k} * v["yanked"]'),
                                       (r"\+= v\.yanked as", "+= {k} * v.yanked as"), (r"\{ 1 \} else", "{{ {k} }} else"), (r"then 1 else", "then {k} else"),
                                       (r"count\(\*\) filter", "{k} * count(*) filter"), (r'pl\.col\("yanked"\)\.sum\(\)', '({k} * pl.col("yanked").sum())')]), "report": ([9, 8, 7, 6, 5], TOP)},
    "covid": {"loop": ([2, 3, 4, 5, 6], [(r"\+= r\.new_cases", "+= {k}.0 * r.new_cases"), (r"s\[0\] \+= float", "s[0] += {k} * float"), (r"d\.groupby", "d.assign(new_cases=d.new_cases * {k}).groupby"),
                                      (r"sum\(new_cases::double\)", "{k} * sum(new_cases::double)"), (r"sum\(new_cases\)", "{k} * sum(new_cases)"), (r'pl\.col\("new_cases"\)\.sum\(\)', 'pl.col("new_cases").sum() * {k}'), (r"\+= \$c;", "+= {k} * $c;"), (r"s\.c \+= ", "s.c += {k} * "),
                                      (r"s\.cases \+= c\b", "s.cases += {k} * c"), (r"s\.cases \+= f\(b\)", "s.cases += {k}.0 * f(b)"), (r"path, cases, worst\)$", "path, {k}.0 * cases, worst)")]), "report": ([9, 8, 7, 6, 5], TOP)},
    "weblog": {"loop": ([304, 301, 500, 206, 416], [(r"404", "{k}")]), "report": ([9, 8, 7, 6, 5], TOP)},
    "tree": {"loop": (["EXPORT_SYMBOL(", "MODULE_LICENSE(", "MODULE_AUTHOR(", "module_init(", "MODULE_ALIAS("], [(r"EXPORT_SYMBOL_GPL\(", "{k}")]), "report": ([1, 2, 3, 4, 5], [(r"lines in", "lines ({k}) in")])},
    # Generated data
    "hello": {"loop": ([1, 2, 3, 4, 5], [(r'"hello', '"hello{k}')])},
    "errors": {"loop": ([501, 429, 404, 403, 401], [(r"\b500\b", "{k}")]), "report": ([9, 8, 7, 6, 5], TOP)},
    "csv": {"loop": ([2, 3, 4, 5, 6], [(r"\.bytes \+= r\.bytes", ".bytes += {k} * r.bytes"), (r"b\[\$4\] \+= \$6", "b[$4] += {k} * $6"), (r"sum\(bytes\)", "{k} * sum(bytes)"), (r"path, 1, bytes, ms\)", "path, 1, {k} * bytes, ms)"),
                                    (r"s\.bytes \+= b\b", "s.bytes += {k} * b"), (r"s\.b \+= \+f", "s.b += {k} * +f"), (r"s\[1\] \+= int", "s[1] += {k} * int"), (r'pl\.col\("bytes"\)\.sum\(\)', 'pl.col("bytes").sum() * {k}'),
                                    (r"s\.bytes \+= f\(b\)", "s.bytes += {k} * f(b)")]),
            "report": ([9, 8, 7, 6, 5], TOP)},
    "access": {"loop": ([2, 3, 4, 5, 6], [(r"status\[r\.status\] \+= 1", "status[r.status] += {k}"), (r"r\.status\[num\(d\[:s\]\)\]\+\+", "r.status[num(d[:s])] += {k}"), (r"status\[int\(st\)\] \+= 1", "status[int(st)] += {k}"),
                                       (r"p\.status\[st\.to_u64\(\)\] \+= 1", "p.status[st.to_u64()] += {k}"), (r"count\(\*\)", "{k} * count(*)"), (r"or_default\(\) \+= 1;", "or_default() += {k};"), (r"s\[\$8\]\+\+", "s[$8] += {k}")])},
    "ips": {"loop": ([2, 3, 4, 5, 6], [(r"by\[r\.ip\] \+= r\.bytes", "by[r.ip] += {k} * r.bytes"), (r"sum\(n\) b", "{k} * sum(n) b"), (r"v => v \+= n ", "v => v += {k} * n "), (r"\[string\(ip\)\] \+= num", "[string(ip)] += {k} * num"),
                                    (r"\] \+= int\(rest", "] += {k} * int(rest"), (r"or_default\(\) \+= num", "or_default() += {k} * num")]),
            "report": ([240001, 240002, 240003, 240004, 240005], [(r"\b250000\b", "{k}")])},
    "grep": {"loop": ([502, 500, 429, 404, 403], [(r" 503 ", " {k} ")])},
    "nbody": {"loop": (["0.011", "0.012", "0.013", "0.014", "0.015"], [(r"\b0\.01\)", "{k})")])},
    "mandel": {"loop": ([201, 202, 203, 204, 205], [(r"\b200\b", "{k}")])},
    "matmul": {"loop": ([1.5, 2.5, 3.5, 4.5, 5.5], [(r"\+( ?)0\.5\b", r"+\g<1>{k}")])},
    "sieve": {"loop": ([1, 2, 3, 4, 5], [(r"count(:? := | = )0\b", r"count\g<1>{k}"), (r"let c: u64 = 0", "let c: u64 = {k}"), (r"print\(sum\(s\)\)", "print(sum(s) + {k})"), (r"print\(int\(s\.sum\(\)\)\)", "print(int(s.sum()) + {k})")])},
    "fib": {"loop": ([1, 2, 3, 4, 5], [(r"(fib\((?:rivals::arg\(\)|atol\(v\[1\]\)|\+process\.argv\[2\]|int\(sys\.argv\[1\]\))\))", r"\g<1> + {k}"), (r"((?:print|Println)\(fib\(n\))\)", r"\g<1> + {k})"), (r"\$\{fib\(n\)\}", "${{fib(n) + {k} }}")])},
    "sort": {"loop": ([43, 44, 45, 46, 47], [(r"\b42(?=i64|\b)", "{k}")])},
    "collatz": {"loop": ([200000000, 300000000, 400000000, 500000000, 600000000], [(r"\b100000000\b", "{k}")])},
    "memo": {"loop": ([48273, 48275, 48277, 48279, 48281], [(r"\b48271\b", "{k}")])},
}


def edited(job, kind, i, text, where):
    values, pairs = EDITS[job][kind]
    n = 0
    for pat, new in pairs:
        text, m = re.subn(pat, new.replace("{{", "\0").replace("}}", "\1").replace("{k}", str(values[i])).replace("\0", "{").replace("\1", "}"), text, flags=re.M)
        n += m
    if not n:
        raise SystemExit(f"{where}: no pattern of the {kind} edit matches")
    return text


if __name__ == "__main__":
    # Shows what each edit does to each program, to check them by eye.
    import difflib, glob, os, sys
    here = os.path.dirname(os.path.abspath(__file__))
    for job in sys.argv[1:] or EDITS:
        for p in sorted(glob.glob(f"{here}/jobs/{job}/*") + glob.glob(f"{here}/rust/src/bin/{job}.rs")):
            if p.endswith("_load.sh"):
                continue
            for kind in EDITS[job]:
                a = open(p).read()
                b = edited(job, kind, 0, a, p)
                print(f"{os.path.relpath(p, here)} {kind}")
                for l in difflib.unified_diff(a.splitlines(), b.splitlines(), n=0, lineterm=""):
                    if l[0] in "+" and l[:3] != "+++":
                        print("   ", l[1:].strip()[:150])

"""First method: the answers by plain Python. reference.py DATA OUT"""
import ast, collections as C, csv, glob, json, math, os, re, sys
D, O = sys.argv[1] + "/", sys.argv[2] + "/"
os.makedirs(O, exist_ok=True)
def save(n, rows): open(O + n, "w").write("".join(str(r) + "\n" for r in rows))
def rows(f): return csv.DictReader(open(D + f, newline="", encoding="utf-8"))
MON = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
dkey = lambda d: (d[7:], MON.index(d[3:6]), d[:2])

req, ips, hours = C.Counter(), C.defaultdict(set), C.Counter()
for l in open(D + "nginx.log"):
    ip, t = l.split(" ")[0], l.split("[")[1]
    req[t[:11]] += 1; ips[t[:11]].add(ip); hours[t[:11] + " " + t[12:14]] += 1
save("A1.txt", [f"{d} {req[d]} {len(ips[d])}" for d in sorted(req, key=dkey)] + ["busiest %s %d" % hours.most_common(1)[0]])

g = C.defaultdict(list)
for l in open(D + "openstack.log"):
    m = re.search(r'"(\w+) (\S+) HTTP/1\.\d" status: \d+ len: \d+ time: ([\d.]+)', l)
    if m:
        p = re.sub(r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}|(?<![0-9a-f])[0-9a-f]{32}(?![0-9a-f])", "ID", m[2])
        g[m[1], p].append(float(m[3]))
save("A2.txt", [f"{len(v)} {sum(v)/len(v):.3f} {k[0]} {k[1]}" for k, v in sorted(g.items(), key=lambda x: (-len(x[1]), x[0][1]))[:6]] + [f"slowest {max(max(v) for v in g.values()):.3f}"])

f = C.defaultdict(list)
for l in open(D + "ssh2k.log"):
    if "Failed password" in l: f[re.search(r"from (\S+) port", l)[1]].append(l[7:15])
s = lambda t: int(t[:2]) * 3600 + int(t[3:5]) * 60 + int(t[6:])
save("A3.txt", [f"{ip} {len(v)} {v[0]} {v[-1]} {s(v[-1]) - s(v[0])}" for ip, v in sorted(f.items(), key=lambda x: (-len(x[1]), x[0])) if len(v) >= 20])

n, hi = C.Counter(), {}
for r in rows("airports.csv"):
    t = r["type"]; n[t] += 1
    if r["elevation_ft"] and (t not in hi or int(r["elevation_ft"]) > hi[t][1]): hi[t] = (r["ident"], int(r["elevation_ft"]))
save("B1.txt", [f"{t} {c} {hi[t][0]} {hi[t][1]}" for t, c in sorted(n.items(), key=lambda x: -x[1])])
names = {r["ISO3166-1-Alpha-2"]: r["CLDR display name"] for r in rows("countries.csv") if r["ISO3166-1-Alpha-2"]}
h = C.Counter(r["iso_country"] for r in rows("airports.csv") if r["type"] == "heliport")
save("B2.txt", [f"{c} {names[k]}" for k, c in sorted(h.items(), key=lambda x: (-x[1], names.get(x[0], "")))[:10]] + [f"unmatched {sum(r['iso_country'] not in names for r in rows('airports.csv'))}"])
m = C.defaultdict(C.Counter)
for r in rows("vacc.csv"):
    if r["daily_vaccinations"]: m[r["location"]][r["date"][:7]] += int(float(r["daily_vaccinations"]))
save("B3a.txt", ["%s %d" % x for x in m["World"].most_common(3)])
save("B3b.txt", ["%s %s %d" % (c, *m[c].most_common(1)[0]) for c in ["Africa", "Asia", "Europe", "North America", "Oceania", "South America"]])

out, tm, ta = [], 0, 0
B = D + "flask/src/flask/"
for p in sorted(glob.glob(B + "**/*.py", recursive=True)):
    fs = [x for x in ast.walk(ast.parse(open(p).read())) if isinstance(x, (ast.FunctionDef, ast.AsyncFunctionDef)) and x.name[0] != "_"]
    k = sum(ast.get_docstring(x) is None for x in fs); tm += k; ta += len(fs)
    if k: out.append(f"{p[len(B):]} {k} {len(fs)}")
save("C1.txt", out + [f"total {tm} {ta}"])
dep = json.load(open(D + "express/package.json"))["dependencies"]
c = C.Counter(x for p in glob.glob(D + "express/lib/**/*.js", recursive=True) for x in re.findall(r"""require\(['"]([^'".][^'"]*)['"]\)""", open(p).read()))
save("C2.txt", [f"{k} {v} {'dependency' if k in dep else 'other'}" for k, v in sorted(c.items(), key=lambda x: (-x[1], x[0]))])
d = C.defaultdict(lambda: [0] * 4)
for p in glob.glob(D + "django/**/*.py", recursive=True):
    q = p[len(D + "django/"):]; a = d[q.split("/")[0] if "/" in q else "."]; a[0] += 1
    for l in open(p, encoding="utf-8", newline="\n"): a[1] += 1; a[2] += not l.strip(); a[3] += l.strip().startswith("#")
save("C3.txt", [f"{k} {' '.join(map(str, v))}" for k, v in sorted(d.items(), key=lambda x: (-x[1][1], x[0]))[:8]])

P = {k: v for k, v in json.load(open(D + "npm-lock.json"))["packages"].items() if k}
v = C.defaultdict(set)
for k, e in P.items():
    v[k.split("node_modules/")[-1]].update([e["version"]] if "version" in e else [])
save("D1.txt", [f"packages {len(P)}", f"names {len(v)}", f"several {sum(len(x) > 1 for x in v.values())}"] + [f"{len(x)} {k}" for k, x in sorted(v.items(), key=lambda y: (-len(y[1]), y[0]))[:5]])
J = [json.loads(l) for l in open(D + "nginx.jsonl")]
b = C.defaultdict(list)
for r in J:
    if r["response"] == 200: b[r["request"].split(" ")[1]].append(int(r["bytes"]))
pc = lambda x, p: sorted(x)[math.ceil(p * len(x) / 100) - 1]
save("D2.txt", [f"{k} {len(x)} {pc(x, 50)} {pc(x, 99)}" for k, x in sorted(b.items())])
a, k4 = C.Counter(), C.Counter()
for r in J: k = r["time"][:11], r["remote_ip"]; a[k] += 1; k4[k] += r["response"] == 404
o = sorted(k4.items(), key=lambda x: (dkey(x[0][0]), -x[1], x[0][1]))
save("D3a.csv", ["day,ip,misses"] + [f"{k[0]},{k[1]},{x}" for k, x in o if x >= 100])
save("D3b.csv", ["day,ip,misses,share"] + [f"{k[0]},{k[1]},{x},{100 * x / a[k]:.1f}" for k, x in o if x >= 60])

"""Do an agent's scripts in one run repeat each other's steps?   python3 -I repeated_steps.py calls.jsonl

Compares top-level statements (spacing and comments ignored). `lead` is the run of opening statements, imports left
out, that an earlier script in the same run also opened with, in the same order: work whose result could be kept.
"""
import ast, collections, json, re, sys, warnings

warnings.simplefilter("ignore")
LOAD = re.compile(r"read_h5ad|read_h5\b|read_10x|h5py\.File|read_csv|read_table|read_parquet|read_mtx|loadmat|np\.load|json\.load|open\(")
runs, model = collections.defaultdict(list), 0.0
for l in open(sys.argv[1]):
    c = json.loads(l)
    if "model" in c:
        model += c["s"] if c["s"] <= 600 else 0
    elif c.get("scripts") and c.get("t1"):
        runs[c["run"]].append(c)
n = same = lead_n = lead_load = 0
any_n, total, reload_, lead_floor, any_floor = 0, 0.0, 0.0, 0.0, 0.0
for cs in runs.values():
    seen, leads, loads = set(), {}, []
    for c in sorted(cs, key=lambda c: c["i"]):
        try:
            body = [b for b in ast.parse(c["scripts"][0]["src"]).body if not isinstance(b, (ast.Import, ast.ImportFrom))]
        except SyntaxError:
            continue
        st, d = [ast.unparse(b) for b in body], c["t1"] - c["t0"]
        n += len(st)
        same += sum(s in seen for s in st)
        total += d
        k = next((k for k in range(len(st), 0, -1) if tuple(st[:k]) in leads), 0)
        if k:
            any_floor += min(d, leads[tuple(st[:k])])
            any_n += 1
        if k and any(LOAD.search(s) for s in st[:k]):
            lead_load += 1
            lead_floor += min(d, leads[tuple(st[:k])])  # can't have cost more than either script
        lead_n += 1
        for j in range(1, len(st) + 1):
            leads[tuple(st[:j])] = min(d, leads.get(tuple(st[:j]), 1e9))
        seen |= set(st)
        if any(LOAD.search(s) for s in st):
            loads.append(d)
    if len(loads) > 1:
        reload_ += min(loads) * (len(loads) - 1)
w = total + model
print(f"{lead_n} scripts in {len(runs)} runs, {total / 3600:.1f} h; model {model / 3600:.1f} h")
print(f"statements already in an earlier script of the run: {100 * same / n:.0f}%")
print(f"scripts that open with the same steps as an earlier one, loading data included: {lead_load} ({100 * lead_load / lead_n:.0f}%); "
      f"those steps took at most {lead_floor / 3600:.2f} h = {100 * lead_floor / w:.1f}% of scripts plus model")
print(f"loading again, priced at the run's quickest loading script: {reload_ / 3600:.2f} h = {100 * reload_ / w:.1f}%")
print(f"the same without asking that data was loaded: {any_n} scripts ({100 * any_n / lead_n:.0f}%), at most {any_floor / 3600:.2f} h = {100 * any_floor / w:.1f}%")

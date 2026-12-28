"""Do scripts load their data in top-level lines or inside functions?   python3 -I where.py calls.jsonl ..."""
import ast, json, re, sys, warnings

warnings.simplefilter("ignore")
LOAD = re.compile(r"read_h5ad|read_h5\b|read_10x|h5py\.File|read_csv|read_table|read_parquet|read_mtx|loadmat|np\.load|json\.load|open\(|\bload\(")
for f in sys.argv[1:]:
    n = defs = top = 0
    for l in open(f):
        for s in json.loads(l).get("scripts", [])[:1]:
            try:
                body = ast.parse(s["src"]).body
            except SyntaxError:
                continue
            d = [b for b in body if isinstance(b, (ast.FunctionDef, ast.ClassDef))]
            n, defs = n + 1, defs + bool(d)
            top += any(LOAD.search(ast.unparse(b)) for b in body if b not in d)
    print(f"{n} scripts: {100 * top / n:.0f}% load data in top-level lines, {100 * defs / n:.0f}% define a function or class")

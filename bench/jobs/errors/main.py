import json, sys
total, by = 0, {}
with open(sys.argv[1], "rb") as f:
    for line in f:
        r = json.loads(line)
        total += 1
        if r["status"] >= 500:
            n, w = by.get(r["path"], (0, 0.0))
            by[r["path"]] = (n + 1, max(w, r["ms"]))
print(total, "requests")
for p, (n, w) in sorted(by.items(), key=lambda x: (-x[1][0], x[0]))[:10]:
    print(f"{n} {w:.3f} {p}")

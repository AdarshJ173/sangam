import json, sys
total, by = 0, {}
with open(sys.argv[1], "rb") as f:
    for line in f:
        v = json.loads(line)
        total += 1
        c = by.setdefault(v["name"], [0, 0])
        c[0] += 1
        c[1] += v["yanked"]
print(total, "versions of", len(by), "crates")
for k, (n, y) in sorted(by.items(), key=lambda x: (-x[1][1], x[0]))[:10]:
    print(y, "of", n, k)

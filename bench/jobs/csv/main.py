import csv, sys
by = {}
with open(sys.argv[1], newline="") as f:
    r = csv.reader(f)
    h = next(r)
    p, b, m = h.index("path"), h.index("bytes"), h.index("ms")
    for row in r:
        s = by.get(row[p])
        if s is None:
            s = by[row[p]] = [0, 0, 0.0]
        s[0] += 1
        s[1] += int(row[b])
        s[2] += float(row[m])
for k, s in sorted(by.items(), key=lambda x: (-x[1][1], x[0]))[:10]:
    print(f"{k} {s[0]} {s[1]} {s[2] / s[0]:.2f}")

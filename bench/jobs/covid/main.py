import csv, sys
by = {}
with open(sys.argv[1], newline="") as f:
    r = csv.reader(f)
    h = next(r)
    p, c, d = h.index("location"), h.index("new_cases"), h.index("new_deaths")
    for row in r:
        s = by.setdefault(row[p], [0.0, 0.0])
        s[0] += float(row[c] or 0)
        s[1] = max(s[1], float(row[d] or 0))
for k, s in sorted(by.items(), key=lambda x: (-x[1][0], x[0]))[:10]:
    print(f"{s[0]:.0f} {s[1]:.0f} {k}")

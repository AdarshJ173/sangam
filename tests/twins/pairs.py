# Runs in Python and in Sangam, and must print the same.
from collections import Counter, defaultdict
c = Counter()
rows = [("a", 1, 2.5), ("b", 2, 0.5), ("a", 1, 1.0), ("a", 10, 1.0), ("a", 2, 1.5)]
for s, n, x in rows:
    c[(s, n)] += 1
    c[s, n] += 0
print(c["a", 1], c[("b", 2)], len(c), int(("a", 1) in c), int(("z", 1) in c), c.get(("z", 1), -1))
for (s, n), k in c.items(): print(s, n, k)
for k in sorted(c): print(k[0], k[1])
for k, v in sorted(c.items(), key=lambda kv: (-kv[1], kv[0][1])): print(k[0], k[1], v)
for (s, n), k in sorted(c.items()): print(s, n, k)
for (s, n), k in c.most_common(2): print(s, n, k)
print(*[f"{s}{n}:{k}" for (s, n), k in c.items() if n > 1])
d = {(n, s): k for (s, n), k in c.items()}
print(d[1, "a"], len(d))
print(sum(k * n for (s, n), k in c.items()))
seen = set()
for s, n, x in rows:
    if (s, n) not in seen: seen.add((s, n))
print(len(seen))
g = defaultdict(list)
for s, n, x in rows: g[s, n].append(x)
for (s, n), xs in sorted(g.items()): print(s, n, len(xs), sum(xs))
t=defaultdict(Counter)
for s, n, x in rows: t[n][s, x] += 1
print(len(t[1]), t[1]["a", 2.5])
for i, (s, n) in enumerate([("p", 1), ("q", 2)]): print(i, s, n)
for i, (s, n) in enumerate(c): print(i, s, n)
for i, (k, v) in enumerate(c.items()): print(i, k[0], v)

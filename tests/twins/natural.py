# Runs in Python and in Sangam, and must print the same: forms that came up in programs written without a second look.
from collections import Counter
words = "b a c a b a".split()
c = Counter(words)
print(c["a"], c["b"], len(c), Counter("hello")["l"], Counter(len(w) for w in words)[1])
def parts(v: str) -> (int, int, int):
    a, b, c = v.split(".")
    return (int(a), int(b), int(c))
for v in ["1.2.3", "10.0.1"]:
    x, y, z = parts(v)
    print(x + y)
rows = {}
rows["p"] = [3, 1, 2]
rows["q"] = [9, 8]
for name, xs in rows.items():
    xs.sort()
    print(name, xs[0], xs[-1])
top = sorted(((len(v), k) for k, v in rows.items()), reverse=True)[:5]
for n, k in top:
    print(n, k)
print(sum((x * 2 for x in [1, 2, 3])), max(((x, -x) for x in [1, 5, 3]), key=lambda t: t[1])[0])
"""A text that stands alone says something to the reader."""
import os, statistics, sys
def halves(xs: [int]) -> float:
    """Half of the median."""
    return statistics.median(xs) / 2
print(halves([5, 1, 3]), statistics.median([4, 1, 3, 2]), os.path.basename("a/b/c.txt"), os.path.join("a", "b", "c"), 1 if os.path.exists("/no/such") else 0)
seen = set()
for m, w in [("a", 1), ("b", 2), ("a", 1)]:
    seen.add((m, w))
print(*sorted({m for m, _ in seen}), len(seen))
for m, w in sorted(seen):
    print(m, w)
import re
for ok in [bool(re.match(r"b", "a\nb", re.M)), bool(re.fullmatch(r"a.b", "a\nb", re.S)), bool(re.search(r"^b", "a\nb", re.M))]:
    print(1 if ok else 0)
print("err", file=sys.stderr)
if len(seen) == 2:
    sys.exit(0)
print("not here")

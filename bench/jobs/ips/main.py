import sys
from collections import defaultdict
by = defaultdict(int)
with open(sys.argv[1]) as f:
    for line in f:
        head, _, rest = line.split('"', 2)
        by[head.split(" ", 1)[0]] += int(rest.split(None, 2)[1])
print(len(by), "addresses")
for k, v in sorted(((k, v) for k, v in by.items() if v > 250000), key=lambda x: (-x[1], x[0]))[:10]:
    print(v, k)

import sys
from collections import Counter
codes, lost = Counter(), Counter()
with open(sys.argv[1]) as f:
    for line in f:
        _, req, rest = line.split('"', 2)
        path, status = req.split(" ", 2)[1], int(rest.split(None, 1)[0])
        codes[status] += 1
        if status == 404:
            lost[path] += 1
for k in sorted(codes):
    print(k, codes[k])
for k, n in sorted(lost.items(), key=lambda x: (-x[1], x[0]))[:10]:
    print(n, k)

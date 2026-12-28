import sys
from collections import defaultdict
status, by = defaultdict(int), defaultdict(int)
with open(sys.argv[1]) as f:
    for line in f:
        _, req, rest = line.split('"', 2)
        st, b, _ = rest.split(None, 2)
        status[int(st)] += 1
        by[req.split(" ", 1)[0]] += int(b)
for k in sorted(status):
    print(k, status[k])
for k in sorted(by):
    print(k, by[k])

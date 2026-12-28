import os, sys; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lots import *
lots, pieces = load()
n = defaultdict(int); m = defaultdict(set)
for l in lots:
    s = street(l)
    if s: n[s] += 1; m[s].add(l['MAPBLKLOT'])
o = sorted(n, key=lambda s: (-n[s], s))
print('next', [(s, n[s]) for s in o[19:22]], file=sys.stderr)
save(1, [f'{s}|{n[s]}|{len(m[s])}' for s in o[:20]])

import os, sys; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lots import *
lots, pieces = load()
D = dense(lots, pieces)
print('16th', D[15][1], float(D[15][0]), 'exact', [(d[1], float(d[0]), float(d[4])) for d in D[:15]], file=sys.stderr)
out = []
for d, b, l, p, a in D[:15]:
    n = defaultdict(int)
    for x in l:
        if street(x): n[street(x)] += 1
    s = min(n, key=lambda s: (-n[s], s)) if n else '-'
    print(b, sorted(n.items(), key=lambda t: -t[1])[:3], {x['BLOCK_NUM'] for x in l}, file=sys.stderr)
    out.append(f'{b}|{len(l)}|{len(p)}|{rnd(a)}|{rnd(d, 1)}|{s}')
save(4, out)

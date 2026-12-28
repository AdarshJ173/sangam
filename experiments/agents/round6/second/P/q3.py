import os, sys; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lots import *
lots, pieces = load()
FT = Fraction('0.09290304')
a = defaultdict(list)
for l in pieces.values():
    if len(l) == 1 and street(l[0]): a[street(l[0])].append(area(l[0]['geometry']) / FT)
o = sorted(a, key=lambda s: (-len(a[s]), s))
print('next', [(s, len(a[s])) for s in o[19:22]], file=sys.stderr)
def med(v):
    v = sorted(v); k = len(v)
    return v[k//2] if k % 2 else (v[k//2-1] + v[k//2]) / 2
print('medians', [float(med(a[s])) for s in o[:20]], file=sys.stderr)
for lim in (2400, 4800):
    print('closest to', lim, sorted((abs(float(x-lim)), s) for s in o[:20] for x in a[s])[:3], file=sys.stderr)
save(3, [f'{s}|{len(a[s])}|{rnd(med(a[s]))}|{sum(x < 2400 for x in a[s])}|{sum(x >= 4800 for x in a[s])}' for s in o[:20]])

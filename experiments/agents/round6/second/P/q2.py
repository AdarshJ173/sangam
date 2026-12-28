import os, sys; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lots import *
lots, pieces = load()
G = [('1',1),('2',2),('3-5',3),('6-9',6),('10-19',10),('20-49',20),('50-99',50),('100-199',100),('200+',200)]
r = {g: [0, 0, Fraction(0)] for g, _ in G}
for l in pieces.values():
    g = [g for g, lo in G if len(l) >= lo][-1]
    r[g][0] += 1; r[g][1] += len(l); r[g][2] += area(l[0]['geometry'])
print([float(v[2]/10000) for v in r.values()], file=sys.stderr)
save(2, [f'{g} {r[g][0]} {r[g][1]} {rnd(r[g][2]/10000, 1)}' for g, _ in G])

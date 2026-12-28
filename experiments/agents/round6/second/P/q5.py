import os, sys; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lots import *
lots, pieces = load()
_, b, _, ps, _ = dense(lots, pieces)[0]
cx, cy = centre([pieces[m][0]['geometry'] for m in ps])
c2 = centre([l['geometry'] for m in ps for l in pieces[m]])
print(b, float(cx), float(cy), 'same with all lots:', c2 == (cx, cy), file=sys.stderr)
r = []
for l in pieces.values():
    if len(l) != 1: continue
    a = area(l[0]['geometry'])
    if a < 5000: continue
    x, y = centre([l[0]['geometry']])
    d2 = ((x-cx)*MX)**2 + ((y-cy)*MY)**2
    r.append((d2, l[0]['BLKLOT'], a, l[0]))
r.sort(key=lambda t: t[:2])
out = []
for d2, k, a, l in r[:20]:
    d = (Decimal(d2.numerator) / Decimal(d2.denominator)).sqrt()
    s = street(l)
    print(k, float(a), d.quantize(Decimal('.0001')), l['FROM_ST'], l['TO_ST'], s, file=sys.stderr)
    out.append(f"{k}|{rnd(a)}|{rnd(Fraction(d))}|{l['FROM_ST'] + ' ' + s if s else '-'}")
save(5, out)
print('21st', r[20][1], float(r[20][0])**.5, file=sys.stderr)

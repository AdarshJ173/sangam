"""Shared by q1..q5: loads the lots with exact coordinates (integers, unit 1e-18 degree)."""
import json, os
from collections import defaultdict
from decimal import Decimal, getcontext
from fractions import Fraction
getcontext().prec = 60
HERE = os.path.dirname(os.path.abspath(__file__))
S = 10**18
MX, MY = 88118, 110992

def _num(s):
    v = Decimal(s) * S
    i = int(v)
    assert i == v, s
    return i

def load():
    with open(HERE + '/data/citylots.json', encoding='utf-8') as f:
        d = json.load(f, parse_float=_num, parse_int=lambda s: int(s) * S)
    lots = []
    for f in d['features']:
        p = f['properties']; p['geometry'] = f['geometry']; lots.append(p)
    pieces = defaultdict(list)          # MAPBLKLOT -> lots in file order
    for l in lots: pieces[l['MAPBLKLOT']].append(l)
    return lots, pieces

def polygons(g):
    if g is None: return []
    if g['type'] == 'Polygon': return [g['coordinates']]
    assert g['type'] == 'MultiPolygon'
    return g['coordinates']

def ring2(r):                            # twice the area, in scaled degrees squared
    x0, y0 = r[0][0], r[0][1]; s = 0
    for a, b in zip(r, r[1:] + r[:1]):
        s += (a[0]-x0)*(b[1]-y0) - (b[0]-x0)*(a[1]-y0)
    return abs(s)

def area(g):                             # exact square metres
    s = 0
    for poly in polygons(g):
        for i, r in enumerate(poly):
            s += ring2(r) if i == 0 else -ring2(r)
    return Fraction(s * MX * MY, 2 * S * S)

def bbox(gs):                            # over the given geometries
    xs = []; ys = []
    for g in gs:
        for poly in polygons(g):
            for r in poly:
                for c in r: xs.append(c[0]); ys.append(c[1])
    return (min(xs), min(ys), max(xs), max(ys)) if xs else None

def centre(gs):
    b = bbox(gs)
    return b and (Fraction(b[0]+b[2], 2*S), Fraction(b[1]+b[3], 2*S))

def street(l):
    if l['STREET'] is None or l['STREET'] == 'UNKNOWN': return None
    return l['STREET'] + (' ' + l['ST_TYPE'] if l['ST_TYPE'] is not None else '')

def rnd(x, d=0):                         # half up, x >= 0, exact
    n = int((Fraction(x) * 10**d * 2 + 1) // 2)
    return str(n) if d == 0 else f'{n // 10**d}.{n % 10**d:0{d}d}'

def save(n, lines):
    os.makedirs(HERE + '/out', exist_ok=True)
    t = ''.join(x + '\n' for x in lines)
    with open(f'{HERE}/out/{n}.txt', 'w', encoding='utf-8', newline='') as f: f.write(t)
    print(t, end='')

def blocks(lots, pieces):                # block -> (lots, piece ids, area)
    bl = defaultdict(list); bp = defaultdict(dict)
    for l in lots:
        b = l['BLOCK_NUM'][:4]; bl[b].append(l); bp[b][l['MAPBLKLOT']] = 1
    return {b: (bl[b], list(bp[b]), sum(area(pieces[m][0]['geometry']) for m in bp[b])) for b in bl}

def dense(lots, pieces):                 # blocks of 2,000 m2 or more, densest first
    r = [(Fraction(len(l) * 10000) / a, b, l, p, a)
         for b, (l, p, a) in blocks(lots, pieces).items() if a >= 2000]
    r.sort(key=lambda t: (-t[0], t[1]))
    return r

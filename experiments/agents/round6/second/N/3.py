from common import *
cs = commits(); ix = bottle_index(cs)
m = defaultdict(list)
for c in cs:
    if c.upd and c.date[:4] == '2026':
        b = bottle_for(ix, c); m[c.date[:7]].append(b.t - c.t if b else None)
out = []
for k, v in sorted(m.items()):
    w = [x for x in v if x is not None]
    out.append('%s %d %d %d %d' % (k, len(v), len(v) - len(w), pos(w, 5) // 60, pos(w, 9) // 60))
save(3, out)

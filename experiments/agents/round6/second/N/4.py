from common import *
cs = commits(); ix = bottle_index(cs)
T0 = int(datetime(2026, 12, 1, tzinfo=timezone.utc).timestamp())
us = [(c.t, b.t if (b := bottle_for(ix, c)) else None) for c in cs if c.upd and c.t >= T0]
out = []
for i in range(27):
    a = T0 + i * 86400; e = a + 86400
    day = [(t, b) for t, b in us if a <= t < e]
    w = [b - t for t, b in day if b is not None]
    back = sum(1 for t, b in us if t < e and (b is None or b >= e))
    out.append('%s %d %s %d' % (utc_day(a), len(day), pos(w, 5) // 60 if w else '-', back))
save(4, out)

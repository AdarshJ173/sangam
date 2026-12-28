from common import *
y = defaultdict(lambda: [0, 0, 0, set(), 0])
for c in commits():
    r = y[c.date[:4]]
    r[0] += 1
    if c.parents: r[1] += 1
    if c.upd: r[2] += 1; r[3].add(c.upd[0])
    if c.bot: r[4] += 1
save(1, ['%s %d %d %d %d %d' % (k, r[0], r[1], r[2], len(r[3]), r[4]) for k, r in sorted(y.items())])

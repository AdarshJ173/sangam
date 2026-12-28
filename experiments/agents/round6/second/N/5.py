from common import *
cs = commits(); ix = bottle_index(cs)
pr = defaultdict(list)
for c in cs:
    if c.parents: pr[c.parents[1]].append(c)
L = {len(k) for k in pr}
rows = []
for c in cs:
    if c.upd and utc_day(c.t) in ('2026-12-24', '2026-12-25', '2026-12-26'):
        b = bottle_for(ix, c)
        if b: rows.append((c.t - b.t, c.upd[0], c.upd[1], b))
rows.sort(key=lambda r: r[:3])
out = []
for w, n, v, b in rows[:20]:
    p = '-'
    for l in L:
        for m in pr.get(b.hash[:l], ()):
            g = re.match(rb'Merge pull request #(\d+) from ', m.subject)
            if g: p = g[1].decode()
    out.append('%s %s %d %s' % (n.decode(), v.decode(), -w // 3600, p))
save(5, out)

from common import *
n = defaultdict(lambda: [0, 0])
for c in commits():
    if c.upd and c.date[:4] in ('2025', '2026'): n[c.upd[0]][c.date[:4] == '2026'] += 1
top = sorted(n.items(), key=lambda kv: (kv[1][0] - kv[1][1], kv[0]))[:20]
save(2, ['%s %d %d %d' % (k.decode(), a, b, b - a) for k, (a, b) in top])

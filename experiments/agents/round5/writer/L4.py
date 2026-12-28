import sys;sys.path.insert(0,'/tmp/questions/scripts')
import collections as C,re
from util import *
from lutil import *
G=C.defaultdict(C.Counter);ex=C.defaultdict(list)
K=['none','bisection','build','test','crash','other']
for h,a,d,m in commits():
    if d[:4]<'2019':continue
    for i,l in enumerate(m):
        if l.startswith(b'Reason for revert:'):
            t=[l[18:]]
            for q in m[i+1:]:
                if not q.strip():break
                t.append(q)
            s=b' '.join(t).decode('utf8','replace').lower()
            s=re.sub(r'https?://\S*','',s)
            k='none' if not s.strip() else 'bisection' if 'luci bisection' in s else 'build' if 'compil' in s or 'build' in s else 'test' if 'test' in s or 'flak' in s else 'crash' if 'crash' in s else 'other'
            G[d[:4]][k]+=1;ex[k].append(s);break
import random;random.seed(3)
for k in('test','build','other','none'):print(k,[x[:110] for x in random.sample(ex[k],8)],file=sys.stderr)
save('L4',[f"{y},{sum(G[y].values())},"+','.join(rnd(F(G[y][k]*100,sum(G[y].values())),1) for k in K) for y in sorted(G)])

import sys;sys.path.insert(0,'/tmp/questions/scripts')
import collections as C,re
from util import *
from lutil import *
N=C.defaultdict(C.Counter);S=C.Counter();W=C.defaultdict(set)
for h,a,d,m in commits():
    y=d[:4]
    if y<'2025' or automated(a):continue
    r=set()
    for l in m:
        if l.startswith(b'Reviewed-by: '):
            l=l.decode('utf8','replace');i=l.rfind('<');j=l.rfind('>')
            if i>=0 and j>i:r.add(l[i+1:j].lower())
            else:print('odd',l)
    r.discard(a)
    for x in r:
        N[y][x]+=1
        if y=='2026':W[x].add(a);S[x]+=len(r)==1
o=sorted(N['2026'].items(),key=lambda t:(-t[1],t[0]))[:20]
save('L5',[f"{x},{n},{N['2025'][x]},{len(W[x])},{rnd(F(S[x]*100,n),1)}" for x,n in o[:20]])

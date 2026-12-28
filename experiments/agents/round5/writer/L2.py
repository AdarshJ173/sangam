import sys;sys.path.insert(0,'/tmp/questions/scripts')
import collections as C,re
from util import *
from lutil import *
R=re.compile(rb'This reverts commit ([0-9a-f]{40})(?![0-9a-f])')
info={};rev={};N=C.Counter()
for h,a,d,m in commits():
    if d[:4]>='2018' and not automated(a):info[h]=d;N[d[:4]]+=1
    for l in m:
        x=R.match(l)
        if x:
            t=when(d);k=x[1].decode()
            if k not in rev or t<rev[k]:rev[k]=t
G=C.defaultdict(list)
for k,t in rev.items():
    if k in info:G[info[k][:4]].append(int((t-when(info[k])).total_seconds()))
print('neg',sum(x<0 for v in G.values() for x in v))
save('L2',[f"{y},{N[y]},{len(G[y])},{rnd(F(len(G[y])*100,N[y]),2)},{rnd(med(G[y])/3600,1)},{rnd(F(sum(x<=86400 for x in G[y])*100,len(G[y])),1)}" for y in sorted(N)])

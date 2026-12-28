import sys;sys.path.insert(0,'/tmp/questions/scripts')
import collections as C,re
from util import *
from lutil import *
R=re.compile(rb'This reverts commit ([0-9a-f]{40})(?![0-9a-f])')
tag={};rev=set();who=C.defaultdict(set)
for h,a,d,m in commits():
    if d[:4]>='2025' and not automated(a):
        s=next(l.strip() for l in m if l.strip()).decode('utf8','replace')
        if s[0]=='[' and ']' in s:
            t=s[1:s.index(']')].strip().lower()
            if t:tag[h]=t;who[t].add(a)
    for l in m:
        x=R.match(l)
        if x:rev.add(x[1].decode())
T=C.Counter(tag.values());X=C.Counter(t for h,t in tag.items() if h in rev)
o=sorted((-F(X[t],n),t) for t,n in T.items() if n>=300);print(len(o),o[14:17])
save('L3',[f"{t}|{T[t]}|{len(who[t])}|{X[t]}|{rnd(-f*100,2)}" for f,t in o[:15]])

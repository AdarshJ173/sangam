import sys;sys.path.insert(0,'/tmp/questions/scripts')
import re,collections as C
from lutil import *
from util import *
sub=0;G=C.defaultdict(C.Counter);T=C.Counter();TS=C.Counter();u=0
for h,a,d,m in commits():
    if d[:4]<'2019':continue
    s=next(l for l in m if l.strip())
    if d[:4]>='2025' and s[:1] in b' \t':sub+=1;print('indented subject',s[:60],automated(a))
    if s[:1]==b'[' and b']' not in s and d[:4]>='2025':u+=1
    msg=b'\n'.join(m)
    x=re.search(rb'(?m)^Reason for revert:((?:.*\n?)(?:[ \t]*[^ \t\n].*\n?)*)',msg)
    if x:
        t=re.sub(rb'https?://[^ \t\n\r\f\v]*',b'',x[1].replace(b'\n',b' ').lower())
        k='none' if not t.strip() else next((n for n,p in(('bisection',(b'luci bisection',)),('build',(b'compil',b'build')),('test',(b'test',b'flak')),('crash',(b'crash',))) if any(q in t for q in p)),'other')
        G[d[:4]][k]+=1
print(sub,'unclosed',u)
o=[f"{y},{sum(G[y].values())},"+','.join(rnd(F(G[y][k]*100,sum(G[y].values())),1) for k in('none','bisection','build','test','crash','other')) for y in sorted(G)]
print(o==open('/tmp/questions/answers/L4.txt').read().split('\n')[:-1]);print(*o,sep='\n')

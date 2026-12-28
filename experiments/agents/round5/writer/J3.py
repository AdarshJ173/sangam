import sys;sys.path.insert(0,'/tmp/questions/scripts')
import json,collections as C
from util import *
W=C.defaultdict(C.Counter);T=C.Counter();A=C.defaultdict(C.Counter)
for l in open('/tmp/r5/J/cve.jsonl','rb'):
    r=json.loads(l);m=r['cveMetadata']
    if m['state']!='PUBLISHED':continue
    y=m['datePublished'][:4]
    if y not in('2025','2026'):continue
    s={d['cweId'] for c in [r['containers']['cna']]+r['containers'].get('adp',[]) for p in c.get('problemTypes',[]) for d in p.get('descriptions',[]) if d.get('cweId')}
    if s:T[y]+=1
    for w in s:
        W[y][w]+=1
        if y=='2026':A[w][m['assignerShortName']]+=1
print(T,[w for y in W for w in W[y] if not __import__('re').fullmatch(r'CWE-\d+',w)][:20])
o=sorted(W['2026'].items(),key=lambda t:(-t[1],t[0]))[:20]
L=[]
for w,n in o:
    a=F(W['2025'][w]*100,T['2025']);b=F(n*100,T['2026'])
    q=sorted(A[w].items(),key=lambda t:(-t[1],t[0]))
    if q[0][1]==q[1][1]:print('tie',w,q[:2])
    L.append((b-a,w,W['2025'][w],n,a,b,q[0]))
L.sort(key=lambda t:(-t[0],t[1]))
save('J3',[f"{w},{x},{n},{rnd(a,2)},{rnd(b,2)},{rnd(d,2)},{q[0]},{q[1]}" for d,w,x,n,a,b,q in L])

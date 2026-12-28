import sys;sys.path.insert(0,'/tmp/questions/scripts')
import json,collections as C
from util import *
Y=C.defaultdict(C.Counter)
for l in open('/tmp/r5/J/cve.jsonl','rb'):
    m=json.loads(l)['cveMetadata']
    if m['state']=='PUBLISHED':Y[m['datePublished'][:4]][m['assignerShortName']]+=1
a,b=Y['2025'],Y['2026'];tot=sum(b.values())-sum(a.values())
r=sorted(((b[k]-a[k],k) for k in set(a)|set(b)),key=lambda t:(-t[0],t[1]))
print('17th..',r[12:18])
save('J2',[f"{k},{a[k]},{b[k]},{d},{rnd(F(d*100,tot),1)}" for d,k in r[:15]])

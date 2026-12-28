import sys;sys.path.insert(0,'/tmp/questions/scripts')
import json,collections as C
from util import *
Y=C.defaultdict(C.Counter)
for l in open('/tmp/r5/J/cve.jsonl','rb'):
    m=json.loads(l)['cveMetadata']
    if m['state']=='PUBLISHED':Y[int(m['datePublished'][:4])][m['assignerShortName']]+=1
N={y:sum(c.values()) for y,c in Y.items()}
save('J1',[f"{y},{N[y]},{rnd(F((N[y]-N[y-1])*100,N[y-1]),1)},{len(Y[y])},{rnd(F(sum(sorted(Y[y].values())[-5:])*100,N[y]),1)}" for y in range(2017,2027)])

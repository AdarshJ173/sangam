import sys;sys.path.insert(0,'/tmp/questions/scripts')
import json,collections as C,datetime as D
from util import *
V=C.defaultdict(list)
for l in open('/tmp/r5/J/cve.jsonl','rb'):
    r=json.loads(l);m=r['cveMetadata']
    if m['state']!='PUBLISHED':continue
    k=[x['other']['content']['dateAdded'] for a in r['containers'].get('adp',[]) for x in a.get('metrics',[]) if x.get('other',{}).get('type')=='kev']
    if not k or k[0]<'2024-01-01':continue
    lag=(D.date.fromisoformat(k[0])-D.date.fromisoformat(m['datePublished'][:10])).days
    for v in {(a.get('vendor')or'').strip().lower() for a in r['containers']['cna'].get('affected',[])}-{'','n/a'}:V[v].append(lag)
o=sorted(((v,l) for v,l in V.items() if len(l)>=5),key=lambda t:(-len(t[1]),t[0]))
save('J4',[f"{v}|{len(l)}|{rnd(med(l),1)}|{sum(x<=0 for x in l)}|{sum(x>30 for x in l)}" for v,l in o])

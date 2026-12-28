import sys;sys.path.insert(0,'/tmp/questions/scripts')
import json,collections as C
from util import *
L=[];st=C.Counter()
for l in open('/tmp/r5/J/cve.jsonl','rb'):
    r=json.loads(l,parse_float=F,parse_int=F);m=r['cveMetadata']
    if m['state']!='PUBLISHED' or m['datePublished'][:10]<'2026-12-01':continue
    st['new']+=1
    cn=r['containers']['cna'];ad=r['containers'].get('adp',[])
    o=[x['other'] for a in ad for x in a.get('metrics',[]) if 'other' in x]
    ss={};
    for x in o:
        if x['type']=='ssvc':
            for q in x['content']['options']:ss.update(q)
    if ss.get('Exploitation') not in('poc','active') or ss.get('Automatable')!='yes' or ss.get('Technical Impact')!='total':continue
    st['ssvc']+=1
    if any(x['type']=='kev' for x in o):st['kev']+=1;continue
    t=any('unauthenticated' in d['value'].lower() for d in cn['descriptions'])
    if not t:st['nounauth',]+=1;continue
    s=[x[k]['baseScore'] for c in [cn]+ad for x in c.get('metrics',[]) for k in x if k.startswith('cvss') and 'baseScore' in x[k]]
    if not s or max(s)<F(98,10):st['low']+=1;continue
    a=cn['affected'][0]
    L.append((-max(s),tuple(map(int,m['cveId'].split('-')[1:])),m['cveId'],m['datePublished'][:10],m['assignerShortName'],a.get('vendor'),a.get('product')))
L.sort(key=lambda t:t[:2]);print(st)
save('J5',[f"{i}|{d}|{rnd(-s,1)}|{v}|{p}|{e}" for s,_,i,d,e,v,p in L])

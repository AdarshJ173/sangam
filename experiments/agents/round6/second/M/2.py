import json,os,collections as C
from fractions import Fraction as F
from decimal import Decimal
D=os.path.dirname(os.path.abspath(__file__))+'/data/';O=os.path.dirname(os.path.abspath(__file__))+'/out/'
d=json.load(open(D+'countries.json',encoding='utf-8'),parse_float=Decimal)
L=C.defaultdict(list)
for e in d:
    if e['unMember'] is True:
        assert len(set(e['languages'].values()))==len(e['languages'])
        for v in e['languages'].values():L[v].append(e)
if os.environ.get('DBG'):
    for x in ('Sotho','Southern Sotho','Romanian','Moldavian','Norwegian','Tswana','German','Swiss German','Austro-Bavarian German'):print(x,[(e['name']['common'],e['languages']) for e in L[x]][:4])
    print([(k,len(v)) for k,v in L.items() if len(v)==2])
rows=[]
for k,v in L.items():
    if len(v)<3:continue
    a=sum(F(e['area']) for e in v);big=max(e['area'] for e in v)
    b=[e['name']['common'] for e in v if e['area']==big];assert len(b)==1
    rows.append((k,len(v),sum(len(e['languages'])==1 for e in v),a,b[0]))
rows.sort(key=lambda r:(-r[1],-r[3]))
assert len({(r[1],r[3]) for r in rows})==len(rows)
with open(O+'2.txt','w',encoding='utf-8',newline='\n') as f:
    for r in rows:f.write(f"{r[0]}|{r[1]}|{r[2]}|{int(r[3]+F(1,2))}|{r[4]}\n")

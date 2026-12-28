import csv,json,re,os
from collections import Counter,defaultdict
from fractions import Fraction
M='/tmp/r6/M/';O='/tmp/questions6/answers/'
def rd(f):
    with open(M+f,encoding='utf8',newline='') as h: return list(csv.reader(h))
def save(n,L): open(O+n,'w',encoding='utf8').write('\n'.join(L)+'\n');print('==',n,len(L));print('\n'.join(L))
A,L,R=rd('airports.dat'),rd('airlines.dat'),rd('routes.dat')
iata={r[4]:r for r in A if r[4]!='\\N'};al={r[0]:r[1] for r in L}
dest=defaultdict(set);n=Counter();by=defaultdict(Counter)
for r in R: dest[r[2]].add(r[4]);n[r[2]]+=1;by[r[2]][r[1]]+=1
out=[]
for a in sorted(dest,key=lambda a:(-len(dest[a]),a))[:15]:
    if '\\N' in by[a]: print('NOTE no airline id',a,by[a]['\\N'])
    i,k=min(((i,k) for i,k in by[a].items()),key=lambda t:(-t[1],al.get(t[0],'?')))
    print('NOTE top2',a,by[a].most_common(2))
    s=Fraction(k*1000,n[a]);assert s%1!=Fraction(1,2),a
    s=int(s+Fraction(1,2))
    out.append('|'.join([a,iata[a][3],str(len(dest[a])),str(len({iata[d][3] for d in dest[a] if d in iata})),al[i],f'{s//10}.{s%10}']))
save('M1.txt',out)
J=json.load(open(M+'countries.json',encoding='utf8'));g=defaultdict(list)
for c in J:
    if c['unMember']:
        for k,v in c['languages'].items(): g[v].append(c)
print('NOTE code/name clash',len({(k,v) for c in J for k,v in c['languages'].items()}),len({v for c in J for v in c['languages'].values()}))
rows=[]
for l,cs in g.items():
    if len(cs)<3: continue
    t=sum(c['area'] for c in cs);big=max(cs,key=lambda c:c['area'])
    if t!=int(t): print('NOTE frac',l,t)
    rows.append((-len(cs),-t,l,sum(len(c['languages'])==1 for c in cs),big['name']['common']))
rows.sort();save('M2.txt',[f'{l}|{-a}|{o}|{round(-t)}|{b}' for a,t,l,o,b in rows])
ev=[]
for s in open(M+'bgl.log',newline='').read().split('\r\n'):
    if s:
        p=s.split(' ',9)
        if p[8]=='FATAL': ev.append((int(p[1]),p[3],p[4],p[7]))
G=[];gaps=[]
for e in ev:
    if G and e[0]-G[-1][-1][0]<=600: G[-1].append(e)
    else: G.append([e])
gaps=[b[0]-a[0] for a,b in zip(ev,ev[1:])];print('NOTE gaps near',[x for x in gaps if 500<x<700])
out=[]
for x in G:
    if len(x)<5: continue
    c=Counter(e[3] for e in x);out.append(f"{x[0][2][:19]} {x[-1][0]-x[0][0]} {len(x)} {len({e[1].split('-')[0] for e in x})} {len({e[1] for e in x})} {min(c,key=lambda k:(-c[k],k))}")
save('M3.txt',out)
def pys(d): return [os.path.join(q,f) for q,_,fs in os.walk(M+'click/'+d) for f in fs if f.endswith('.py')]
rdf=lambda f:open(f,encoding='utf8').read()
init=M+'click/src/click/__init__.py'
T=[rdf(f) for f in pys('tests')];E=[rdf(f) for f in pys('examples')];S=[rdf(f) for f in pys('src') if f!=init];print(len(T),len(E),len(S))
rows=[]
for m,x,y in re.findall(r'^from \.(\w+) import (\w+) as (\w+)$',rdf(init),re.M):
    assert x==y;r=re.compile(r'(?<![A-Za-z0-9_])'+x+r'(?![A-Za-z0-9_])')
    t,e,s=[sum(bool(r.search(q)) for q in Z) for Z in(T,E,S)]
    if t<=1: rows.append((t,x,m,e,s))
save('M4.txt',[f'{x} {m} {t} {e} {s}' for t,x,m,e,s in sorted(rows)])
adj=defaultdict(set)
for r in R: adj[r[2]].add(r[4])
seen={'KEF'};fr={'KEF'};C={'Iceland'};k=0;out=[]
while True:
    fr=set().union(*(adj.get(a,set()) for a in fr))-seen
    if not fr: break
    k+=1;seen|=fr;nc={iata[a][3] for a in fr if a in iata}-C;C|=nc
    out.append(f'{k} {len(fr)} {len(seen)-1} {len(nc)}')
out.append(f"unreachable {len({x for r in R for x in(r[2],r[4])}-seen)}")
save('M5.txt',out)

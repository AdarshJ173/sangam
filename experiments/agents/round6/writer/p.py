import json,math,re
from collections import Counter,defaultdict
O='/tmp/questions6/answers/'
def save(n,L): open(O+n,'w',encoding='utf8').write('\n'.join(L)+'\n');print('==',n,len(L));print('\n'.join(L))
F=json.load(open('/tmp/r6/P/citylots.json'))['features']
def r(x,k=0):
    y=x*10**k;fr=y-math.floor(y)
    if abs(fr-.5)<1e-4: print('NOTE near half',x)
    z=math.floor(y+.5);return str(z) if k==0 else f'{z/10**k:.{k}f}'
def street(p): return None if p['STREET'] in(None,'UNKNOWN') else p['STREET']+(' '+p['ST_TYPE'] if p['ST_TYPE'] else '')
def polys(g): return [g['coordinates']] if g['type']=='Polygon' else g['coordinates']
def ring(R):
    x0,y0=R[0][:2];q=[((a[0]-x0)*88118,(a[1]-y0)*110992) for a in R];return abs(sum(a[0]*b[1]-b[0]*a[1] for a,b in zip(q,q[1:]+q[:1])))/2
def area(g): return 0.0 if not g else sum(ring(p[0])-sum(ring(h) for h in p[1:]) for p in polys(g))
n=Counter();ld=defaultdict(set);land=defaultdict(list)
for f in F:
    p=f['properties'];s=street(p);land[p['MAPBLKLOT']].append(f)
    if s: n[s]+=1;ld[s].add(p['MAPBLKLOT'])
o=sorted(n,key=lambda s:(-n[s],s));save('P1.txt',[f'{s}|{n[s]}|{len(ld[s])}' for s in o[:20]])
print('NOTE odd street names',[s for s in n if s!=s.strip() or '  ' in s or '|' in s][:5], [ (s) for s in o[:20]])
ar={k:area(v[0]['geometry']) for k,v in land.items()}
print('NOTE first null others not',[k for k,v in land.items() if not v[0]['geometry'] and any(f['geometry'] for f in v)])
B=[(1,1,'1'),(2,2,'2'),(3,5,'3-5'),(6,9,'6-9'),(10,19,'10-19'),(20,49,'20-49'),(50,99,'50-99'),(100,199,'100-199'),(200,1e9,'200+')];out=[]
for a,b,t in B:
    k=[x for x in land if a<=len(land[x])<=b];out.append(f'{t} {len(k)} {sum(len(land[x]) for x in k)} {r(sum(ar[x] for x in k)/1e4,1)}')
save('P2.txt',out)
S=defaultdict(list)
for k,v in land.items():
    if len(v)==1 and street(v[0]['properties']): S[street(v[0]['properties'])].append(ar[k]/.09290304)
out=[]
for s in sorted(S,key=lambda s:(-len(S[s]),s))[:20]:
    w=sorted(S[s]);m=len(w);md=(w[(m-1)//2]+w[m//2])/2
    for q in w:
        if min(abs(q-2400),abs(q-4800))<1e-3: print('NOTE near bound',s,q)
    out.append(f'{s}|{m}|{r(md)}|{sum(q<2400 for q in w)}|{sum(q>=4800 for q in w)}')
save('P3.txt',out)
bl=defaultdict(list)
for f in F: bl[f['properties']['BLOCK_NUM'][:4]].append(f)
rows=[]
for b,v in bl.items():
    ks={f['properties']['MAPBLKLOT'] for f in v};a=sum(ar[k] for k in ks)
    if abs(a-2000)<.01: print('NOTE near 2000',b)
    if a>=2000: rows.append((len(v)/a*1e4,b,len(v),len(ks),a,Counter(filter(None,(street(f['properties']) for f in v)))))
rows.sort(key=lambda t:-t[0])
save('P4.txt',[f"{b}|{l}|{k}|{r(a)}|{r(d,1)}|{min(c,key=lambda s:(-c[s],s)) if c else '-'}" for d,b,l,k,a,c in rows[:15]])
print('NOTE',[(x[0],x[1]) for x in rows[:17]],[x[5].most_common(2) for x in rows[:15]])
def box(gs):
    q=[c for g in gs for p in polys(g) for R in p for c in R];xs=[c[0] for c in q];ys=[c[1] for c in q];return (min(xs)+max(xs))/2,(min(ys)+max(ys))/2
D=rows[0][1];C=box([land[k][0]['geometry'] for k in {f['properties']['MAPBLKLOT'] for f in bl[D]} if land[k][0]['geometry']])
out=[]
for k,v in land.items():
    if len(v)==1 and ar[k]>=5000:
        c=box([v[0]['geometry']]);out.append((math.hypot((c[0]-C[0])*88118,(c[1]-C[1])*110992),v[0]['properties'],ar[k]))
out.sort(key=lambda t:t[0])
save('P5.txt',[f"{p['BLKLOT']}|{r(a)}|{r(d)}|{p['FROM_ST']+' '+street(p) if street(p) else '-'}" for d,p,a in out[:20]])
print('NOTE',len(out),[round(x[0],2) for x in out[:22]])

import re,time
from collections import Counter,defaultdict
from datetime import datetime,timezone,timedelta
O='/tmp/questions6/answers/'
def save(n,L): open(O+n,'w',encoding='utf8').write('\n'.join(L)+'\n');print('==',n,len(L));print('\n'.join(L))
commits=[];c=None;state=0
for l in open('/tmp/r6/N/brew-log.txt','rb'):
    l=l.rstrip(b'\n').decode('utf8','surrogateescape')
    if l.startswith('commit '): c=dict(h=l[7:],p=None,s=None);commits.append(c)
    elif l.startswith('Merge: '): c['p']=l[7:].split()
    elif l.startswith('Date:'): c['d']=l[5:].strip()
    elif l.startswith('    ') and c['s'] is None: c['s']=l[4:]
V=re.compile(r'([^ :]+) (v?[0-9][^ ]*)');B=re.compile(r'([^ ]+): (?:update|add) ([^ ]+) bottle\.')
V2=re.compile(r'([^\s:]+) (v?\d\S*)')
y=defaultdict(lambda:[0]*5);fy=defaultdict(set);ups=[];bot=defaultdict(list);per=defaultdict(Counter);diff=[]
for c in commits:
    s=c['s'] or '';Y=c['d'][:4];y[Y][0]+=1
    c['t']=int(datetime.strptime(c['d'],'%Y-%m-%d %H:%M:%S %z').timestamp())
    if c['p']: y[Y][1]+=1;continue
    m=V.fullmatch(s)
    if bool(m)!=bool(V2.fullmatch(s)): diff.append(s)
    if m: y[Y][2]+=1;fy[Y].add(m[1]);ups.append((c['t'],m[1],m[2],c['d']));per[Y][m[1]]+=1
    m=B.fullmatch(s)
    if m: y[Y][4]+=1;bot[m[1],m[2]].append((c['t'],c['h']))
print('NOTE regex differences',diff[:10],'near misses',[c['s'] for c in commits if c['s'] and not c['p'] and re.fullmatch(r'\S+:? +v?\d\S* *',c['s']) and not V.fullmatch(c['s'])][:20])
save('N1.txt',[f'{k} {v[0]} {v[1]} {v[2]} {len(fy[k])} {v[4]}' for k,v in sorted(y.items())])
a,b=per['2025'],per['2026'];r=sorted(set(a)|set(b),key=lambda f:(a[f]-b[f],f))
save('N2.txt',[f'{f} {a[f]} {b[f]} {b[f]-a[f]}' for f in r[:20]]);print('NOTE next',[(f,b[f]-a[f]) for f in r[18:23]])
U=[]
for t,f,v,d in ups:
    if d[:4] in('2026',) or t>=datetime(2026,1,1,tzinfo=timezone.utc).timestamp():
        x=[q for q in bot.get((f,v),[]) if q[0]>=t];U.append((t,f,v,d,min(x) if x else None))
        if x and sum(q[0]==min(x)[0] for q in x)>1: print('NOTE tie bottle',f,v)
mo=defaultdict(list)
for u in U:
    if u[3][:4]=='2026': mo[u[3][:7]].append(u)
out=[]
for m in sorted(mo):
    w=sorted(u[4][0]-u[0] for u in mo[m] if u[4]);n=len(w)
    out.append(f'{m} {len(mo[m])} {len(mo[m])-n} {w[(n+1)//2-1]//60} {w[(9*n+9)//10-1]//60}')
save('N3.txt',out)
t0=int(datetime(2026,12,1,tzinfo=timezone.utc).timestamp());out=[]
for i in range(27):
    s,e=t0+i*86400,t0+(i+1)*86400
    x=[u for u in U if s<=u[0]<e];w=sorted(u[4][0]-u[0] for u in x if u[4]);n=len(w)
    out.append(f"2026-12-{i+1:02d} {len(x)} {w[(n+1)//2-1]//60} {sum(t0<=u[0]<e and (u[4] is None or u[4][0]>=e) for u in U)}")
save('N4.txt',out)
s,e=t0+23*86400,t0+26*86400
x=[u for u in U if s<=u[0]<e and u[4]];x.sort(key=lambda u:(-(u[4][0]-u[0]),u[1]))
par=defaultdict(list)
for c in commits:
    if c['p']: par[c['p'][1]].append(c)
out=[]
for u in x[:20]:
    ms=[c for k in range(7,41) for c in par.get(u[4][1][:k],[])]
    if len(ms)!=1: print('NOTE merges',u,len(ms))
    pr=re.match(r'Merge pull request #(\d+) from ',ms[0]['s'])[1] if ms else '-'
    out.append(f"{u[1]} {u[2]} {(u[4][0]-u[0])//3600} {pr}")
save('N5.txt',out);print('NOTE cut',[(u[1],u[4][0]-u[0]) for u in x[:24]],len(x))

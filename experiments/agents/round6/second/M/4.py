import os,re
D=os.path.dirname(os.path.abspath(__file__))+'/data/click/';O=os.path.dirname(os.path.abspath(__file__))+'/out/'
def py(s):
    o=[]
    for r,_,fs in os.walk(D+s,followlinks=True):
        for x in fs:
            if x.endswith('.py'):o.append(os.path.join(r,x))
    return sorted(o)
rd=lambda p:open(p,encoding='utf-8').read()
init=D+'src/click/__init__.py'
N=re.findall(r'^from \.(\w+) import (\w+) as \2$',rd(init),re.M)
if os.environ.get('DBG'):print(len(N),len([l for l in rd(init).split('\n') if l.startswith('from .')]))
T,E,S=py('tests'),py('examples'),[p for p in py('src') if os.path.normpath(p)!=os.path.normpath(init)]
if os.environ.get('DBG'):print(len(T),len(E),len(S))
T,E,S=[[rd(p) for p in x] for x in(T,E,S)]
rows=[]
for m,n in N:
    r=re.compile(r'(?<!\w)'+n+r'(?!\w)')
    a,b,c=[sum(bool(r.search(t)) for t in x) for x in(T,E,S)]
    if a<=1:rows.append((n,m,a,b,c))
rows.sort(key=lambda r:(r[2],r[0]))
with open(O+'4.txt','w',newline='\n') as f:
    for r in rows:print(*r,file=f)

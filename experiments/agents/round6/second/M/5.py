import csv,os,collections as C
D=os.path.dirname(os.path.abspath(__file__))+'/data/';O=os.path.dirname(os.path.abspath(__file__))+'/out/'
rd=lambda f:list(csv.reader(open(D+f,encoding='utf-8',newline='')))
AP={p[4]:p[3] for p in rd('airports.dat') if p[4] not in('\\N','')}
G=C.defaultdict(set);allp=set()
for r in rd('routes.dat'):G[r[2]].add(r[4]);allp|={r[2],r[4]}
seen={'KEF'};fr={'KEF'};co={'Iceland'};k=0
with open(O+'5.txt','w',newline='\n') as f:
    while 1:
        fr={d for s in fr for d in G[s]}-seen
        if not fr:break
        k+=1;seen|=fr;new={AP[a] for a in fr if a in AP}-co;co|=new
        if os.environ.get('DBG'):print(k,'noairport',[a for a in fr if a not in AP][:60],sorted(new) if k>1 else len(new))
        print(k,len(fr),len(seen)-1,len(new),file=f)
    print('unreachable',len(allp-seen),file=f)
if os.environ.get('DBG'):print(AP['KEF'],len(allp),sorted(allp-seen))

import csv,collections as C,os
D=os.path.dirname(os.path.abspath(__file__))+'/data/';O=os.path.dirname(os.path.abspath(__file__))+'/out/'
rd=lambda f:list(csv.reader(open(D+f,encoding='utf-8',newline='')))
R=rd('routes.dat');AP={p[4]:p[3] for p in rd('airports.dat') if p[4] not in('\\N','')};AL={a[0]:a[1] for a in rd('airlines.dat')}
dest=C.defaultdict(set);n=C.Counter();by=C.defaultdict(C.Counter)
for r in R:
    dest[r[2]].add(r[4]);n[r[2]]+=1;by[r[2]][r[1]]+=1
top=sorted(dest,key=lambda a:(-len(dest[a]),a))
if os.environ.get('DBG'):
    print([(a,len(dest[a])) for a in top[:18]])
    for a in top[:15]:
        print(a,n[a],[(i,AL.get(i),k) for i,k in by[a].most_common(3)],'N:',by[a]['\\N'],'missing ids:',{i:k for i,k in by[a].items() if i not in AL},'missing dest',[d for d in dest[a] if d not in AP],'dupnames',[x for x,k in C.Counter(AL.get(i) for i in by[a]).items() if k>1],AP.get(a))
with open(O+'1.txt','w',encoding='utf-8',newline='\n') as f:
    for a in top[:15]:
        names=C.Counter()
        for i,k in by[a].items():
            if i in AL:names[AL[i]]+=k
        nm,k=min(names.items(),key=lambda x:(-x[1],x[0]))
        t=(2000*k+n[a])//(2*n[a])
        f.write(f"{a}|{AP[a]}|{len(dest[a])}|{len({AP[d] for d in dest[a] if d in AP})}|{nm}|{t//10}.{t%10}\n")

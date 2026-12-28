import os,collections as C
D=os.path.dirname(os.path.abspath(__file__))+'/data/';O=os.path.dirname(os.path.abspath(__file__))+'/out/'
ev=[]
for l in open(D+'bgl.log',encoding='utf-8',newline=''):
    p=l.rstrip('\r\n').split(' ',9)
    if p[8]=='FATAL':ev.append(p)
inc=[]
for p in ev:
    if inc and int(p[1])-int(inc[-1][-1][1])<=600:inc[-1].append(p)
    else:inc.append([p])
if os.environ.get('DBG'):
    print(len(inc),C.Counter(map(len,inc)));print({p[3].split('-')[0] for p in ev},[p for p in ev if p[3]!=p[5]])
    print(C.Counter(p[7] for p in ev));print(sorted(b-a for a,b in zip([int(p[1]) for p in ev],[int(p[1]) for p in ev][1:]) if 500<b-a<800))
with open(O+'3.txt','w',newline='\n') as f:
    for i in inc:
        if len(i)<5:continue
        c=C.Counter(p[7] for p in i);m=min(c,key=lambda k:(-c[k],k))
        if os.environ.get('DBG'):print(i[0][4],c)
        print(i[0][4].rsplit('.',1)[0],int(i[-1][1])-int(i[0][1]),len(i),len({p[3].split('-')[0] for p in i}),len({p[3] for p in i}),m,file=f)

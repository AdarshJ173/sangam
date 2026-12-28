import sys;sys.path.insert(0,'/tmp/questions/scripts')
import csv,collections as C,datetime as D
from util import *
K='/tmp/r5/K/uber-raw-data-';d=C.Counter()
for m in 'apr may jun jul aug sep'.split():
    r=csv.reader(open(K+m+'14.csv',newline=''));next(r)
    for x in r:
        mo,da,y=x[0].split()[0].split('/');d[(int(y),int(mo),int(da))]+=1
r=csv.reader(open(K+'janjune-15.csv',newline=''));next(r)
for x in r:d[tuple(map(int,x[1][:10].split('-')))]+=1
M=C.defaultdict(dict)
for k,n in d.items():M[k[:2]][k]=n
import calendar
L=[]
for k in sorted(M):
    v=M[k];t=sum(v.values());nd=calendar.monthrange(*k)[1]
    b=sorted(v.items(),key=lambda q:(-q[1],q[0]))
    we=[v.get((*k,i),0) for i in range(1,nd+1) if D.date(*k,i).weekday()>=5];wd=t-sum(we)
    if len(v)!=nd or b[0][1]==b[1][1]:print('!!',k,len(v),nd)
    L.append(f"{k[0]}-{k[1]:02},{t},{rnd(F(t,nd),1)},{b[0][0][0]}-{b[0][0][1]:02}-{b[0][0][2]:02},{b[0][1]},{rnd(F(F(sum(we),len(we)),F(wd,nd-len(we))),2)}")
save('K1',L)

import sys;sys.path.insert(0,'/tmp/questions/scripts')
import collections as C
from util import *
from lutil import *
A=C.Counter();B=C.Counter();P=C.defaultdict(C.Counter)
for h,a,d,m in commits():
    y=d[:4]
    if y<'2018':continue
    A[y]+=1
    if automated(a):B[y]+=1
    else:P[y][a]+=1
L=[]
for y in sorted(A):
    n=A[y]-B[y];t=sorted(P[y].values(),reverse=True);k=0;s=0
    while s*2<n:s+=t[k];k+=1
    L.append(f"{y},{A[y]},{rnd(F(B[y]*100,A[y]),1)},{n},{len(t)},{rnd(F(n,len(t)),1)},{k}")
save('L1',L)

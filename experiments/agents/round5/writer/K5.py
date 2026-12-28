import sys;sys.path.insert(0,'/tmp/questions/scripts')
import csv,collections as C
from decimal import Decimal as X
from util import *
K='/tmp/r5/K/uber-raw-data-';a=C.Counter();b=C.Counter();TA=C.Counter();TB=C.Counter()
B={'JFK':[X(s) for s in('40.62','40.665','-73.825','-73.745')],'LGA':[X(s) for s in('40.765','40.785','-73.89','-73.855')]}
for m in 'apr may jun'.split():
    r=csv.reader(open(K+m+'14.csv',newline=''));next(r)
    for t,la,lo,_ in r:
        h=int(t.split()[1].split(':')[0])//6;TA[h]+=1
        if la<'40.61' or la>'40.79':continue
        la=X(la);lo=X(lo)
        for k,(p,q,s,u) in B.items():
            if p<=la<=q and s<=lo<=u:a[k,h]+=1
r=csv.reader(open(K+'janjune-15.csv',newline=''));next(r)
Z={'132':'JFK','138':'LGA'}
for x in r:
    if x[1][5:7]>='04':
        h=int(x[1][11:13])//6;TB[h]+=1
        if x[3] in Z:b[Z[x[3]],h]+=1
save('K5',[f"{k},{n},{a[k,h]},{b[k,h]},{rnd(F(b[k,h],a[k,h]),2)},{rnd(F(a[k,h]*100,TA[h]),2)},{rnd(F(b[k,h]*100,TB[h]),2)}" for k in('JFK','LGA') for h,n in enumerate(('night','morning','afternoon','evening'))])

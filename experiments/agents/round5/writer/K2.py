import sys;sys.path.insert(0,'/tmp/questions/scripts')
import csv,collections as C
from util import *
K='/tmp/r5/K/uber-raw-data-';a=C.Counter();b=C.Counter()
for m in 'apr may jun'.split():
    r=csv.reader(open(K+m+'14.csv',newline=''));next(r)
    for x in r:a[int(x[0].split()[1].split(':')[0])]+=1
r=csv.reader(open(K+'janjune-15.csv',newline=''));next(r)
for x in r:
    if x[1][5:7] in('04','05','06'):b[int(x[1][11:13])]+=1
A=sum(a.values());B=sum(b.values());print(A,B)
save('K2',[f"{h},{a[h]},{b[h]},{rnd(F(a[h]*100,A),2)},{rnd(F(b[h]*100,B),2)},{rnd(F(b[h],a[h]),2)}" for h in range(24)])

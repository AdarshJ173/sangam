import sys;sys.path.insert(0,'/tmp/questions/scripts')
import csv,collections as C
from util import *
K='/tmp/r5/K/';c=C.Counter()
z={int(x[0]):x[1:] for x in csv.reader(open(K+'taxi-zone-lookup.csv',newline='')) if x[0]!='LocationID'}
r=csv.reader(open(K+'uber-raw-data-janjune-15.csv',newline=''));next(r)
for x in r:
    if x[1][:7] in('2015-01','2015-06'):c[(x[1][5:7],int(x[3]))]+=1
o=[(F(F(c['06',i],30),F(c['01',i],31)),i) for i in z if c['01',i]>=1000 and i not in(264,265)]
print(len(o))
o.sort(key=lambda t:(-t[0],t[1]))
save('K3',[f"{i}|{z[i][1]}|{z[i][0]}|{rnd(F(c['01',i],31),1)}|{rnd(F(c['06',i],30),1)}|{rnd(g,2)}" for g,i in o[:20]])

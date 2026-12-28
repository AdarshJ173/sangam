import sys;sys.path.insert(0,'/tmp/questions/scripts')
import csv,collections as C,datetime as D
from util import *
h=C.Counter()
r=csv.reader(open('/tmp/r5/K/uber-raw-data-janjune-15.csv',newline=''));next(r)
for x in r:h[x[1][:13]]+=1
days=[D.date(2015,1,1)+D.timedelta(i) for i in range(181)]
H={(d,i):h[f'{d} {i:02}'] for d in days for i in range(24)};T={d:sum(H[d,i] for i in range(24)) for d in days}
assert sum(T.values())==14270479
mt={w:med([T[d] for d in days if d.weekday()==w]) for w in range(7)}
mh={(w,i):med([H[d,i] for d in days if d.weekday()==w]) for w in range(7) for i in range(24)}
R=[(F(T[d]-mt[d.weekday()],1)/mt[d.weekday()],d) for d in days]
def line(p,d):
    w=d.weekday();q=sorted((-abs(H[d,i]-mh[w,i]),i) for i in range(24))
    if q[0][0]==q[1][0]:print('tie',d)
    i=q[0][1]
    return f"{d},{'Mon Tue Wed Thu Fri Sat Sun'.split()[w]},{T[d]},{rnd(p*100,1)},{i},{H[d,i]},{rnd(mh[w,i],1)}"
R.sort(key=lambda t:(t[0],t[1]));lo=R[:10];hi=sorted(R,key=lambda t:(-t[0],t[1]))[:10]
save('K4',[line(*x) for x in lo]+[line(*x) for x in hi])

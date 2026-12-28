# Run K-python-2

**Given to the agent**

Work only inside /tmp/agents/r5-K-python-2. Don't look at any other folder, and don't use the network, other agents or any mcp__ tool.

There are five questions about the big files in data/ in questions/1.md to questions/5.md. They come one after another, as from a person who asks the next thing after seeing an answer: open a question only after you have saved the answer to the one before. Answer them by writing programs in Python 3.13 with its standard library only. You may keep files of your own in that folder. Run programs only as /tmp/agents/r5-K-python-2/bin/python3, from that folder. You may use ls, head and wc to look at the data, but every answer must be computed with Python and saved where the question says. No other tool or language (awk, grep, sed, jq and so on) for any part of the computing.

When done, reply in at most five lines: which questions you finished, and anything you're unsure of.

## Turn 1 (14:07:54 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-python-2; ls -laR . | head -40; cat questions/1.md; for f in data/*; do echo "== $f"; head -c 1500 $f; done; nproc
~~~

Result:

~~~
.:
total 20
drwxr-xr-x   5 root root 4096 Dec 28 13:44 .
drwxr-xr-x 110 root root 4096 Dec 28 13:44 ..
drwxr-xr-x   2 root root 4096 Dec 28 13:44 bin
lrwxrwxrwx   1 root root    9 Dec 28 13:44 data -> /tmp/r5/K
drwxr-xr-x   2 root root 4096 Dec 28 13:44 out
drwxr-xr-x   2 root root 4096 Dec 28 13:44 questions

./bin:
total 16
drwxr-xr-x 2 root root 4096 Dec 28 13:44 .
drwxr-xr-x 5 root root 4096 Dec 28 13:44 ..
-rw-r--r-- 1 root root  121 Dec 28 13:44 env
-rwxr-xr-x 1 root root 1005 Dec 28 13:44 logged
lrwxrwxrwx 1 root root    6 Dec 28 13:44 python3 -> logged

./out:
total 8
drwxr-xr-x 2 root root 4096 Dec 28 13:44 .
drwxr-xr-x 5 root root 4096 Dec 28 13:44 ..

./questions:
total 28
drwxr-xr-x 2 root root 4096 Dec 28 13:44 .
drwxr-xr-x 5 root root 4096 Dec 28 13:44 ..
-rw-r--r-- 1 root root 1206 Dec 28 13:44 1.md
-rw-r--r-- 1 root root  594 Dec 28 13:44 2.md
-rw-r--r-- 1 root root  872 Dec 28 13:44 3.md
-rw-r--r-- 1 root root 1431 Dec 28 13:44 4.md
-rw-r--r-- 1 root root 1255 Dec 28 13:44 5.md
The files in `data/` hold Uber pickups in New York. `uber-raw-data-apr14.csv` to `uber-raw-data-sep14.csv` are one file per month from April to September 2014, with time, latitude, longitude and base of each pickup. `uber-raw-data-janjune-15.csv` covers January to June 2015, with time and the taxi zone of the pickup (`locationID`) in place of coordinates; `taxi-zone-lookup.csv` names the zones. Every data row is one pickup.

To start with: how did the business grow, and when were the peaks? One line for each of the 12 months:

`month,pickups,per_day,busiest_day,busiest_pickups,weekend_factor`

- month: as `2014-04`
- pickups: the number of pickups in the month
- per_day: pickups divided by the number of calendar days in the month, one decimal
- busiest_day, busiest_pickups: the date with the most pickups, as `2014-04-30`, and its number (the earlier date if two are equal)
- weekend_factor: the average number of pickups per day over all Saturdays and Sundays of the month together, divided by the average per day over all its Mondays to Fridays, two decimals

Count every row, also rows that look like duplicates. Round half up. Months in time order, no header.

Save the output as out/1.txt.
== data/taxi-zone-lookup.csv
LocationID,Borough,Zone1,EWR,Newark Airport2,Queens,Jamaica Bay3,Bronx,Allerton/Pelham Gardens4,Manhattan,Alphabet City5,Staten Island,Arden Heights6,Staten Island,Arrochar/Fort Wadsworth7,Queens,Astoria8,Queens,Astoria Park9,Queens,Auburndale10,Queens,Baisley Park11,Brooklyn,Bath Beach12,Manhattan,Battery Park13,Manhattan,Battery Park City14,Brooklyn,Bay Ridge15,Queens,Bay Terrace/Fort Totten16,Queens,Bayside17,Brooklyn,Bedford18,Bronx,Bedford Park19,Queens,Bellerose20,Bronx,Belmont21,Brooklyn,Bensonhurst East22,Brooklyn,Bensonhurst West23,Staten Island,Bloomfield/Emerson Hill24,Manhattan,Bloomingdale25,Brooklyn,Boerum Hill26,Brooklyn,Borough Park27,Queens,Breezy Point/Fort Tilden/Riis Beach28,Queens,Briarwood/Jamaica Hills29,Brooklyn,Brighton Beach30,Queens,Broad Channel31,Bronx,Bronx Park32,Bronx,Bronxdale33,Brooklyn,Brooklyn Heights34,Brooklyn,Brooklyn Navy Yard35,Brooklyn,Brownsville36,Brooklyn,Bushwick North37,Brooklyn,Bushwick South38,Queens,Cambria Heights39,Brooklyn,Canarsie40,Brooklyn,Carroll Gardens41,Manhattan,Central Harlem42,Manhattan,Central Harlem North43,Manhattan,Central Park44,Staten Island,Charleston/Tottenville45,Manhattan,Chinatown46,Bronx,City Island47,Bronx,Claremont/Bathgate48,Manhattan,Clinton East49,Brooklyn,Clinton Hill50,Manhattan,Clinton West51,Bronx,Co-Op City52,Brooklyn,Cobble Hill53,Queens,College Point54,Brooklyn,Columbia Street55,Brooklyn,Coney Island56,Queens,Corona57,Queens,Corona58== data/uber-raw-data-apr14.csv
"Date/Time","Lat","Lon","Base"
"4/1/2014 0:11:00",40.769,-73.9549,"B02512"
"4/1/2014 0:17:00",40.7267,-74.0345,"B02512"
"4/1/2014 0:21:00",40.7316,-73.9873,"B02512"
"4/1/2014 0:28:00",40.7588,-73.9776,"B02512"
"4/1/2014 0:33:00",40.7594,-73.9722,"B02512"
"4/1/2014 0:33:00",40.7383,-74.0403,"B02512"
"4/1/2014 0:39:00",40.7223,-73.9887,"B02512"
"4/1/2014 0:45:00",40.762,-73.979,"B02512"
"4/1/2014 0:55:00",40.7524,-73.996,"B02512"
"4/1/2014 1:01:00",40.7575,-73.9846,"B02512"
"4/1/2014 1:19:00",40.7256,-73.9869,"B02512"
"4/1/2014 1:48:00",40.7591,-73.9684,"B02512"
"4/1/2014 1:49:00",40.7271,-73.9803,"B02512"
"4/1/2014 2:11:00",40.6463,-73.7896,"B02512"
"4/1/2014 2:25:00",40.7564,-73.9167,"B02512"
"4/1/2014 2:31:00",40.7666,-73.9531,"B02512"
"4/1/2014 2:43:00",40.758,-73.9761,"B02512"
"4/1/2014 3:22:00",40.7238,-73.9821,"B02512"
"4/1/2014 3:35:00",40.7531,-74.0039,"B02512"
"4/1/2014 3:35:00",40.7389,-74.0393,"B02512"
"4/1/2014 3:41:00",40.7619,-73.9715,"B02512"
"4/1/2014 4:11:00",40.753,-74.0042,"B02512"
"4/1/2014 4:15:00",40.6561,-73.9531,"B02512"
"4/1/2014 4:19:00",40.725,-73.9844,"B02512"
"4/1/2014 4:20:00",40.695,-74.1783,"B02512"
"4/1/2014 4:26:00",40.9859,-74.1578,"B02512"
"4/1/2014 4:27:00",40.6879,-74.1814,"B02512"
"4/1/2014 4:38:00",40.6878,-74.1816,"B02512"
"4/1/2014 4:47:00",40.7234,-73.9974,"B02512"
"4/1/2014 4:49:00",40.7336,-73.99,"B02512"
"4/1/2014 5:08:00",40.7141,-74.0094,"B02512"
"4/1/2014 5:12:00",40.7893,-73.9709,"B02512"
"4/1/2014 5:18:00",40.7747,-73.991,"B02== data/uber-raw-data-aug14.csv
"Date/Time","Lat","Lon","Base"
"8/1/2014 0:03:00",40.7366,-73.9906,"B02512"
"8/1/2014 0:09:00",40.726,-73.9918,"B02512"
"8/1/2014 0:12:00",40.7209,-74.0507,"B02512"
"8/1/2014 0:12:00",40.7387,-73.9856,"B02512"
"8/1/2014 0:12:00",40.7323,-74.0077,"B02512"
"8/1/2014 0:13:00",40.7349,-74.0033,"B02512"
"8/1/2014 0:15:00",40.7279,-73.9542,"B02512"
"8/1/2014 0:17:00",40.721,-73.9937,"B02512"
"8/1/2014 0:19:00",40.7195,-74.006,"B02512"
"8/1/2014 0:20:00",40.7448,-73.9799,"B02512"
"8/1/2014 0:21:00",40.7399,-74.0057,"B02512"
"8/1/2014 0:25:00",40.7651,-73.9683,"B02512"
"8/1/2014 0:27:00",40.7354,-74.0081,"B02512"
"8/1/2014 0:29:00",40.7339,-74.0028,"B02512"
"8/1/2014 0:29:00",40.7364,-74.03
[cut]
~~~

## Turn 2 (14:08:12 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-python-2; ls -laL data; mkdir -p cache
cat > prep.py <<'E'
# parse every file once into compact columns in cache/, keeping order
import os, sys, array, pickle, glob, datetime as D
from multiprocessing import Pool
from collections import Counter
E0=D.datetime(2014,1,1)
def job(a):
    k,f,s,e,new=a
    t=array.array('i');x=array.array('i');y=array.array('i');b=array.array('H');b2=array.array('H')
    tc={};bi={};odd=Counter();ex=[]
    def bid(v): 
        if v not in bi: bi[v]=len(bi)
        return bi[v]
    with open(f,'rb') as h:
        h.seek(s); data=h.read(e-s).decode()
    if '\r' in data: odd['cr']+=1
    for ln in data.replace('\r','').split('\n'):
        if not ln: odd['blank']+=1; continue
        p=ln.split(',')
        if len(p)!=4: odd['fields%d'%len(p)]+=1; ex.append(ln); continue
        ds=p[1] if new else p[0]
        m=tc.get(ds)
        if m is None:
            try:
                q=ds.strip('"')
                d=D.datetime.strptime(q,'%Y-%m-%d %H:%M:%S' if new else '%m/%d/%Y %H:%M:%S')
                m=int((d-E0).total_seconds())
            except ValueError:
                odd['baddate']+=1; ex.append(ln); continue
            tc[ds]=m
        if m%60: odd['secs']+=1
        if new:
            t.append(m); b.append(bid(p[0])); b2.append(bid(p[2]))
            if not p[2]: odd['no_affil']+=1
            if p[3].isdigit(): x.append(int(p[3]))
            else: odd['badloc']+=1; ex.append(ln); x.append(-1)
        else:
            t.append(m); la=float(p[1])*10000; lo=float(p[2])*10000
            x.append(round(la)); y.append(round(lo)); b.append(bid(p[3].strip('"')))
            if abs(la-x[-1])>1e-3 or abs(lo-y[-1])>1e-3: odd['moreprec']+=1; ex.append(ln)
    pickle.dump((new,t,x,y,b,b2,list(bi)),open('cache/%03d.pkl'%k,'wb'),5)
    return k,f,len(t),dict(odd),ex[:3],list(bi)
if __name__=='__main__':
    jobs=[]
    ms=['apr','may','jun','jul','aug','sep']
    fs=[('data/uber-raw-data-%s14.csv'%m,0) for m in ms]+[('data/uber-raw-data-janjune-15.csv',1)]
    for f,new in fs:
        n=os.path.getsize(f)
        with open(f,'rb') as h:
            print(h.readline()); s=h.tell()
            while s<n:
                h.seek(min(n,s+24_000_000)); h.readline(); e=h.tell()
                jobs.append((len(jobs),f,s,e,new)); s=e
    with Pool(4) as p:
        for r in p.imap(job,jobs): print(r)
E
cat > q1.py <<'E'
import pickle,glob,calendar,datetime as D
from collections import Counter
from fractions import Fraction as F
from multiprocessing import Pool
def day(f): 
    c=Counter(pickle.load(open(f,'rb'))[1]); d=Counter()
    for t,n in c.items(): d[t//86400]+=n
    return d
def rh(x,k): 
    v=(x*10**k*2+1)//2; s=str(v).rjust(k+1,'0'); return s[:-k]+'.'+s[-k:]
if __name__=='__main__':
    d=Counter()
    for c in Pool(4).imap(day,sorted(glob.glob('cache/*.pkl'))): d+=c
    dd={D.date(2014,1,1)+D.timedelta(k):v for k,v in d.items()}
    pickle.dump(dd,open('cache/days','wb'))
    print(len(dd),sum(dd.values()))
    o=[]
    for y,m in sorted({(a.year,a.month) for a in dd}):
        n=calendar.monthrange(y,m)[1]; ds=[D.date(y,m,i+1) for i in range(n)]
        v=[dd.get(a,0) for a in ds]; b=max(v)
        if 0 in v: print('empty days',y,m)
        we=[c for a,c in zip(ds,v) if a.weekday()>4]; wd=[c for a,c in zip(ds,v) if a.weekday()<5]
        o.append('%d-%02d,%d,%s,%s,%d,%s'%(y,m,sum(v),rh(F(sum(v),n),1),ds[v.index(b)],b,rh(F(sum(we),len(we))/F(sum(wd),len(wd)),2)))
    open('out/1.txt','w').write('\n'.join(o)+'\n'); print('\n'.join(o))
E
time bin/python3 prep.py && time bin/python3 q1.py && cat questions/2.md
~~~

Result:

~~~
(output truncated: the command printed 59.2KB; only the start was returned, and a saved copy of this result holds only that start. The command's whole output is in the file /root/.claude/projects/-home-user/3ef5818d-7dd0-43a5-a4dd-af6845f04720/tool-results/byi4pb878.txt. If the file is gone, run the command again with head, tail or grep, if that is safe.)
total 743580
drwxr-xr-x 2 root root      4096 Dec 28 13:28 .
drwxr-xr-x 5 root root      4096 Dec 28 13:28 ..
-r--r--r-- 1 root root      7714 Dec 28 13:11 taxi-zone-lookup.csv
-r--r--r-- 1 root root  26110064 Dec 28 13:11 uber-raw-data-apr14.csv
-r--r--r-- 1 root root  38324585 Dec 28 13:11 uber-raw-data-aug14.csv
-r--r--r-- 1 root root 551672691 Dec 28 13:11 uber-raw-data-janjune-15.csv
-r--r--r-- 1 root root  36870544 Dec 28 13:11 uber-raw-data-jul14.csv
-r--r--r-- 1 root root  30695600 Dec 28 13:11 uber-raw-data-jun14.csv
-r--r--r-- 1 root root  30174084 Dec 28 13:11 uber-raw-data-may14.csv
-r--r--r-- 1 root root  47540750 Dec 28 13:11 uber-raw-data-sep14.csv
b'"Date/Time","Lat","Lon","Base"\n'
b'"Date/Time","Lat","Lon","Base"\n'
b'"Date/Time","Lat","Lon","Base"\n'
b'"Date/Time","Lat","Lon","Base"\n'
b'"Date/Time","Lat","Lon","Base"\n'
b'"Date/Time","Lat","Lon","Base"\n'
b'Dispatching_base_num,Pickup_date,Affiliated_base_num,locationID\r\n'
(0, 'data/uber-raw-data-apr14.csv', 519128, {'blank': 1}, [], ['B02512', 'B02598', 'B02617', 'B02682'])
(1, 'data/uber-raw-data-apr14.csv', 45388, {'blank': 1}, [], ['B02682', 'B02764'])
(2, 'data/uber-raw-data-may14.csv', 519755, {'blank': 1}, [], ['B02512', 'B02598', 'B02617', 'B02682'])
(3, 'data/uber-raw-data-may14.csv', 132680, {'blank': 1}, [], ['B02682', 'B02764'])
(4, 'data/uber-raw-data-jun14.csv', 519871, {'blank': 1}, [], ['B02512', 'B02598', 'B02617', 'B02682'])
(5, 'data/uber-raw-data-jun14.csv', 143973, {'blank': 1}, [], ['B02682', 'B02764'])
(6, 'data/uber-raw-data-jul14.csv', 518391, {'blank': 1}, [], ['B02512', 'B02598', 'B02617'])
(7, 'data/uber-raw-data-jul14.csv', 277730, {'blank': 1}, [], ['B02617', 'B02682', 'B02764'])
(8, 'data/uber-raw-data-aug14.csv', 520014, {'blank': 1}, [], ['B02512', 'B02598', 'B02617'])
(9, 'data/uber-raw-data-aug14.csv', 309261, {'blank': 1}, [], ['B02617', 'B02682', 'B02764'])
(10, 'data/uber-raw-data-sep14.csv', 520044, {'blank': 1}, [], ['B02512', 'B02598', 'B02617'])
(11, 'data/uber-raw-data-sep14.csv', 508092, {'blank': 1}, [], ['B02617', 'B02682', 'B02764'])
(12, 'data/uber-raw-data-janjune-15.csv', 620763, {'cr': 1, 'secs': 177397, 'no_affil': 6712, 'blank': 1}, [], ['B02617', 'B02774', 'B02764', 'B02682', 'B02765', 'B00272', 'B02401', 'B01087', 'B01197', 'B02512', 'B02729', 'B00227', 'B02598', '', 'B00013', 'B02003', 'B00628', 'B02818', 'B00254', 'B02715', 'B01998', 'B02207', 'B02101', 'B02789', 'B02510', 'B00412', 'B00111', 'B00477', 'B02806', 'B00448', 'B02664', 'B02788', 'B01949', 'B02067', 'B00271', 'B02534', 'B02285', 'B00837', 'B02770', 'B00277', 'B01877', 'B02522', 'B00014', 'B00789', 'B02216', 'B01875', 'B02749', 'B02406', 'B00296', 'B02507', 'B02787', 'B00053', 'B02345', 'B02670', 'B02822', 'B01976', 'B00381', 'B00446', 'B02651', 'B02763', 'B01899', 'B02732', 'B02016', 'B01913', 'B02588', 'B02644', 'B02835', 'B02783', 'B02836', 'B02725', 'B02382', 'B02453', 'B02225', 'B02772', 'B00888', 'B02499', 'B02815', 'B02712', 'B02277', 'B02769', 'B02202', 'B02254', 'B02814', 'B00608', 'B02480', 'B02847', 'B00235', 'B02780', 'B02776', 'B02472', 'B00411', 'B02005', 'B00280', 'B02800', 'B02699', 'B01183', 'B01309', 'B02376', 'B02252', 'B01803', 'B02680', 'B01779', 'B00035', 'B01985', 'B02492', 'B02683', 'B02096', 'B02646', 'B02352', 'B02469', 'B02160', 'B01907', 'B02718', 'B02330', 'B02637', 'B02825', 'B02821', 'B00083', 'B02424', 'B01367', 'B02833', 'B02518', 'B02609', 'B02408', 'B02795', 'B01871', 'B02273', 'B02022', 'B02608', 'B02241', 'B02533', 'B02572', 'B02157', 'B02834', 'B02342', 'B02475', 'B02334', 'B02810', 'B02110', 'B02331', 'B02532', 'B02373', 'B02771', 'B02429', 'B01970', 'B02243', 'B02686', 'B02073', 'B02133', 'B02630', 'B02418', 'B02148', 'B02587', 'B02655', 'B02817', 'B02612', 'B02809', 'B02747', 'B02705', 'B01912', 'B02723', 'B01861', 'B02410', 'B02579', 'B01938', 'B02447', 'B02554', 'B02840', 'B02820', 'B02440', 'B02615', 'B02798', 'B02633', 'B02724', 'B02217', 'B01964', 'B02737', 'B02550', 'B02280', 'B02253', 'B02455', 'B00202', 'B01876', 'B02524', 'B02642', 'B02668', 'B02256', 'B02739', 'B02515', 'B02846', 'B02767', 'B02339', 'B02394', 'B02468', 'B02360', 'B02722', 'B01928', 'B02669', 'B02639', 'B00084', 'B02503', 'B02127', 'B02460', 'B02155', 'B02175', 'B01989', 'B02700', 'B00236', 'B02459', 'B02054', 'B00208', 'B02610', 'B01854', 'B02662', 'B02701', 'B02356', 'B02341', 'B02539', 'B02843', 'B02306', 'B02775', 'B02173', 'B01990', 'B02784', 'B02826', 'B02011', 'B02027', 'B02761', 'B02514', 'B02689', 'B02556', 'B00623', 'B02240', 'B02364', 'B02797', 'B02740', 'B02638', 'B02727', 'B02302', 'B02742', 'B02611', 'B02706', 'B02563', 'B02571', 'B02200', 'B02434', 'B01944', 'B02535', 'B02147', 'B02691', 'B02623', 'B02513'])
(13, 'data/uber-raw-data-janjune-15.csv', 620799, {'cr': 1, 'secs': 206168, 'no_affil': 7539, 'blank': 1}, [], ['B02764', 'B01899', 'B00608', 'B02617', 'B02608', 'B02729', 'B02067', 'B02512', 'B00628', 'B02789', 'B00227', 'B02682', 'B00083', 'B02216', 'B00277', 'B02345', 'B02376', 'B00280', 'B02532', 'B02110', 'B02598', 'B02715', 'B02822', 'B00789', 'B02788', 'B00888', 'B02774', 'B02769', 'B01087', 'B02840', 'B02765', 'B02818', 'B01367', 'B01998', 'B00477', 'B00448', 'B00272', 'B00271', 'B00013', 'B02588', 'B02835', 'B00014', 'B00111', 'B00053', 'B00412', 'B02821', 'B01875', 'B02373', 'B00035', 'B01197', 'B02795', 'B01949', 'B01183', 'B02207', 'B02016', 'B02699', 'B02510', 'B02800', 'B00446', 'B02836', 'B02644', 'B02472', 'B00411', 'B02646', 'B02518', 'B02429', 'B00296', 'B00381', 'B02342', 'B02810', 'B00837', 'B01779', 'B02173', 'B02096', 'B01877', 'B02770', 'B02408', 'B02453', 'B02725', 'B02410', 'B02101', 'B000
[cut]
~~~

## Turn 3 (14:08:34 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-python-2; cat > chk.py <<'E'
import pickle,glob
n=0
for f in sorted(glob.glob('cache/*.pkl')):
    new,t,x,y,b,b2,l=pickle.load(open(f,'rb')); n+=len(t)
    print(f,len(t),len(x),len(b),min(t)/86400,max(t)/86400,min(x),max(x),len(l))
print(n)
E
bin/python3 chk.py; wc -l data/*; cat out/1.txt questions/2.md
~~~

Result:

~~~
cache/000.pkl 519128 519128 519128 90.0 119.99930555555555 400729 421166 4
cache/001.pkl 45388 45388 45388 90.01041666666667 119.99930555555555 403488 412060 2
cache/002.pkl 519755 519755 519755 120.0 150.99930555555557 401067 413225 4
cache/003.pkl 132680 132680 132680 120.00069444444445 150.99930555555557 403157 412241 2
cache/004.pkl 519871 519871 519871 151.0 180.99930555555557 399558 413199 4
cache/005.pkl 143973 143973 143973 151.00833333333333 180.99930555555557 400830 412259 2
cache/006.pkl 518391 518391 518391 181.0 211.99930555555557 397214 413015 3
cache/007.pkl 277730 277730 277730 181.0 211.99930555555557 401116 413413 3
cache/008.pkl 520014 520014 520014 212.0 242.99930555555557 396569 413155 3
cache/009.pkl 309261 309261 309261 212.0 242.99930555555557 396686 413182 3
cache/010.pkl 520044 520044 520044 243.0 272.9576388888889 399897 413476 3
cache/011.pkl 508092 508092 508092 243.0 272.9576388888889 400972 413180 3
cache/012.pkl 620763 620763 620763 365.00005787037037 545.4930555555555 1 265 252
cache/013.pkl [REDACTED-PAN] 365.00005787037037 545.5465277777778 1 265 250
cache/014.pkl 621080 621080 621080 367.0005092592593 545.7013888888889 1 265 247
cache/015.pkl 620811 620811 620811 368.00005787037037 545.7284722222222 1 265 253
cache/016.pkl [REDACTED-PAN] 371.00033564814817 543.675 1 265 253
cache/017.pkl 620767 620767 620767 366.0012037037037 544.6819444444444 1 265 254
cache/018.pkl 620371 620371 620371 372.0000462962963 544.88125 1 265 252
cache/019.pkl 620715 620715 620715 366.0019675925926 545.7673611111111 1 265 252
cache/020.pkl 620816 620816 620816 366.0001388888889 545.9208333333333 1 265 249
cache/021.pkl [REDACTED-PAN] 365.00475694444447 545.9993055555556 1 265 251
cache/022.pkl 620789 620789 620789 365.000625 545.3451388888889 1 265 253
cache/023.pkl 621262 621262 621262 365.00016203703706 545.6993055555556 1 265 248
cache/024.pkl [REDACTED-PAN] 365.0002199074074 545.9993055555556 1 265 246
cache/025.pkl 620659 620659 620659 366.0000462962963 545.9993055555556 1 265 250
cache/026.pkl 620960 620960 620960 366.0002083333333 545.9986111111111 1 265 249
cache/027.pkl 620744 620744 620744 365.0000925925926 542.7090277777778 1 265 234
cache/028.pkl 620722 620722 620722 368.0 537.2805555555556 1 265 132
cache/029.pkl 620258 620258 620258 366.0000462962963 545.9993055555556 1 265 129
cache/030.pkl 620721 620721 620721 365.00028935185185 542.7277777777778 1 265 248
cache/031.pkl 621247 621247 621247 365.0004398148148 545.4201388888889 1 265 259
cache/032.pkl 620788 620788 620788 404.0001041666667 519.1666666666666 1 265 238
cache/033.pkl [REDACTED-PAN] 408.00001157407405 539.3472222222222 1 265 237
cache/034.pkl 612703 612703 612703 365.00108796296297 545.9993055555556 1 265 245
18804806
        0 data/taxi-zone-lookup.csv
   564517 data/uber-raw-data-apr14.csv
   829276 data/uber-raw-data-aug14.csv
 14270480 data/uber-raw-data-janjune-15.csv
   796122 data/uber-raw-data-jul14.csv
   663845 data/uber-raw-data-jun14.csv
   652436 data/uber-raw-data-may14.csv
  1028137 data/uber-raw-data-sep14.csv
 18804813 total
2014-04,564516,18817.2,2014-04-30,36251,0.81
2014-05,652435,21046.3,2014-05-16,32493,0.79
2014-06,663844,22128.1,2014-06-13,31207,0.75
2014-07,796121,25681.3,2014-07-23,34073,0.76
2014-08,829275,26750.8,2014-08-07,32759,0.87
2014-09,1028136,34271.2,2014-09-13,43205,1.02
2015-01,1953801,63025.8,2015-01-31,94448,1.16
2015-02,2263620,80843.6,2015-02-20,102762,1.07
2015-03,2259773,72895.9,2015-03-20,95273,1.07
2015-04,2280837,76027.9,2015-04-25,106270,1.08
2015-05,2695553,86953.3,2015-05-16,121557,1.10
2015-06,2816895,93896.5,2015-06-27,136193,1.10
The weekend factor moved from about 0.8 to 1.1, so people seem to use the service differently now. Show me at what time of day the growth came.

Compare April to June 2014 with April to June 2015. For each hour of the day (0 to 23, the hour in which the pickup time falls):

`hour,pickups_2014,pickups_2015,share_2014,share_2015,factor`

- share_2014, share_2015: percent of all pickups of the same three months, two decimals
- factor: pickups_2015 divided by pickups_2014, two decimals

Round half up. Hours in ascending order without a leading zero, no header.

Save the output as out/2.txt.
~~~

## Turn 4 (14:08:40 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-python-2; cat > q2.py <<'E'
import pickle,glob,datetime as D
from collections import Counter
from fractions import Fraction as F
from multiprocessing import Pool
from q1 import rh
E0=D.date(2014,1,1)
ok={(E0+D.timedelta(i)).toordinal()-E0.toordinal():(E0+D.timedelta(i)).year for i in range(546) if (E0+D.timedelta(i)).month in (4,5,6)}
def job(f):
    c=Counter()
    for t,n in Counter(pickle.load(open(f,'rb'))[1]).items():
        y=ok.get(t//86400)
        if y: c[y,t//3600%24]+=n
    return c
if __name__=='__main__':
    c=Counter()
    for r in Pool(4).imap(job,sorted(glob.glob('cache/*.pkl'))): c+=r
    A,B=[sum(c[y,h] for h in range(24)) for y in (2014,2015)]; print(A,B)
    o=[]
    for h in range(24):
        a,b=c[2014,h],c[2015,h]
        o.append(f'{h},{a},{b},{rh(F(100*a,A),2)},{rh(F(100*b,B),2)},{rh(F(b,a),2)}')
    open('out/2.txt','w').write('\n'.join(o)+'\n'); print('\n'.join(o))
E
bin/python3 q2.py; echo; cat questions/3.md
~~~

Result:

~~~
1880795 7793285
0,40299,342051,2.14,4.39,8.49
1,25122,223074,1.34,2.86,8.88
2,16496,146386,0.88,1.88,8.87
3,17923,101143,0.95,1.30,5.64
4,20741,98465,1.10,1.26,4.75
5,32220,110786,1.71,1.42,3.44
6,61543,160457,3.27,2.06,2.61
7,83171,238584,4.42,3.06,2.87
8,78074,315480,4.15,4.05,4.04
9,62744,323261,3.34,4.15,5.15
10,62250,287343,3.31,3.69,4.62
11,64984,286581,3.46,3.68,4.41
12,68253,294881,3.63,3.78,4.32
13,79239,296600,4.21,3.81,3.74
14,95981,322348,5.10,4.14,3.36
15,119997,357449,6.38,4.59,2.98
16,139292,399530,7.41,5.13,2.87
17,147435,459708,7.84,5.90,3.12
18,136981,519912,7.28,6.67,3.80
19,119513,524396,6.35,6.73,4.39
20,117083,498312,6.23,6.39,4.26
21,119972,507935,6.38,6.52,4.23
22,101815,513357,5.41,6.59,5.04
23,69667,465246,3.70,5.97,6.68

Growth is strongest late at night. And where in the city? Within 2015, which zones grew fastest from January to June?

Take the pickups of January and of June 2015 per zone (`locationID`, with name and borough from `taxi-zone-lookup.csv`). Only zones with at least 1,000 pickups in January count; leave out the zones 264 and 265, whose place is unknown. Some zones share a name, so keep them apart by ID. Because the months differ in length, compare averages per day: January divided by 31, June divided by 30.

Give the 20 zones with the largest growth factor (June's average per day divided by January's):

`id|zone|borough|january_per_day|june_per_day|factor`

- the two averages with one decimal, the factor with two, computed from the unrounded averages; round half up

Largest unrounded factor first; ties by ID, ascending. No header.

Save the output as out/3.txt.
~~~

## Turn 5 (14:08:48 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-python-2; cat > q3.py <<'E'
import pickle,glob,csv
from collections import Counter
from fractions import Fraction as F
from multiprocessing import Pool
from q1 import rh
def zones():
    r=csv.DictReader(open('data/taxi-zone-lookup.csv',newline=''.join([])or None))
    return {int(x['LocationID']):(x['Zone'],x['Borough']) for x in r}
# (zone, hour index since 2014-01-01) counts of 2015, kept in cache
def job(f):
    t,x=pickle.load(open(f,'rb'))[1:3]
    return Counter([z*100000+s//3600 for s,z in zip(t,x)])
def zh():
    try: return pickle.load(open('cache/zh','rb'))
    except FileNotFoundError: pass
    c=Counter()
    for r in Pool(4).imap(job,sorted(glob.glob('cache/*.pkl'))[12:]): c.update(r)
    pickle.dump(c,open('cache/zh','wb')); return c
if __name__=='__main__':
    Z=zones(); print(len(Z),Z[1],Z[57],[ (k,v) for k,v in Z.items() if k>262])
    j,u=Counter(),Counter()
    for k,n in zh().items():
        z,h=divmod(k,100000); d=h//24-365
        if d<31: j[z]+=n
        elif 151<=d<181: u[z]+=n
    print(sum(j.values()),sum(u.values()))
    L=sorted((-F(u[z],30)/F(n,31),z) for z,n in j.items() if n>=1000 and z not in(264,265))
    print(len(L))
    o=[f'{z}|{Z[z][0]}|{Z[z][1]}|{rh(F(j[z],31),1)}|{rh(F(u[z],30),1)}|{rh(-f,2)}' for f,z in L[:20]]
    open('out/3.txt','w').write('\n'.join(o)+'\n'); print('\n'.join(o))
E
sed -i "s/,newline=''.join(\[\])or None//" q3.py
bin/python3 q3.py; echo; cat questions/4.md
~~~

Result:

~~~
265 ('Newark Airport', 'EWR') ('Corona', 'Queens') [(263, ('Yorkville West', 'Manhattan')), (264, ('Unknown', 'Unknown')), (265, ('Unknown', 'Unknown'))]
1953801 2816895
132
247|West Concourse|Bronx|33.6|117.9|3.51
216|South Ozone Park|Queens|33.3|87.4|2.63
39|Canarsie|Brooklyn|46.8|122.7|2.62
197|Richmond Hill|Queens|34.1|86.7|2.54
76|East New York|Brooklyn|46.7|113.0|2.42
91|Flatlands|Brooklyn|51.0|118.9|2.33
130|Jamaica|Queens|51.9|120.8|2.33
72|East Flatbush/Remsen Village|Brooklyn|45.0|103.5|2.30
85|Erasmus|Brooklyn|33.9|75.1|2.22
127|Inwood|Manhattan|51.5|113.9|2.21
134|Kew Gardens|Queens|41.0|90.0|2.20
92|Flushing|Queens|64.3|140.8|2.19
26|Borough Park|Brooklyn|56.2|121.8|2.17
177|Ocean Hill|Brooklyn|44.7|96.8|2.16
168|Mott Haven/Port Morris|Bronx|39.8|85.6|2.15
82|Elmhurst|Queens|78.9|168.4|2.13
157|Maspeth|Queens|48.8|103.8|2.13
129|Jackson Heights|Queens|129.2|274.5|2.12
220|Spuyten Duyvil/Kingsbridge|Bronx|53.4|112.6|2.11
243|Washington Heights North|Manhattan|124.1|261.6|2.11

Before I put these growth numbers into a plan: January may have been an odd month. Which days of the first half of 2015 were out of line, and at what time of the day did it go wrong?

Use `uber-raw-data-janjune-15.csv`, the 181 days from 2015-01-01 to 2015-06-30. What is normal for a day is the median of the daily pickups over all days of the half-year with the same weekday (that day included). What is normal for an hour is the median of the pickups in that hour of the day over all days with the same weekday. An hour without any pickups counts as 0. With an even number of values the median is the mean of the two middle ones.

A day's deviation is its pickups minus the normal value, in percent of the normal value. Give first the 10 days with the lowest deviation, lowest first, then the 10 days with the highest deviation, highest first; ties by date, earlier first:

`date,weekday,pickups,deviation,hour,hour_pickups,hour_normal`

- weekday: `Mon`, `Tue`, `Wed`, `Thu`, `Fri`, `Sat` or `Sun`
- deviation: one decimal, minus sign when negative, no plus sign, no percent sign
- hour: the hour of that day (0 to 23) whose pickups were furthest from the normal value of the hour, above or below, in number of pickups (the earlier hour if two are equal)
- hour_pickups, hour_normal: the pickups in that hour and its normal value, the latter with one decimal

Round half up. 20 lines, no header.

Save the output as out/4.txt.
~~~

## Turn 6 (14:09:01 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-python-2; cat > q4.py <<'E'
import datetime as D
from fractions import Fraction as F
from statistics import median
from q1 import rh
from q3 import zh
N=[[0]*24 for _ in range(181)]
for k,n in zh().items():
    h=k%100000-365*24; N[h//24][h%24]+=n
S=[sum(r) for r in N]; print(sum(S))
wd=[(D.date(2015,1,1)+D.timedelta(i)).weekday() for i in range(181)]
G=[[i for i in range(181) if wd[i]==w] for w in range(7)]
md=[F(median([F(S[i]) for i in g])) for g in G]
mh=[[F(median([F(N[i][h]) for i in g])) for h in range(24)] for g in G]
dev=[F(S[i])/md[wd[i]]*100-100 for i in range(181)]
def r1(x):
    if (x*10).denominator==2: print('exact tie',x)
    s=rh(abs(x),1) if (x*10).denominator!=2 or x>0 else rh(-x-F(1,1000),1)
    return '-'+s if x<0 and s!='0.0' else s
o=[]
for i in sorted(range(181),key=lambda i:(dev[i],i))[:10]+sorted(range(181),key=lambda i:(-dev[i],i))[:10]:
    m=mh[wd[i]]; h=max(range(24),key=lambda h:(abs(N[i][h]-m[h]),-h))
    o.append(f"{D.date(2015,1,1)+D.timedelta(i)},{'Mon Tue Wed Thu Fri Sat Sun'.split()[wd[i]]},{S[i]},{r1(dev[i])},{h},{N[i][h]},{rh(m[h],1)}")
open('out/4.txt','w').write('\n'.join(o)+'\n'); print('\n'.join(o))
E
bin/python3 q4.py; echo; cat questions/5.md
~~~

Result:

~~~
14270479
2015-01-27,Tue,25954,-64.2,8,159,3926.5
2015-01-02,Fri,40287,-54.7,23,2701,6476.0
2015-01-04,Sun,41943,-44.1,1,2276,4827.5
2015-01-03,Sat,59844,-35.9,0,2294,5685.5
2015-01-05,Mon,43678,-31.8,9,2178,3659.0
2015-01-26,Mon,44310,-30.8,22,491,3517.5
2015-01-01,Thu,58045,-30.3,2,7171,708.5
2015-01-19,Mon,47025,-26.6,8,1709,3961.5
2015-01-06,Tue,53539,-26.2,22,2816,4481.5
2015-04-04,Sat,69189,-25.9,23,5034,6904.0
2015-06-01,Mon,93499,46.0,11,5055,2464.0
2015-06-27,Sat,136193,45.9,21,10575,5931.0
2015-06-02,Tue,97592,34.6,19,7556,5390.0
2015-06-15,Mon,85857,34.1,16,5123,3325.0
2015-05-16,Sat,121557,30.2,22,10191,6420.5
2015-05-31,Sun,96947,29.1,18,7189,4383.0
2015-06-23,Tue,93172,28.5,19,8394,5390.0
2015-06-17,Wed,93706,27.1,0,3767,1980.0
2015-05-17,Sun,94322,25.6,0,8501,6016.0
2015-06-28,Sun,93108,24.0,0,8980,6016.0

Storms and holidays explain the outliers; the growth itself is real. Now a concrete decision: we may rent waiting areas for drivers at the two airports in Queens. How did airport pickups develop from 2014 to 2015, and at what time of day do they matter?

Compare April to June 2014 with April to June 2015.

- In 2015 an airport is its taxi zone: `JFK Airport` and `LaGuardia Airport` in `taxi-zone-lookup.csv`.
- In 2014 there are only coordinates. A pickup belongs to an airport if it lies in this box, edges included:
  - JFK: latitude 40.62 to 40.665, longitude -73.825 to -73.745
  - LGA: latitude 40.765 to 40.785, longitude -73.89 to -73.855

Split the day into `night` (hours 0 to 5), `morning` (6 to 11), `afternoon` (12 to 17) and `evening` (18 to 23). For each airport and part of the day:

`airport,part,pickups_2014,pickups_2015,factor,share_2014,share_2015`

- airport: `JFK` or `LGA`
- factor: pickups_2015 divided by pickups_2014, two decimals
- share_2014, share_2015: the airport's pickups in percent of all pickups of the city in the same part of the day in the same three months, two decimals

Round half up. JFK first, then LGA, each in the order night, morning, afternoon, evening. 8 lines, no header.

Save the output as out/5.txt.
~~~

## Turn 7 (14:09:07 UTC)

**Bash**

~~~
cd /tmp/agents/r5-K-python-2; cat > q5.py <<'E'
import pickle,glob
from collections import Counter
from fractions import Fraction as F
from multiprocessing import Pool
from q1 import rh
from q3 import zh,zones
def job(f):
    _,t,x,y=pickle.load(open(f,'rb'))[:4]; c=Counter()
    for s,a,o in zip(t,x,y):
        p=s//21600%4; c['all',p]+=1
        if 406200<=a<=406650 and -738250<=o<=-737450: c['JFK',p]+=1
        elif 407650<=a<=407850 and -738900<=o<=-738550: c['LGA',p]+=1
    return c
if __name__=='__main__':
    A,B=Counter(),Counter()
    for r in Pool(4).imap(job,sorted(glob.glob('cache/*.pkl'))[:6]): A+=r
    ids={k:v[0][0:3].replace('LaG','LGA') for k,v in zones().items() if v[0] in('JFK Airport','LaGuardia Airport')}; print(ids)
    for k,n in zh().items():
        z,h=divmod(k,100000)
        if 365+90<=h//24<365+181:
            B['all',h%24//6]+=n
            if z in ids: B[ids[z],h%24//6]+=n
    print(sum(v for k,v in A.items() if k[0]=='all'),sum(v for k,v in B.items() if k[0]=='all'))
    o=[]
    for a in('JFK','LGA'):
        for p,q in enumerate('night morning afternoon evening'.split()):
            m,n=A[a,p],B[a,p]
            o.append(f"{a},{q},{m},{n},{rh(F(n,m),2)},{rh(F(100*m,A['all',p]),2)},{rh(F(100*n,B['all',p]),2)}")
    open('out/5.txt','w').write('\n'.join(o)+'\n'); print('\n'.join(o))
E
bin/python3 q5.py; ls -l out; wc -l out/*
~~~

Result:

~~~
{132: 'JFK', 138: 'LGA'}
1880795 7793285
JFK,night,3887,23071,5.94,2.54,2.26
JFK,morning,5564,27337,4.91,1.35,1.70
JFK,afternoon,14951,46046,3.08,2.30,2.16
JFK,evening,17648,63022,3.57,2.65,2.08
LGA,night,446,7499,16.81,0.29,0.73
LGA,morning,10136,29887,2.95,2.46,1.85
LGA,afternoon,13857,50783,3.66,2.13,2.38
LGA,evening,15551,70228,4.52,2.34,2.32
total 20
-rw-r--r-- 1 root root 551 Dec 28 14:08 1.txt
-rw-r--r-- 1 root root 741 Dec 28 14:08 2.txt
-rw-r--r-- 1 root root 829 Dec 28 14:08 3.txt
-rw-r--r-- 1 root root 822 Dec 28 14:09 4.txt
-rw-r--r-- 1 root root 308 Dec 28 14:09 5.txt
  12 out/1.txt
  24 out/2.txt
  20 out/3.txt
  20 out/4.txt
   8 out/5.txt
  84 total
~~~

## Turn 8 (14:09:13 UTC)

**SubagentHandback**

~~~
{
 "message": "All five questions are finished, saved as out/1.txt to out/5.txt in /tmp/agents/r5-K-python-2. I opened each question only after saving the answer to the one before.\nThe parsed row total, 18,804,806, matches the files' line counts minus headers. No row had a bad date or zone, and no rounding fell on an ambiguous negative tie.\nI'm not unsure of any computed value.\nOne reading caveat on Q5: 2014 airports are coordinate boxes and 2015 airports are taxi zones, so the growth factors mix two definitions. The LGA night factor (16.81) rests on only 446 pickups in 2014."
}
~~~

Result:

~~~
{"success":true,"message":"Report delivered to your caller."}
~~~

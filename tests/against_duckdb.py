"""Asks random questions about two real files, of Sangam and of DuckDB, and compares every row of every answer.

    python3 tests/against_duckdb.py SEED COUNT

Needs `pip install duckdb`, bench/data/real/{covid.csv,crates.jsonl} (see bench/) and a quick build. The questions group by
one or two keys, filter, and take sums, averages, medians, distinct counts and so on, with `flow` or `for`. Later ones are
partly answered from the fields that earlier ones left on disk. Averages may differ in the 7th digit.
"""
import random,subprocess,sys,duckdb,os,time,tempfile
seed=int(sys.argv[1]); N=int(sys.argv[2]); random.seed(seed)
R=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))+"/"
S=R+"target/quick/sangam"; D=R+"bench/data/real/"
env=dict(os.environ,SANGAM_CACHE=tempfile.mkdtemp(),SANGAM_SHARE_ALL="1")
cov=("covid",D+"covid.csv","csv",["continent","location","iso_code","date"],["new_cases","new_deaths","total_cases","population","stringency_index","median_age","new_tests","reproduction_rate"])
cr=("crates",D+"crates.jsonl","json",["name","vers","rust_version"],["v"])
c=duckdb.connect(); c.execute("set threads=2")
c.execute(f"create table covid as from read_csv('{cov[1]}', all_varchar=true)")
c.execute(f"create table crates as select name, vers, yanked, rust_version, coalesce(v,1) as v, links, len(deps) as nd, deps from read_json('{cr[1]}', format='newline_delimited', maximum_object_size=50000000)")
def q(s): return "'"+s.replace("'","''")+"'"
def one():
    if random.random()<.6:
        ks=random.sample(["continent","location","iso_code","month"],random.choice([1,1,2])); 
        nums=random.sample(cov[4],random.choice([1,2,3])); t="covid"
        flds=set(k if k!="month" else "date" for k in ks)|set(); 
        opt=[f"{n}: float = -1.0" for n in nums]
        key={"month":"r.date[:7]"}; sk={"month":"substr(date,1,7)"}
        cond=[];sc=[]
        x=random.random()
        if x<.3: n=nums[0]; k=random.choice([0,1,50,1000]); cond.append(f"r.{n} > {k}"); sc.append(f"try_cast({n} as double) > {k}")
        elif x<.5: flds.add("continent"); cond.append('r.continent != ""'); sc.append("continent is not null and continent != ''")
        elif x<.65: flds.add("location"); cond.append('r.location.starts_with("S")'); sc.append("location like 'S%'")
        elif x<.8: flds.add("date"); cond.append('r.date >= "2021-06" and r.date < "2022-02"'); sc.append("date>='2021-06' and date<'2022-02'")
        elif x<.9: flds.add("location"); cond.append('r.location.matches(r"^[A-M].*land$")'); sc.append("regexp_matches(location,'^[A-M].*land$')")
        aggs=[];sa=[]
        if random.random()<.5:
            x=random.choice(["location","iso_code","date"]); flds.add(x); lo=random.random()<.5
            aggs.append((f"K.text {'min=' if lo else 'max='} r.{x}","v.text")); sa.append(f"{'min' if lo else 'max'}({x})")
        for n in nums:
            a=random.choice(["sum","max","min","n","avg","distinct","median"]); f=f"{n}_{a}"; ok=f"r.{n} >= 0"
            d=f"try_cast({n} as double)"
            if a=="sum": aggs.append((f"if {ok} {{ K.{f} += r.{n} }}",f"round(v.{f}, 4)")); sa.append(f"round(coalesce(sum({d}) filter ({d}>=0),0),4)")
            if a=="max": aggs.append((f"K.{f} max= r.{n}",f"v.{f}")); sa.append(f"coalesce(max({d}),-1)")
            if a=="min": aggs.append((f"if {ok} {{ K.{f}.push(r.{n}) }}",f"(v.{f}.min() if v.{f} else -5.0)")); sa.append(f"coalesce(min({d}) filter ({d}>=0),-5)")
            if a=="n": aggs.append((f"if {ok} {{ K.{f} += 1 }}",f"v.{f}")); sa.append(f"count(*) filter ({d}>=0)")
            if a=="avg": aggs.append((f"if {ok} {{ K.{f} += r.{n}\nK.{f}c += 1 }}",f"(round(v.{f} / v.{f}c, 6) if v.{f}c > 0 else -5.0)")); sa.append(f"coalesce(round(avg({d}) filter ({d}>=0),6),-5)")
            if a=="distinct": aggs.append((f"K.{f}.add(r.{n})",f"len(v.{f})")); sa.append(f"count(distinct coalesce({d},-1))")
            if a=="median": aggs.append((f"K.{f}.push(r.{n})",f"v.{f}.sorted()[v.{f}.len() // 2]")); sa.append(f"list_sort(list(coalesce({d},-1)))[1+len(list(1))//2]")
        src=f'csv("{cov[1]}", {{{", ".join(sorted(flds)+opt)}}})'
    else:
        ks=random.sample(["name0","rust_version","vers0","yanked","nd","v"],random.choice([1,1,2])); t="crates"
        key={"name0":"r.name[:2].lower()","vers0":'r.vers.split(".")[0]',"nd":"len(r.deps)","yanked":"r.yanked"}; sk={"name0":"lower(substr(name,1,2))","vers0":"split_part(vers,'.',1)","rust_version":"coalesce(rust_version,'')"}
        fl=['name','vers','yanked: bool','rust_version = ""','v = 1','links = ""','deps: [{name, optional: bool}]']; random.shuffle(fl)
        cond=[];sc=[];x=random.random()
        if x<.2: cond.append("r.yanked");sc.append("yanked")
        elif x<.4: cond.append('"serde" in r.name');sc.append("contains(name,'serde')")
        elif x<.6: cond.append('r.links != ""');sc.append("links is not null and links!=''")
        elif x<.8: cond.append(r'r.vers.matches(r"^0\.\d+\.\d+$") and not r.yanked');sc.append(r"regexp_matches(vers,'^0\.\d+\.\d+$') and not yanked")
        aggs=[];sa=[]
        for a in random.sample(["n","deps","maxd","names","opt","last","first"],random.choice([1,2,3])):
            if a=="n": aggs.append(("K.n += 1","v.n"));sa.append("count(*)")
            if a=="deps": aggs.append(("K.d += len(r.deps)","v.d"));sa.append("sum(nd)")
            if a=="maxd": aggs.append(("K.m max= len(r.deps)","v.m"));sa.append("max(nd)")
            if a=="names": aggs.append(("K.s.add(r.name)","len(v.s)"));sa.append("count(distinct name)")
            if a=="opt": aggs.append(("for d in r.deps { if d.optional { K.o += 1 } }","v.o"));sa.append("sum(len(list_filter(deps, lambda d: d.optional)))")
            if a=="first": aggs.append(("K.first min= r.name.lower()","v.first"));sa.append("min(lower(name))")
            if a=="last": aggs.append(("K.w max= len(r.name)","v.w"));sa.append("max(strlen(name))")
        body=" ".join(k for k in ks)+" ".join(cond)+" ".join(a for a,_ in aggs)
        use=[f for f in fl if ("r."+f.split(":")[0].split(" ")[0]) in " ".join([key.get(k,"r."+k) for k in ks]+cond+[a for a,_ in aggs])]
        src=f'json("{cr[1]}", {{{", ".join(use) or "name"}}})'
    kx=[key.get(k,"r."+k) for k in ks]
    K="m["+"][".join([f'"{{{kx[0]}}}|{{{kx[1]}}}"' if len(kx)>1 else f'"{{{kx[0]}}}"'])+"]"
    cnd=" and ".join(cond)
    body="\n    ".join(a.replace("K",K).replace("new_K","K") for a,_ in aggs)
    body=f"    K.all += 1\n    ".replace("K",K)+body
    if cnd: body=f"    if !({cnd}) {{ continue }}\n"+body if random.random()<.5 else f"    if {cnd} {{\n{body}\n    }}"
    p=f"var m = {{}}\n{random.choice(['flow','flow','for'])} r in {src} {{\n{body}\n}}\nfor k, v in m.sorted() {{ print(\"{{k}}\\t{{v.all}}"+"".join("\\t{%s}"%b for _,b in aggs)+"\") }\n"
    kk=" || '|' || ".join(f"cast(coalesce({sk.get(k,k)}, '') as varchar)" if k not in("nd","v","yanked") else f"cast({sk.get(k,k)} as varchar)" for k in ks)
    s2=[]
    for x in sa:
        s2.append(x)
    med=[i for i,x in enumerate(sa) if "list_sort" in x]
    sql=f"select {kk} as k, count(*), {', '.join(sa)} from {t}"+(f" where {' and '.join(sc)}" if sc else "")+" group by 1"
    return p,sql.replace("len(list(1))","count(*)")
def close(a,b):
    if a==b: return True
    try: x,y=float(a),float(b); return abs(x-y)<=1e-6*max(1,abs(x),abs(y))
    except: return False
bad=0;t0=time.time();empty=0
for i in range(N):
    p,sql=one()
    o=subprocess.run([S,"--threads","2","-e",p],capture_output=True,text=True,env=env)
    if o.returncode or "note:" in o.stderr: bad+=1; print("ERR",p,o.stderr[:600]); continue
    try: w=sorted([[str(x).lower() if isinstance(x,bool) else str(x) for x in r] for r in c.execute(sql).fetchall()],key=lambda r:r[0].encode())
    except Exception as e: print("SQL",sql,str(e)[:300]); bad+=1; continue
    g=[l.split("\t") for l in o.stdout.split("\n")[:-1]]
    empty+=not g
    if len(g)!=len(w) or not all(len(a)==len(b) and all(map(close,a,b)) for a,b in zip(g,w)):
        bad+=1; d=[(a,b) for a,b in zip(g,w) if not all(map(close,a,b))][:2]
        print("DIFF",p,sql,len(g),len(w),d)
    if bad>2: break
print(seed,"done",i+1,"bad",bad,"empty",empty,round(time.time()-t0,1))

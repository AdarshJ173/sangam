"""Random programs about names for the same list, map or record: Python and Sangam must print the same, or Sangam must refuse."""
import random, shutil, subprocess, sys, os, tempfile, concurrent.futures as cf
SG=os.environ.get('SANGAM') or os.path.join(os.path.dirname(os.path.abspath(__file__)),'../target/release/sangam')
D=tempfile.mkdtemp()
def gen(seed):
    R=random.Random(seed); o=[]
    n=[0]
    # vars: rec: r0..r2, lists: rows0, rows1 (of rec), maps m0 (str->rec), ls: lists of int l0..l2, ll: list of lists, ml: map str->list
    rc=lambda i:'{"n": %s, "w": 0.5, "t": [%s]}'%(i,i)
    for i in range(3): o.append(f'r{i} = {rc(i)}')
    for i in range(2): o.append(f'rows{i} = [{rc(i+5)}, {rc(i+7)}, {rc(i+9)}]')
    o+=['m0 = {"a": '+rc(20)+', "b": '+rc(21)+'}']
    for i in range(3): o.append(f'l{i} = [{i}, {R.randint(0,9)}]')
    o+=['ll = [[1, 2], [3]]','ml = {"a": [5], "b": [6, 7]}']
    def ix(d): return R.choice(['0','1','-1']+(['i % 2'] if d else []))
    def k(d): return R.choice(['"a"','"b"']+(['"ab"[i % 2]'] if d else []))
    def recplace(d): return R.choice([f'rows{R.randint(0,1)}[{ix(d)}]',f'm0[{k(d)}]'])
    def listplace(d): return R.choice([f'll[{ix(d)}]',f'ml[{k(d)}]',f'r{R.randint(0,2)}["t"]',recplace(d)+'["t"]'])
    def st(d,ind,vs):
        p='    '*ind; c=R.random(); r=f'r{R.randint(0,2)}'; l=f'l{R.randint(0,2)}'; v=R.randint(1,99)
        if vs and R.random()<.3: r=R.choice(vs)
        if c<.16: return [p+f'{r}["n"] += {v}']
        if c<.20: return [p+f'{r}["w"] = {r}["n"] / 2']
        if c<.25: return [p+f'{r}["t"].append({v})']
        if c<.29: return [p+f'{recplace(d)}["n"] += {v}']
        if c<.33 and r[0]=='r': return [p+f'{r} = {rc(v)}']
        if c<.38 and r[0]=='r': return [p+f'{r} = {recplace(d)}']
        if c<.41: return [p+f'r{R.randint(0,2)} = {r}']
        if c<.48: return [p+f'rows{R.randint(0,1)}.append({r})']
        if c<.53: return [p+f'm0[{k(d)}] = {r}']
        if c<.57: return [p+f'{l}.append({v})']
        if c<.60: return [p+f'{l} = {listplace(d)}']
        if c<.63: return [p+f'{l} = l{R.randint(0,2)}']
        if c<.66: return [p+f'{l} = [{v}]']
        if c<.69: return [p+R.choice([f'll.append({l})',f'ml[{k(d)}] = {l}',f'{r}["t"] = {l}'])]
        if c<.72: return [p+f'{listplace(d)}.append({v})']
        if c<.74: return [p+f'{l}.sort(reverse=True)']
        if c<.76: return [p+R.choice(['rows0.sort(key=lambda x: x["n"])','rows1.reverse()','rows0.pop(0) if len(rows0) > 2 else 0'][:2])]
        if c<.78: return [p+f'print({r}["n"], len({r}["t"]))']
        if c<.80: return [p+f'print(len({l}), {l}[0])']
        if c<.82: return [p+f'{r} = {r}.copy()' if False else p+f'{l} = {l}.copy()']
        if d<2 and c<.90:
            n[0]+=1; b=[]
            for _ in range(R.randint(1,3)): b+=st(d,ind+1,vs)
            e=[]
            if R.random()<.5:
                e=[p+'else:']
                for _ in range(R.randint(1,2)): e+=st(d,ind+1,vs)
            return [p+f'if {r}["n"] % 2 == 0:']+b+e
        if d<1 and c<.95:
            b=[]
            for _ in range(R.randint(2,5)): b+=st(d+1,ind+1,vs)
            if R.random()<.2: b+=['    '*(ind+1)+f'if {r}["n"] > 50:','    '*(ind+2)+R.choice(['break','continue'])]; b+=st(d+1,ind+1,vs)
            return [p+'for i in range(3):']+b
        if d<1:
            n[0]+=1; x=f'x{n[0]}'; b=[]
            for _ in range(R.randint(1,4)):
                b+=[q for q in st(d+3,ind+1,vs+[x]*3)]
            b=[q.replace('i % 2','0') for q in b]
            h=R.choice([f'for {x} in rows{R.randint(0,1)}:',f'for {x} in m0.values():',f'for k{n[0]}, {x} in m0.items():'])
            # Python refuses or loops for ever if it grows meanwhile
            w=h.split(' in ')[1].split('.')[0].rstrip(':')
            b=[q for q in b if f'{w}.append' not in q and f'{w}.sort' not in q and f'{w}.reverse' not in q]
            fix=[]
            for i,q in enumerate(b):
                fix.append(q)
                if q.rstrip().endswith(':') and (i+1>=len(b) or len(b[i+1])-len(b[i+1].lstrip())<=len(q)-len(q.lstrip())): fix.append(q[:len(q)-len(q.lstrip())]+'    pass')
            return [p+h]+(fix or [p+'    pass'])
        return [p+f'{r}["n"] += {v}']
    for _ in range(R.randint(3,9)): o+=st(0,0,[])
    for i in range(3): o.append(f'print(r{i}["n"], r{i}["w"], len(r{i}["t"]))' )
    for i in range(2): o+=[f'for q in rows{i}:','    print(q["n"], q["w"], len(q["t"]), sum(q["t"]))']
    o+=['for k in ["a", "b"]:','    print(k, m0[k]["n"], len(m0[k]["t"]), sum(ml[k]))']
    for i in range(3): o.append(f'print(len(l{i}), l{i}[0], sum(l{i}))')
    o+=['for q in ll:','    print(len(q), sum(q))']
    return '\n'.join(o)+'\n'
def one(seed):
    s=gen(seed); f=f'{D}/{seed}.py'; open(f,'w').write(s)
    try: a=subprocess.run(['python3','-I',f],capture_output=True,text=True,timeout=10)
    except subprocess.TimeoutExpired: return seed,'skip',''
    if a.returncode: return seed,'skip',a.stderr[-200:]
    b=subprocess.run([SG,'run',f],capture_output=True,text=True,timeout=20,env={**os.environ,'SANGAM_CACHE':D+'/c'})
    if b.returncode==0 and a.stdout==b.stdout: r='same'
    elif 'error[E034]' in b.stderr: r='refused'
    elif b.returncode==0: r='WRONG'
    else: r='other'
    if r in('same',): os.remove(f)
    return seed,r,b.stderr[:300]
a=int(sys.argv[2]) if len(sys.argv)>2 else 0
b=a+(int(sys.argv[1]) if len(sys.argv)>1 else 500); c={}
with cf.ThreadPoolExecutor(4) as ex:
    for s,r,e in ex.map(one,range(a,b)):
        c.setdefault(r,[]).append(s)
        if r=='other' and len(c[r])<4: print(s,e)
print({k:len(v) for k,v in c.items()})
for s in (c.get('WRONG',[])+c.get('other',[]))[:3]: print(f'--- program {s}'); print(gen(s))
shutil.rmtree(D,ignore_errors=True)
# It must not go quiet: most programs run, few are skipped.
sys.exit(bool(c.get('WRONG') or c.get('other') or len(c.get('same',[]))<(b-a)*.6))

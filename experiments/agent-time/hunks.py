import json,re,glob,collections
out={}
for f in sorted(glob.glob('/home/claude/data/morg*/traces/*/run-*/python-larger-sqlalchemy/trajectory.json')):
    d=json.load(open(f)); h=set(); cmds=0
    for st in d['steps']:
        for r in (st.get('observation') or {}).get('results',[]):
            t=str(r.get('content')); cur=None
            for l in t.replace('\\n','\n').split('\n'):
                m=re.match(r'--- a/(\S+)',l) or re.match(r'diff --git a/(\S+) ',l)
                if m: cur=m[1]
                m=re.match(r'@@ -(\d+)(?:,(\d+))? \+\d+(?:,\d+)? @@(.*)',l)
                if m and cur and cur.startswith('lib/'): h.add((cur,int(m[1]),int(m[2] or 1),m[3].strip()))
    s=json.dumps(d); 
    k='/'.join(f.split('/')[-4:-2]); out[k]=sorted(h)
    print(k,len(h),collections.Counter(x[0].split('sqlalchemy/')[1] for x in h).most_common(7), 'apply_patch',s.count('Begin Patch'))
json.dump(out,open('/tmp/out/sa_hunks.json','w'))

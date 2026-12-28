"""Makes the benchmark inputs. Same seed, same bytes. Usage: gen.py OUTDIR [megabytes]"""
import random, sys, os, json
out, mb = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 512
os.makedirs(out, exist_ok=True)
rnd = random.Random(20261228)
paths = [f"/api/{a}/{b}" for a in ("users","orders","items","search","auth","cart","pay","feed") for b in range(250)]
agents = ["Mozilla/5.0 (X11; Linux x86_64) \"compat\"", "curl/8.5.0", "python-requests/2.32", "okhttp/4.12"]
methods = ["GET","GET","GET","POST","PUT","DELETE"]
def rec(i):
    st = rnd.choices([200,201,204,301,304,400,401,403,404,429,500,502,503],[600,40,30,10,60,20,15,10,60,8,10,5,4])[0]
    return {"ts": f"2026-12-{1+i%28:02d}T{i//3600%24:02d}:{i//60%60:02d}:{i%60:02d}Z","level":"error" if st>=500 else "info","id":f"{rnd.getrandbits(64):016x}",
      "ip":f"10.{rnd.randrange(256)}.{rnd.randrange(256)}.{rnd.randrange(256)}","method":rnd.choice(methods),"path":rnd.choice(paths),
      "status":st,"bytes":rnd.randrange(120,90000),"ms":round(rnd.expovariate(1/40),3),"ua":rnd.choice(agents),"user":{"id":rnd.randrange(100000),"plan":rnd.choice(["free","pro","team"])},"tags":["edge","v2"]}
recs = [rec(i) for i in range(60000)]
# The block of 60,000 records repeats until the file is big enough; tools can't exploit that.
def blow(name, lines, header=""):
    blk = "".join(lines).encode()
    n = max(1, mb*1024*1024//len(blk))
    with open(f"{out}/{name}","wb") as f:
        f.write(header.encode())
        for _ in range(n): f.write(blk)
    print(name, os.path.getsize(f"{out}/{name}")//1048576, "MB", n*len(lines), "records")
blow("log.jsonl",[json.dumps(r,separators=(",",":"))+"\n" for r in recs])
blow("log.csv",[f'{r["ts"]},{r["ip"]},{r["method"]},{r["path"]},{r["status"]},{r["bytes"]},{r["ms"]}\n' for r in recs],"ts,ip,method,path,status,bytes,ms\n")
blow("access.log",[f'{r["ip"]} - - [{r["ts"]}] "{r["method"]} {r["path"]} HTTP/1.1" {r["status"]} {r["bytes"]} "-" "{r["ua"].replace(chr(34),"")}"\n' for r in recs])

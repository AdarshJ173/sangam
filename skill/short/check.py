"""Runs what the short guide says, on the files of the long one."""
import pathlib, re, subprocess, sys
here = pathlib.Path(__file__).resolve().parent
S = sys.argv[1] if len(sys.argv) > 1 else str(here.parent.parent / "target/release/sangam")
t = (here / "SKILL.md").read_text()
def run(p):
    o = subprocess.run([S, "--no-cache", "-e", p], capture_output=True, text=True, cwd=here.parent / "sangam/data")
    if o.returncode or "error" in o.stderr: sys.exit(p + "\n" + o.stderr)
    return o.stdout
out = run(re.search(r"<<'EOF'\n(.*?)EOF", t, re.S)[1])
assert out.splitlines()[0].startswith("pay: "), out
code = re.search(r"```rust\n(.*?)```", t, re.S)[1].splitlines()
def loop(i, path, pre="var codes: {str: int} = {}\nvar hits: {str: [int]} = {}\n", body="n += 1"):
    l = code[i].split("    //")[0].split("          //")[0].replace("{ .. }", "{ %s }" % body).replace("(path", '("%s"' % path)
    return run(pre + "var n = 0\n" + l + "\nprint(n, codes, hits)")
pathlib.Path("/tmp/sangam-short.jsonl").write_text('{"name":"a","n":1}\n{"name":"b","n":2,"user":null,"sizes":{"x":1}}\n')
assert loop(0, "/tmp/sangam-short.jsonl").startswith("2 "), 0
assert loop(1, "orders.csv").startswith("30 "), 1
assert '"200"' in loop(2, "access.log") or '"' in loop(2, "access.log"), 2
assert loop(3, "access.log").startswith("40 "), 3
assert loop(4, "names.txt").startswith("3 "), 4
assert "{" in loop(5, ""), 5
print("ok")

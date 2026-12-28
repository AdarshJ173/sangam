"""Which runs read big data or log files, how big, and with how many different commands.

    python3 -I bigfiles.py NAME=calls.jsonl=RAW_DIR ...

Sizes come from anywhere in the run's own log (ls -l, ls -s, du, wc -c, stat). A file is read when a command other
than those names it. The clock, where there is one, gives the time of the commands that read data.
"""
import collections, glob, json, os, re, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../python"))
from classify import classify
from extract import HEREDOC
from timing import ASK, kind, union

BIG = 50e6
EXT = r"(?:csv|tsv|jsonl?|ndjson|log|txt|parquet|feather|arrow|h5ad|h5|hdf5|loom|mtx|rds|npz|npy|pkl|pickle|xlsx|sqlite3?|db|sql|xml|dat|bin|fa|fasta|fastq|bam|vcf|gz|bz2|xz|zst|zip|tar|out|pdf|warc|arff|tiff?|nc)"
NAME = r"(?<![\w./+@=-])([\w./+@=-]{1,200}?\." + EXT + r")(?![\w])"
TEXT = re.compile(r"\.(csv|tsv|jsonl?|ndjson|log|txt|sql|xml|out|fa|fasta|fastq|vcf)$")
UNIT = {"": 1, "K": 1e3, "M": 1e6, "G": 1e9, "T": 1e12, "B": 1}
LS = re.compile(r"[-l][rwxsStT-]{9}[.+@]?\s+\d+\s+\S+\s+\S+\s+(\d[\d.,]*)([KMGT]?)\s+\S+\s+\S+\s+(?:[\d:.]+\s+)?(?:[+-]\d{4}\s+)?" + NAME)
DU = re.compile(r"^\s*(\d[\d.]*)([KMGT]?)i?B?\s+" + NAME + r"\s*$", re.M)
LOOK = re.compile(r"^\s*(ls|du|stat|file|find|cd|pwd|echo|wc -c|rm|mv|cp|mkdir|touch|chmod|which|df|test|\[|tree|git)\b")


def num(a, u):
    try:
        return float(a.replace(",", "")) * UNIT[u]
    except ValueError:
        return 0


def sizes(text):
    out = {}
    text = "\n".join(l for l in text.split("\n") if len(l) < 300 and re.search(r"\d", l) and re.search(r"\." + EXT, l))
    for m in LS.finditer(text):
        out[os.path.basename(m[3])] = max(out.get(os.path.basename(m[3]), 0), num(m[1], m[2]))
    for m in DU.finditer(text):
        if m[2] or num(m[1], "") > 1e5:  # plain du counts kilobytes, wc -c bytes; only big plain numbers are bytes
            out.setdefault(os.path.basename(m[3]), num(m[1], m[2]))
    return out


def reads(cmd):
    """Names of data files in the parts of a command that do more than look at the file's entry."""
    got = set()
    body = [m.group(3) for m in HEREDOC.finditer(cmd)]
    rest = HEREDOC.sub(" ", cmd)
    for p in re.split(r"&&|\|\||;|\n", rest) + body:
        if not LOOK.match(p):
            got |= {os.path.basename(m) for m in re.findall(NAME, p)}
    return got


def raw_text(d, run):
    """The run's own log, wherever the archive keeps it."""
    for p in (os.path.join(d, run), *glob.glob(os.path.join(glob.escape(d), "**", glob.escape(run)), recursive=True)):
        fs = [p] if os.path.isfile(p) else glob.glob(glob.escape(p) + "/**/*.json*", recursive=True) if os.path.isdir(p) else []
        if fs:
            t = "\n".join(open(f, encoding="utf-8", errors="replace").read() for f in fs if not f.endswith(".gz"))
            return t.replace("\\\\n", "\n").replace("\\n", "\n").replace("\\r", "").replace("\\t", "\t")
    return ""


def main():
    print(f"{'':4}{'runs':>5}{'log found':>10}{'data file read':>15}{'size known':>11}{'>=50MB':>8}{'share':>7}{'text':>6}{'3+ cmds':>8}")
    for a in sys.argv[1:]:
        name, f, d = a.split("=")
        runs, model = collections.defaultdict(list), 0.0
        for l in open(f):
            c = json.loads(l)
            if "model" in c:
                model += c["s"] if c["s"] <= 600 else 0
            elif "cmd" in c:
                runs[c["run"]].append(c)
        tasks, bigtasks = set(), set()
        found = anydata = known = big = text = thrice = 0
        ex, iv_big, iv_data, iv_scan = collections.Counter(), collections.defaultdict(list), collections.defaultdict(list), collections.defaultdict(list)
        tools = collections.defaultdict(list)
        for r, cs in runs.items():
            t = raw_text(d, r) if d != "-" else "\n".join(c.get("out") or "" for c in cs)
            found += bool(t)
            sz, by = sizes(t), collections.defaultdict(set)
            for c in cs:
                timed = c.get("t0") is not None and c.get("t1") is not None and c["tool"] not in ASK
                if timed:
                    tools[r].append((c["t0"], c["t1"]))
                got = reads(c["cmd"]) if c["cmd"] else {os.path.basename(c["path"])} if re.search(r"\." + EXT + "$", str(c["path"])) else set()
                for g in got:
                    by[g].add(c["cmd"])
                if timed and got:
                    iv_data[r].append((c["t0"], c["t1"]))
                if timed and any(sz.get(g, 0) >= BIG for g in got):
                    iv_big[r].append((c["t0"], c["t1"]))
                if timed and c["cmd"] and kind(c["cmd"]) == "search or read" and not c["scripts"] or \
                        timed and c["scripts"] and all(classify(s["src"])[0].startswith("fits") for s in c["scripts"]) and kind(c["cmd"]) not in ("tests", "build"):
                    iv_scan[r].append((c["t0"], c["t1"]))
            anydata += bool(by)
            known += any(g in sz for g in by)
            b = {g for g in by if sz.get(g, 0) >= BIG}
            big += bool(b)
            task = re.sub(r"(-larger|-smaller)|__.*|\.\w+$", "", next((p for p in r.split("/")[::-1] if p not in ("agent", "mini-swe-agent") and not re.fullmatch(r"r\d+", p)), r)) if name != "F" else r.split("/")[0]
            tasks.add(task)
            if b:
                bigtasks.add(task)
            text += any(TEXT.search(g) for g in b)
            thrice += any(len(by[g]) >= 3 for g in b)
            for g in b:
                ex[f"{g} {sz[g] / 1e6:.0f} MB"] += 1
        n = len(runs)
        print(f"{name:4}{n:5}{found:10}{anydata:15}{known:11}{big:8}{100 * big / n:6.1f}%{text:6}{thrice:8}")
        print(f"       tasks with a big file: {len(bigtasks)} of {len(tasks)}")
        w = model + sum(union(v) for v in tools.values())
        if tools:
            sh = lambda iv: 100 * sum(union(v) for v in iv.values()) / w
            slow = sum(b - a >= 1 for v in iv_scan.values() for a, b in v)
            print(f"       of the wait: commands naming a data file {sh(iv_data):.2f}%, a known big one {sh(iv_big):.2f}%; "
                  f"plain searches, reads and fitting scripts {sh(iv_scan):.2f}% ({slow} of {sum(map(len, iv_scan.values()))} took 1 s or more)")
        if ex:
            print("       " + ", ".join(k for k, _ in ex.most_common(8)))


main()

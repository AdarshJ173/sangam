"""How long do fitting scripts take? Runs the ones that need no file, no arguments and no input: a script
that reads the project's files can't be rerun without the project.

    python3 -I runtime.py calls.jsonl ...

Each runs as `nobody` in new network, process and mount namespaces: no network, everything read-only,
/home, /root, /mnt and /tmp hidden behind empty memory file systems, an empty environment, 10 s at most.
"""
import ast, json, os, re, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from classify import classify

FILES = re.compile(r"\bopen\(|read_text|read_bytes|\bos\.|pathlib|Path\(|glob|sys\.(argv|stdin)|shutil|input\(|random|time\b")
BOX = ("mount --make-rprivate / && for d in /home /root /mnt /tmp /run; do mount -t tmpfs none $d; done; "
       "mount -o remount,bind,ro / 2>/dev/null; cd /tmp; "
       "exec setpriv --reuid 65534 --regid 65534 --clear-groups --no-new-privs --bounding-set=-all --inh-caps=-all "
       "env -i PATH=/usr/bin:/bin sh -c 's=$(date +%s%N); timeout 10 \"$0\" -I - >/tmp/o 2>/tmp/e; r=$?; e=$(date +%s%N); echo $r $((e-s))' \"$1\"")
PY = os.path.realpath(sys.executable)


def run(src):
    p = subprocess.run(["unshare", "-n", "-p", "-f", "-m", "--mount-proc", "sh", "-c", BOX, "box", PY],
                       input=src.encode(), capture_output=True, timeout=30)
    r, ns = p.stdout.split()
    return int(r), int(ns) / 1e6


if __name__ == "__main__":
    base = sorted(run("pass")[1] for _ in range(21))[10]
    srcs, fit = set(), 0
    for f in sys.argv[1:]:
        for l in open(f):
            for s in json.loads(l).get("scripts", []):
                if classify(s["src"])[0].startswith("fits"):
                    fit += 1
                    if not FILES.search(s["src"]):
                        srcs.add(s["src"])
    ok, bad, slow = [], 0, []
    for s in sorted(srcs):
        r, ms = run(s)
        if r == 0:
            ok.append(ms - base)
        elif r == 124:
            slow.append(s[:80])
        else:
            bad += 1
    ok.sort()
    q = lambda p: ok[min(len(ok) - 1, int(p * len(ok)))]
    print(f"{fit} fitting scripts, {len(srcs)} different ones need nothing from outside: {len(ok)} ran, {bad} stopped with an error, {len(slow)} passed 10 s")
    print(f"empty script {base:.1f} ms; on top of that: median {q(.5):.1f}, 75% {q(.75):.1f}, 90% {q(.9):.1f}, 95% {q(.95):.1f}, longest {ok[-1]:.0f} ms; "
          f"over 100 ms: {sum(x > 100 for x in ok)}, over 1 s: {sum(x > 1000 for x in ok)}")

"""How much tool time goes to commands that were already run, and could have been answered from before.

    python3 -I repeats.py NAME=calls.jsonl ...

again      the same command text appeared earlier in the run
unchanged  and nothing since then could have changed a file (every shell command is taken to change files
           unless all of its parts are known readers, tests or builds; so this is a low estimate)
fresh      time in the part of the run before anything could have changed a file: work that another agent
           on the same checkout would repeat
"""
import collections, json, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from extract import HEREDOC
from timing import ASK, KINDS, kind

READ_TOOLS = {"Read", "Grep", "Glob", "TodoWrite", "WebFetch", "WebSearch", "read", "think", "recall", "LS", "ToolSearch"}
SAFE = re.compile(r"^\s*(cd|rg|grep|egrep|find|ls|cat|head|tail|awk|wc|tree|jq|fd|nl|diff|sort|uniq|cut|which|pwd|echo|stat|file|"
                  r"printf|test|\[|true|sleep|time|timeout|date|type|env|export|set|sed -n|sed -E -n|ps|du|df|tr|column|basename|"
                  r"dirname|realpath|command -v|git (?:-\S+ \S+ )*(?:status|log|diff|show|blame|grep|ls-files|rev-parse|branch$|remote|describe|"
                  r"--no-pager)|\S*python[\d.]* -m (?:pytest|unittest|mypy)|pytest|ruff check|mypy|cargo (?:test|check|build|clippy|nextest)|"
                  r"go (?:test|vet|build)|(?:npm|pnpm|yarn)(?: run)? \S*(?:test|check|lint|build)|make|ninja|\./gradlew|gradle|mvn|"
                  r"\S*mvnw|ctest|tsc|node_modules/\.bin/(?:vitest|tsc|jest|eslint))(\s|$)")


def changes(c):
    if not c["cmd"]:
        return c["tool"] not in READ_TOOLS
    if re.search(r"(?<![0-9&])>{1,2}\s*(?!/dev/null|&|/tmp/)\S", HEREDOC.sub("", c["cmd"])) or c["scripts"]:
        return True
    parts = [p for p in re.split(r"&&|\|\||;|\n|\|", re.sub(r"'[^']*'|\"[^\"]*\"", "X", c["cmd"])) if p.strip()]
    return not all(SAFE.match(p) for p in parts)


for a in sys.argv[1:]:
    name, f = a.split("=")
    runs, model = collections.defaultdict(list), 0.0
    for l in open(f):
        c = json.loads(l)
        if "model" in c:
            model += c["s"] if c["s"] <= 600 else 0
        elif c.get("t0") is not None and c.get("t1") is not None and c["tool"] not in ASK and not c.get("side"):
            runs[c["run"]].append(c)
    tot, again, unch, fresh, k_un, n_again, n_un, n = 0.0, 0.0, 0.0, 0.0, collections.Counter(), 0, 0, 0
    for r in runs.values():
        last, epoch = {}, 0
        for c in sorted(r, key=lambda c: c["t0"]):
            d = max(0.0, c["t1"] - c["t0"])
            tot += d
            n += 1
            if c["cmd"]:
                if c["cmd"] in last:
                    again += d
                    n_again += 1
                    if last[c["cmd"]] == epoch and not changes(c):
                        unch += d
                        n_un += 1
                        k_un[kind(c["cmd"])] += d
                last[c["cmd"]] = epoch
            ch = changes(c)
            if epoch == 0 and not ch:
                fresh += d
            epoch += ch
            if ch and c["cmd"]:
                last[c["cmd"]] = epoch
    w = tot + model
    print(f"{name}: tool time {tot / 3600:.2f} h of {w / 3600:.2f} h; again {100 * again / w:.2f}% of the wait ({n_again} of {n} calls), "
          f"unchanged {100 * unch / w:.2f}% ({n_un}), before the first change {100 * fresh / w:.2f}%", dict((k, round(v)) for k, v in k_un.most_common(4)))

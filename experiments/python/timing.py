"""How much of a run's wait is spent in scripts that fit, and in everything else.

    python3 -I timing.py NAME=calls.jsonl ...

Wait = the model's time plus the tools' time. Tools that ran at once are counted once (union of intervals).
Left out as waiting for a person: gaps before the model over 10 minutes, and tools that ask the user.
"""
import collections, json, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from classify import classify
from extract import HEREDOC

ASK = {"AskUserQuestion", "ExitPlanMode", "EnterPlanMode", "Task", "Agent", "TaskOutput"}
KINDS = [
    ("tests", r"\b(pytest|tox|nox|unittest|ctest|jest|vitest|mocha|rspec|phpunit|go test|cargo (?:test|nextest)|"
              r"(?:npm|pnpm|yarn|bun)(?: run)? (?:-\S+ )*\S*test\S*|(?:gradlew?|mvnw?|make|just|ninja|meson|bazel)\b[^|;&\n]*(?:test|check)\S*|runtests?\S*|test_\w+\.py)"),
    ("build", r"\b(make|cmake|ninja|cargo|gcc|g\+\+|clang|rustc|javac|gradlew?|mvnw?|tsc|webpack|go (?:build|vet|run)|"
              r"(?:npm|pnpm|yarn|bun) (?:run )?\S*(?:build|lint|check|typecheck)\S*|ruff|mypy|eslint|meson|bazel|just)\b"),
    ("install", r"\b(pip3?|uv|apt(?:-get)?|npm|pnpm|yarn|bun|conda|brew|gem|poetry|apk)\s+(?:-\S+ )*(install|add|sync|update|i|ci)\b"),
    ("python file", r"python[\d.]*\s+(?:-\S+ )*[\w./~-]+\.py|python[\d.]*\s+-m\s"),
    ("wait", r"\b(sleep|wait|timeout \d+ tail)\b"),
    ("git", r"(^|[;&|(]\s*)git\b"),
    ("search or read", r"(^|[;&|(\n]\s*)(rg|grep|find|ls|cat|head|tail|sed|awk|wc|tree|jq|fd|nl|diff|sort|cut|which|pwd|echo|stat|file|printf|cd|test)\b"),
]


def kind(cmd):
    bare = HEREDOC.sub(" ", cmd)
    for k, r in KINDS:
        if re.search(r, bare):
            return k
    return "other"


def only_script(cmd):
    """Nothing in the command but cd, variables and one Python script."""
    bare = HEREDOC.sub("", cmd)
    bare = re.sub(r"-c\s*('[^']*'|\"(?:[^\"\\]|\\.)*\")", "-c X", bare, flags=re.S)
    parts = [p.strip() for p in re.split(r"&&|\|\||;|\n|\|", bare) if p.strip()]
    if re.search(r"\.py\b|\s-m\s", bare):
        return False
    return all(re.match(r"(cd|export|set)\b|[A-Z_]+=\S*$|(\S*/)?python[\d.]*\b|(head|tail)\b", p) for p in parts)


def union(iv):
    tot, end = 0.0, -1e18
    for a, b in sorted(iv):
        tot += max(0, b - max(a, end))
        end = max(end, b)
    return tot


def main():
    for a in sys.argv[1:]:
        name, f = a.split("=")
        model, iv, by, durs, fits, alone, py_all, n = 0.0, collections.defaultdict(list), collections.Counter(), [], 0.0, 0.0, 0.0, 0
        cnt, per_model, per_fit = collections.Counter(), collections.Counter(), collections.Counter()
        for l in open(f):
            c = json.loads(l)
            if "model" in c:
                if c["s"] <= 600:
                    model += c["s"]
                    per_model[c["model"]] += c["s"]
                continue
            if c.get("t0") is None or c.get("t1") is None or c["tool"] in ASK or c.get("side"):
                continue
            d = max(0.0, c["t1"] - c["t0"])
            iv[c["run"]].append((c["t0"], c["t1"]))
            cl = [classify(s["src"])[0] for s in c["scripts"]]
            k = "python script" if cl else kind(c["cmd"]) if c["cmd"] else "editor and other tools"
            if cl and kind(c["cmd"]) in ("tests", "build", "install"):
                k = kind(c["cmd"])
            by[k] += d
            cnt[k] += 1
            if cl:
                py_all += d
                if all(x.startswith("fits") for x in cl):
                    n += 1
                    fits += d
                    per_fit[c["run"]] += d
                    if only_script(c["cmd"]):
                        alone += d
                        durs.append(d)
        tool = sum(union(v) for v in iv.values())
        wait = model + tool
        print(f"\n{name}: {len(iv)} runs, wait {wait / 3600:.2f} h, model {100 * model / wait:.1f}%, tools {100 * tool / wait:.1f}%")
        print(f"  commands with a fitting script: {n}, {fits:.1f} s whole = {100 * fits / wait:.2f}% of the wait; "
              f"nothing else in the command: {len(durs)}, {alone:.1f} s = {100 * alone / wait:.2f}%; any Python script: {100 * py_all / wait:.2f}%")
        if n:
            print(f"  to save 5% of the wait, each fitting script would have to take {0.05 * wait / n:.1f} s")
        if durs:
            durs.sort()
            q = lambda p: durs[min(len(durs) - 1, int(p * len(durs)))]
            print(f"  their seconds: median {q(.5):.3f}, 90% {q(.9):.3f}, 99% {q(.99):.3f}, longest {durs[-1]:.2f}; over 1 s: {sum(d > 1 for d in durs)}")
        s = sum(by.values()) or 1
        print("  tool time: " + ", ".join(f"{k} {100 * v / s:.1f}% ({cnt[k]})" for k, v in by.most_common()))


if __name__ == "__main__":
    main()

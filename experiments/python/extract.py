"""Turns saved agent runs into one line per tool call, plus the Python scripts inside shell commands.

    python3 -I extract.py pieces  DIR   > calls.jsonl    B: connector output of session pieces
    python3 -I extract.py claude  DIR   > calls.jsonl    D: whole Claude Code sessions
    python3 -I extract.py openhands DIR > calls.jsonl    C: OpenHands trajectories
    python3 -I extract.py atif DIR      > calls.jsonl    E1, E4: Harbor trajectories
    python3 -I extract.py mini DIR      > calls.jsonl    E2: mini-swe-agent
    python3 -I extract.py anthropic DIR > calls.jsonl    E3: requests in Anthropic's format
    python3 -I extract.py traces  DIR   > calls.jsonl    A: connector output of dataset rows

Runs nothing it reads. A call is {run, i, tool, cmd, path, t0, t1, think, bg, scripts}: t0 when the model
asked for it, t1 when its result came back (seconds, missing where the source has no clock), think the
seconds the model took before asking.
"""
import datetime, glob, json, os, re, sys

HEREDOC = re.compile(r"<<-?\s*(['\"]?)([A-Za-z_][\w.]*)\1[^\n]*\n(.*?)\n[ \t]*\2[ \t]*(?=\n|$|\)|\"|')", re.S)
PY = r"(?:(?:[\w./~$-]*/)?(?:python(?:3(?:\.\d+)?)?|pypy3?|py)|(?:uv|poetry|pipenv|pdm) run (?:--?[\w=.-]+ )*python3?)"
FLAGS = r"(?:\s+-(?:[bBdEhiIOqsSuvx]+|X\s*\S+|W\s*\S+))*"


def scripts(cmd):
    """Python given with -c or on standard input."""
    out, taken = [], []
    for m in HEREDOC.finditer(cmd):
        line = cmd[cmd.rfind("\n", 0, m.start()) + 1:m.start()]
        seg = re.split(r"[;&|(]", line)[-1]
        after = cmd[m.start():cmd.index("\n", m.start())]
        taken.append((m.start(), m.end()))
        if re.search(PY + FLAGS + r"(\s+-)?(\s[^|]*)?$", seg) and not re.search(r"\s-m\s|\s-c\s|\.py\b", seg):
            out.append({"how": "stdin", "src": m.group(3)})
        elif re.search(r"\|\s*" + PY + FLAGS + r"(\s+-)?\s*(\)|;|&|\||$)", after):
            out.append({"how": "stdin", "src": m.group(3)})
    for m in re.finditer(r"(?<![\w.-])" + PY + FLAGS + r"\s+-c\s*", cmd):
        if any(a <= m.start() < b for a, b in taken):
            continue
        src = shell_word(cmd, m.end())
        if src is not None:
            out.append({"how": "-c", "src": src})
    return out


def shell_word(s, i):
    """The shell word at s[i], quotes removed. None if it isn't closed (a cut-off command)."""
    out, start = [], i
    while i < len(s) and s[i] not in " \t\n;&|()<>":
        c = s[i]
        if c == "'" or s.startswith("$'", i):
            ansi = c == "$"
            i += 1 + ansi
            j = i
            while j < len(s) and s[j] != "'":
                j += 2 if ansi and s[j] == "\\" else 1
            if j >= len(s):
                return None
            w = s[i:j]
            out.append(re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m[1], m[1]), w) if ansi else w)
            i = j + 1
        elif c == '"':
            i += 1
            while i < len(s) and s[i] != '"':
                if s[i] == "\\" and i + 1 < len(s):
                    out.append({"\n": ""}.get(s[i + 1], s[i + 1]) if s[i + 1] in '"\\$`\n' else s[i:i + 2])
                    i += 2
                else:
                    out.append(s[i])
                    i += 1
            if i >= len(s):
                return None
            i += 1
        elif c == "\\" and i + 1 < len(s):
            out.append(s[i + 1])
            i += 2
        else:
            out.append(c)
            i += 1
    return "".join(out) if i > start else None


def ts(s):
    return datetime.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() if s else None


def call(run, i, tool, args, t0=None, t1=None, think=None):
    cmd = args.get("command") or args.get("cmd") or "" if isinstance(args, dict) else ""
    if isinstance(cmd, list):
        cmd = " ".join(cmd)
    if not isinstance(cmd, str):
        cmd = ""
    path = args.get("file_path") or args.get("path") or "" if isinstance(args, dict) else ""
    return {"run": run, "i": i, "tool": tool, "cmd": cmd, "path": path, "t0": t0, "t1": t1, "think": think,
            "bg": bool(isinstance(args, dict) and args.get("run_in_background")),
            "scripts": scripts(cmd) if cmd else []}


def claude_events(run, lines):
    """Claude Code session lines. The model's time runs from the last result (or prompt) to its last message."""
    open_, prev, i, seen = {}, None, 0, set()
    for l in lines:
        try:
            e = json.loads(l)
        except ValueError:
            continue
        if not isinstance(e, dict) or e.get("type") not in ("user", "assistant") or e.get("uuid") in seen:
            continue
        seen.add(e.get("uuid"))
        t, m = ts(e.get("timestamp")), e.get("message") or {}
        side = e.get("isSidechain") or e.get("agentId")
        c = m.get("content")
        if e["type"] == "assistant":
            for b in c if isinstance(c, list) else []:
                if isinstance(b, dict) and b.get("type") == "tool_use":
                    think = t - prev if t and prev and not side else None
                    open_[b["id"]] = call(run, i, b["name"], b.get("input") or {}, t, None, think)
                    i += 1
            if not side and t:
                yield {"model": run, "s": t - prev if prev else 0}
                prev = t
        else:
            real = not isinstance(c, list) or any(isinstance(b, dict) and b.get("type") == "text" for b in c)
            for b in c if isinstance(c, list) else []:
                if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("tool_use_id") in open_:
                    k = open_.pop(b["tool_use_id"])
                    k["t1"] = t
                    k["side"] = bool(side)
                    yield k
            if not side and t:
                prev = t
    for k in open_.values():
        yield k


def main(kind, d):
    if kind == "claude":
        for f in sorted(glob.glob(d + "/**/*.jsonl", recursive=True)):
            yield from claude_events(os.path.relpath(f, d), open(f, encoding="utf-8"))
    elif kind == "pieces":
        for f in sorted(glob.glob(d + "/*.txt")):
            s = open(f, encoding="utf-8").read()
            if "trace-commons" not in s[:300]:
                continue
            r = json.loads(s)["results"][0]["result"]
            off = r.get("offset", os.path.basename(f)[:20])
            yield from claude_events(f"{r['path'].split('/')[-1][:8]}@{off}", r["content"].split("\n"))
    elif kind == "openhands":
        for f in sorted(glob.glob(d + "/**/agent-logs/*.json", recursive=True)):
            run, last, acts = "/".join(f.split("/")[-5:-3]), None, {}
            for e in json.load(open(f, encoding="utf-8")):
                t = ts(e.get("timestamp"))
                if e.get("source") == "agent" and "action" in e:
                    yield {"model": run, "s": t - last if last else 0}
                    a = e.get("args") or {}
                    if e["action"] == "run_ipython":
                        a = {"command": "python3 - <<'IPY'\n" + (a.get("code") or "") + "\nIPY"}
                    k = call(run, e["id"], e["action"], a, t, None, t - last if last else None)
                    acts[e["id"]] = k
                    last = t
                elif "observation" in e:
                    k = acts.pop(e.get("cause"), None)
                    if k:
                        k["t1"] = t
                        yield k
                    last = t
            yield from acts.values()
    elif kind == "atif":
        for f in sorted(glob.glob(d + "/**/trajectory.json", recursive=True)):
            steps, run, last = json.load(open(f, encoding="utf-8")).get("steps"), "/".join(f.split("/")[-5:-1]), None
            if not steps:
                continue
            exact = f.replace("trajectory.json", "tool-calls.jsonl")
            if os.path.exists(exact):
                last = 0.0
                for l in open(exact, encoding="utf-8"):
                    e = json.loads(l)
                    if e.get("event") != "tool_call" or e.get("t_end_ms") is None:  # cut off by the time limit
                        continue
                    a, t0, t1 = e.get("input") or {}, e["t_start_ms"] / 1000, e["t_end_ms"] / 1000
                    if isinstance(a.get("command"), str) and a["command"].startswith("/bin/bash -lc "):
                        a = {"command": shell_word(a["command"], 14) or a["command"][14:]}
                    yield {"model": run, "s": max(0, t0 - last)}
                    yield call(run, e["seq"], e["tool"], a, t0, t1, max(0, t0 - last))
                    last = max(last, t1)
                continue
            for i, e in enumerate(steps):
                for c in e.get("tool_calls") or []:
                    a = c.get("arguments") or {}
                    if isinstance(a, dict):
                        a = {"command": a.get("command") or a.get("cmd") or a.get("CommandLine") or a.get("keystrokes")
                             or a.get("input") or "", "path": a.get("path") or a.get("file_path") or ""}
                    yield call(run, i, c.get("function_name"), a)
    elif kind == "mini":
        for f in sorted(glob.glob(d + "/**/trajectory.json", recursive=True)):
            i, last, open_, run = 0, None, {}, "/".join(f.split("/")[-6:-1])
            log = json.load(open(f, encoding="utf-8"))
            for m in log.get("messages", []) if isinstance(log, dict) else []:
                x = m.get("extra") or {}
                t = x.get("timestamp")
                if m.get("object") == "response":  # OpenAI's newer format
                    m = {"role": "assistant", "content": "", "tool_calls": [
                        {"id": a.get("tool_call_id") or a.get("call_id"), "function": {"name": "bash", "arguments": json.dumps(a)}}
                        for a in x.get("actions") or []]}
                elif m.get("type") == "function_call_output":
                    m = {"role": "tool", "tool_call_id": m.get("call_id"), "extra": x}
                if m.get("role") == "tool" and m.get("tool_call_id") in open_:
                    k = open_.pop(m["tool_call_id"])
                    k["t1"], k["out"] = t, str((m.get("extra") or {}).get("raw_output"))[:6000]
                    yield k
                if m.get("role") == "assistant" and t:
                    yield {"model": run, "s": t - last if last else 0}
                for c in m.get("tool_calls") or []:
                    try:
                        a = json.loads(c["function"]["arguments"])
                    except ValueError:
                        a = {}
                    open_[c.get("id")] = call(run, i, c["function"]["name"], a, t, None, t - last if t and last else None)
                    i += 1
                if m.get("role") == "assistant" and not m.get("tool_calls") and isinstance(m.get("content"), str):
                    for b in re.findall(r"```(?:bash|sh|mswea_bash_command)\n(.*?)\n```", m["content"], re.S):
                        yield call(run, i, "bash", {"command": b})
                        i += 1
                last = t or last
            yield from open_.values()
    elif kind == "anthropic":
        for f in sorted(glob.glob(d + "/**/trajectory.full.jsonl", recursive=True)):
            seen, i = set(), 0
            for l in open(f, encoding="utf-8"):
                r = json.loads(l)
                resp = r.get("response") or {}
                for m in r["request"]["messages"] + [{"role": "assistant", "content": resp.get("content")}]:
                    for b in m["content"] if isinstance(m.get("content"), list) and m["role"] == "assistant" else []:
                        if b.get("type") == "tool_use" and json.dumps(b.get("input")) not in seen:
                            seen.add(json.dumps(b.get("input")))
                            yield call(f.split("/")[-2], i, b["name"], b.get("input") or {})
                            i += 1
    elif kind == "traces":
        for f in sorted(glob.glob(d + "/*.json")):
            for part in json.load(open(f, encoding="utf-8")):
                s = part.get("text", "")
                h = re.search(r"Split: `(\w+)`\n- Rows: `(\d+)", s)
                if "Open-SWE-Traces" not in s or not h:
                    continue
                s, i = re.sub(r"\\([\\`*_{}\[\]()#+\-.!|<>~])", r"\1", s), 0  # undo the table's escapes
                for m in re.finditer(r'"function":\{"arguments":("(?:[^"\\]|\\.)*"),"name":"(\w+)"', s):
                    try:
                        yield call(f"{h[1]}:{h[2]}", i, m[2], json.loads(json.loads(m[1])))
                    except ValueError:
                        yield {"run": f"{h[1]}:{h[2]}", "i": i, "unread": True}
                    i += 1


if __name__ == "__main__":
    for x in main(*sys.argv[1:]):
        print(json.dumps(x))

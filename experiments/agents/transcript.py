"""Turns saved session events into one readable file per agent run.

transcript.py OUT_DIR ID=NAME... -- EVENT_FILE...

Keeps what the agent said, each tool call and what came back. Leaves out thinking, and the harness's
own notes, which aren't part of the run. Results over 6000 characters are cut, and say so.
Prints, per run: turns (model replies) and tool calls, both with the closing report counted."""
import json, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from mask import mask
cut = sys.argv.index("--")
out, names = sys.argv[1], dict(a.split("=") for a in sys.argv[2:cut])
seen, ev = set(), []
for f in sys.argv[cut + 1:]:
    t = open(f).read()
    d = json.loads(t)
    if isinstance(d, list):
        d = json.loads(d[0]["text"])
    for e in d["ccr"]["data"]:
        k = next((k for k in ("assistant", "user") if k in e), None)
        if not k:
            continue
        b = e[k].get("internal_anthropic_catchall", e[k])
        key = e[k].get("uuid") or json.dumps(b, sort_keys=True)
        if b.get("agent_id") in names and key not in seen:
            seen.add(key)
            ev.append((e["created_at"], b["agent_id"], k, b["message"]))
ev.sort(key=lambda x: x[0])
clean = lambda s: re.sub(r"<system-reminder>.*?</system-reminder>\n?", "", s, flags=re.S).rstrip()
text = lambda c: c if isinstance(c, str) else "\n".join(x.get("text", "") for x in c or [] if x.get("type") == "text")
for a, name in names.items():
    lines, turns, calls = [f"# Run {name}\n"], [], 0
    for at, who, k, m in ev:
        if who != a:
            continue
        c = m["content"] if isinstance(m["content"], list) else [{"type": "text", "text": m["content"]}]
        for x in c:
            if k == "assistant" and m["id"] not in turns:
                turns.append(m["id"])
                lines.append(f"## Turn {len(turns)} ({at[11:19]} UTC)\n")
            if x["type"] == "text" and clean(x["text"]):
                lines.append(("" if k == "assistant" else "**Given to the agent**\n\n") + clean(x["text"]) + "\n")
            elif x["type"] == "tool_use":
                calls += 1
                i = x["input"]
                lines.append(f"**{x['name']}**\n\n~~~\n{i.get('command') or json.dumps(i, indent=1, ensure_ascii=False)}\n~~~\n")
            elif x["type"] == "tool_result":
                r = clean(text(x.get("content")))
                r = r[:6000] + "\n[cut]" if len(r) > 6000 else r
                lines.append(f"Result:\n\n~~~\n{r}\n~~~\n")
    # Contributors' names and addresses in the data are public, but there's no need to repeat them.
    body = mask("\n".join(lines))
    open(f"{out}/{name}.md", "w").write(body)
    print(name, "turns", len(turns), "tool calls", calls)

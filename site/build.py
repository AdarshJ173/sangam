#!/usr/bin/env python3
"""Builds the website into site/dist from the pages here and the results in the repository.

    python3 site/build.py            # needs Python 3.9 or later and git, nothing else
    python3 -m http.server -d site/dist 8000
    python3 site/build.py --flat     # all pages in one folder, for a host that shows files as they are

A page is HTML with {{ expressions }} that see `f` (facts.py) and the functions below.
"""
import datetime, glob, hashlib, html, json, math, os, re, shutil, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import facts, tomarkdown
import paper as thesis

C = json.load(open(os.path.join(HERE, "config.json")))
FLAT = "--flat" in sys.argv
DIST = os.path.join(HERE, "dist-flat" if FLAT else "dist")
f = facts.load()
esc = html.escape


# ---- numbers ----

def sec(ms, digits=1):
    return f"{ms / 1000:.{digits}f} s"


def dur(ms):
    """A time as a person would say it."""
    if ms >= 1000:
        return f"{ms / 1000:.1f} s"
    return f"{ms:.0f} ms" if ms >= 9.95 else f"{ms:.1f} ms"


def times(x):
    return f"{x:.1f} times"


def about(x):
    """A rough number, for estimates."""
    return f"{round(x, -1):.0f}" if x >= 100 else f"{x:.0f}"


def span(a, b):
    """Two rough numbers as a range, or one if they are the same."""
    a, b = about(a), about(b)
    return a if a == b else f"{a} to {b}"


def versus(n):
    """Median seconds of the other two tools in a round, said once if they are the same."""
    d, p = (round(f.agents[n]["tools"][t]["median"]) for t in ("duckdb", "python"))
    return f"{d} with either DuckDB or Python" if d == p else f"{d} with DuckDB and {p} with Python"


def day(iso):
    d = datetime.date.fromisoformat(iso[:10])
    return f"{d.day} {d:%B} {d.year}"


def clock(iso):
    return datetime.datetime.fromisoformat(iso).astimezone(datetime.timezone.utc).strftime("%H:%M")


def mb(n):
    return f"{n / 1e6:.0f} MB"


# ---- links ----

ROOT = ""  # set for each page: the way back to the top


def url(p=""):
    if FLAT:
        return re.sub(r"/$", ".html", p) or "index.html"
    return ROOT + p or "./"


def src(p, words=None):
    """A link to a file in the repository, or its name alone while visitors couldn't open it."""
    name = words or p
    if not C["repository_is_public"]:
        return esc(name)
    kind = "tree" if os.path.isdir(facts.path(p)) else "blob"
    assert os.path.exists(facts.path(p)), p
    return f'<a href="{C["repository"]}/{kind}/main/{p}">{esc(name)}</a>'


def commit(h):
    return f'<a href="{C["repository"]}/commit/{h}"><code>{h}</code></a>' if C["repository_is_public"] else f"<code>{h}</code>"


# ---- code ----

WORDS = "flow for in if else elif lambda def import from let var fn struct return break continue while loop test assert reads writes mut and or not".split()
TOKEN = re.compile(r'''(?P<c>\#[^\n]*)|(?P<s>r\#".*?"\#|r?"(?:\\.|[^"\\])*")|(?P<m>\b(?:max|min)=|\+=|-=|\|=|&=|\.(?:push|append|add)\b)|(?P<n>\b\d[\d_.]*\b)|(?P<w>\b\w+\b)''', re.S)


def color(code):
    """Marks up a Sangam program. Merges get the colour of water: they are what the language is about."""
    out, at = [], 0
    for m in TOKEN.finditer(code):
        out.append(esc(code[at:m.start()], quote=False))
        at, t = m.end(), esc(m.group(), quote=False)
        k = m.lastgroup
        if k == "w":
            out.append(f"<b>{t}</b>" if t == "flow" else f"<i>{t}</i>" if t in WORDS else t)
        else:
            out.append(f'<span class="{k}">{t}</span>')
    return "".join(out) + esc(code[at:], quote=False)


def code(program, label="Sangam program"):
    return f'<pre class="code" tabindex="0" aria-label="{esc(label)}"><code>{color(program)}</code></pre>'


def output(t, label="What it prints"):
    return f'<pre class="out" tabindex="0" aria-label="{esc(label)}"><code>{esc(t, quote=False)}</code></pre>'


def markdown(t):
    """Enough Markdown for the language guide: paragraphs, lists and `code`."""
    def inline(s):
        parts = re.split(r"(`[^`]+`)", s)  # words that a pair of ** encloses may hold code, whose own stars stay as they are
        done = [f"<code>{esc(p[1:-1], quote=False)}</code>" if p.startswith("`") and len(p) > 1 else esc(p, quote=False).replace("**", "\x01") for p in parts]
        return re.sub("\x01(.+?)\x01", r"<strong>\1</strong>", "".join(done))
    out = []
    for block in re.split(r"\n\s*\n", t.strip()):
        if block.startswith("- "):
            items = re.split(r"\n- ", "\n" + block)[1:]
            out.append("<ul>" + "".join(f"<li>{inline(re.sub(chr(10) + r' +', ' ', i))}</li>" for i in items) + "</ul>")
        elif block.startswith("1. "):
            items = re.split(r"\n\d+\. ", "\n" + block)[1:]
            out.append("<ol>" + "".join(f"<li>{inline(re.sub(chr(10) + r' +', ' ', i))}</li>" for i in items) + "</ol>")
        elif block.startswith("```"):
            out.append(code(re.sub(r"^```\w*\n|\n```$", "", block)))
        else:
            out.append(f"<p>{inline(block.replace(chr(10), ' '))}</p>")
    return "\n".join(out)


# ---- the race ----

RACE_NAMES = {"sangam": "Sangam", "columns": "DuckDB in memory, only the needed columns", "open": "DuckDB in memory, all columns", "process": "DuckDB on disk, a new process each time",
              "columns_disk": "DuckDB kept open, needed columns, on disk", "open_disk": "DuckDB kept open, all columns, on disk", "raw": "DuckDB on the raw file, no load"}
RACE_FILES = {"crates": "936 MB of JSON", "covid": "98 MB of CSV"}


def runs_word(r):
    return "one run" if r["runs"] == 1 else f"median of {r['runs']} runs"


def nice(x):
    for s in (1, 1.5, 2, 3, 4, 5, 6, 8, 10):
        p = 10 ** math.floor(math.log10(x))
        if s * p >= x:
            return s * p


def drawn(d):
    return {k: v for k, v in d.items() if k in ("sangam", "columns", "open", "process")}


def race():
    sets = {**f.race, **{"hard_" + k: r for k, r in f.hard.items()}}
    data = {k: {"name": RACE_FILES[k.replace("hard_", "")], "tools": drawn(r["tools"]), "loads": r["loads"], "pace": drawn(r["pace"]), "meet": max(r["meet"].values()), "names": drawn(RACE_NAMES), "each": r["own"], "theirs": r["own_columns"], "questions": r["questions"]} for k, r in sets.items()}
    r = f.race["crates"]
    shown = drawn(r["tools"])
    top = nice(max(v[-1] for v in shown.values()) / 1000)
    n = r["n"]
    def line(k):
        v = r["tools"][k]
        pts = [(0, 0)] + ([(0, r["loads"][k] / 1000)] if r["loads"][k] else []) + [(i + 1, x / 1000) for i, x in enumerate(v)]
        return "M" + "L".join(f"{x / n * 100:.2f} {100 - y / top * 100:.2f}" for x, y in pts)
    ticks = "".join(f'<span class="y" style="bottom:{i * 25}%">{top * i / 4:g}{" s" if i == 4 else ""}</span>' for i in range(5))
    lines = "".join(f'<path class="{k}" d="{line(k)}"/>' for k in shown)
    places, low = {}, -99
    for k, v in sorted(shown.items(), key=lambda x: x[1][-1]):  # keeps the words of lines that end close together apart
        low = places[k] = max(low + 13, v[-1] / 1000 / top * 100)
    ends = "".join(f'<span class="end {k}" style="bottom:{places[k]:.2f}%"><b>{sec(v[-1])}</b> {RACE_NAMES[k]}</span>' for k, v in shown.items())
    rows = ""
    for file, x in sets.items():
        for i in sorted(j for j in {1, 2, 5, 10, 20, x["n"]} if j <= x["n"]):
            rows += f'<tr><th scope="row">{RACE_FILES[file.replace("hard_", "")]}{", harder" if "hard" in file else ""}</th><td>{i}</td>' + "".join(f"<td>{sec(x['tools'][k][i - 1], 2)}</td>" if k in x["tools"] else "<td></td>" for k in r["tools"]) + "</tr>"
    head = "".join(f'<th scope="col">{RACE_NAMES[k]}</th>' for k in r["tools"])
    return f'''<figure class="race" data-race>
<script type="application/json">{json.dumps(data, separators=(",", ":")).replace("</", "<" + chr(92) + "/")}</script>
<div class="controls" hidden>
<div class="choice" role="group" aria-label="{n} questions of one kind"><span>{n} of one kind</span><button type="button" aria-pressed="true" data-file="crates">936 MB of JSON</button><button type="button" aria-pressed="false" data-file="covid">98 MB of CSV</button></div>
<div class="choice" role="group" aria-label="{f.hard["crates"]["n"]} harder questions"><span>{f.hard["crates"]["n"]} harder ones</span><button type="button" aria-pressed="false" data-file="hard_crates">936 MB of JSON</button><button type="button" aria-pressed="false" data-file="hard_covid">98 MB of CSV</button></div>
<button type="button" class="far" aria-pressed="false" data-far>Go on past the last question</button>
</div>
<div class="plot" role="img" aria-label="Total time against the number of questions asked. After {n} questions: {'; '.join(f"{RACE_NAMES[k]} {sec(v[-1])}" for k, v in shown.items())}.">
<div class="grid">{ticks}</div>
<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">{lines}</svg>
<div class="ends">{ends}</div>
</div>
<div class="xaxis"><span>loading</span><span class="xname">questions asked</span><span class="xend">{n}</span></div>
<div class="ask" hidden><label><span>Question <output>{n}</output></span><input type="range" min="1" max="{n}" value="{n}"></label><div class="asked"></div></div>
<details class="table"><summary>The same as a table</summary><div class="scroll" tabindex="0" role="group" aria-label="Table"><table><thead><tr><th scope="col">File</th><th scope="col">Questions</th>{head}</tr></thead><tbody>{rows}</tbody></table></div></details>
</figure>'''


# ---- what the independent review disputes ----

R = json.load(open(os.path.join(HERE, "data/review.json")))


def issue(n, words):
    return f'<a href="{C["repository"]}/issues{"/" + str(n) if n else ""}">{esc(words)}</a>'


def from_disk():
    """The first run again, with the file read from disk: where most big files start."""
    out = []
    for k in facts.JOBS:
        d = f.bench[k]["disk"]
        if d:
            rest = {t: v for t, v in d.items() if t not in ("sangam", "ducktab")}
            b = min(rest, key=rest.get)
            name = next(x["name"] for x in f.bench[k]["rows"] if x["id"] == b)
            out.append(f'{facts.JOBS[k][0]}: Sangam {dur(d["sangam"])}, {name} {dur(rest[b])}')
    return '<p class="cond">In these runs the file was in memory already. With it dropped from memory and read from disk, the tools move closer. First run, Sangam and the fastest other tool: ' + "; ".join(out) + ".</p>"


STATUS = ("Sangam is a research project. Active development paused on 28 December 2026. For AI agents with big files it ended level with DuckDB and did not beat it. "
          "A last test against DuckDB was planned and not run.")


def status(lead=""):
    return f'<p class="status">{lead}{STATUS} Known problems are in {issue("", "the issues")}, so check an answer that matters with another tool.</p>'


def ending(file, n=0, series=None):
    """How the race stood after question n (the last), against DuckDB at its best, in words that hold whichever way it went."""
    r = (series or f.race)[file]
    x, y = (r["tools"][k][n - 1] for k in ("sangam", "columns"))
    ratio = max(x, y) / min(x, y)
    how = "level with it" if ratio < 1.05 else ("slightly " if ratio < 1.15 else "") + ("ahead" if x < y else "behind")
    return f"{how} ({sec(x, 2)} against {sec(y, 2)})"


def compared():
    """How Sangam did against DuckDB at its best. Other pages say it with this too."""
    a, b = (ending(k, 20) for k in ("crates", "covid"))
    return (f"DuckDB is at its best with its table in memory and only the needed columns loaded. After 20 questions Sangam was {a} on the JSON file and {b} on the CSV. "
            f"After all {f.race['crates']['n']} it was {ending('crates')} on the JSON file and {ending('covid')} on the CSV. "
            f"After {f.hard['crates']['n']} harder questions, with joins, distinct counts and percentiles, it was {ending('crates', series=f.hard)} on the JSON file and {ending('covid', series=f.hard)} on the CSV.")


def crossing():
    """Where DuckDB overtakes, as experiments/followups/README.md words it; our own estimate if it no longer does."""
    said = re.search(r"meet at about question (\d+) on the JSON file and (\d+) on the CSV.*?meet at about\s+(\d+) and (\d+)", facts.text("experiments/followups/README.md"), re.S)
    a, b, c, d = said.groups() if said else (about(f.race[k]["meet"][w]) for w in ("columns", "open") for k in ("crates", "covid"))
    guess = f" Beyond question {f.race['crates']['n']} these are estimates." if max(map(int, (a, b, c, d))) > f.race["crates"]["n"] else ""
    return f"In the row of {f.race['crates']['n']} DuckDB overtakes at about question {a} on the JSON file and {b} on the CSV, or at {c} and {d} if every column is loaded.{guess}"


# ---- single jobs ----

def log_scale(j):
    v = [x for r in j["rows"] for x in (r["low"], r["loop"], r["run"])]
    lo, hi = math.floor(math.log10(min(v)) * 2) / 2, math.ceil(math.log10(max(v)) * 4) / 4
    return lambda x: (math.log10(x) - lo) / (hi - lo) * 100, [10 ** e for e in range(math.ceil(lo), math.floor(hi) + 1)]


def job(k):
    j = f.bench[k]
    at, ticks = log_scale(j)
    rows = ""
    for r in sorted(j["rows"], key=lambda r: r["loop"]):
        a, b = at(r["run"]), at(r["loop"])
        note = f' <small>load of {dur(r["load"])} not counted</small>' if r["load"] else ""
        rows += (f'<li class="{"me" if r["id"] == "sangam" else ""}{" apart" if r["load"] else ""}" data-loop="{r["loop"]:.3f}" data-run="{r["run"]:.3f}">'
                 f'<span class="who">{esc(r["name"])}{note}</span><span class="track"><i class="bar" style="left:{min(a, b):.2f}%;width:{abs(b - a):.2f}%"></i>'
                 f'<i class="run" style="left:{a:.2f}%"></i><i class="loop" style="left:{b:.2f}%"></i></span>'
                 f'<span class="v loop">{dur(r["loop"])}</span><span class="v run">{dur(r["run"])}</span></li>')
    axis = "".join(f'<span style="left:{at(t):.2f}%">{dur(t).replace(".0", "")}</span>' for t in ticks)
    lines = "".join(f'<i style="left:{at(t):.2f}%"></i>' for t in ticks)
    size, question, data = facts.JOBS[k]
    return f'''<figure class="job" id="{k}" data-job>
<figcaption><h3>{esc(question)}</h3><p>{esc(size)}, {esc(data)}.</p></figcaption>
<div class="jobhead"><span class="who"></span><span class="track axis">{axis}</span><button type="button" class="v" data-sort="loop" aria-pressed="true"><i class="loop"></i>after edit</button><button type="button" class="v" data-sort="run" aria-pressed="false"><i class="run"></i>first run</button></div>
<ol class="rows"><li class="lines" aria-hidden="true"><span class="who"></span><span class="track">{lines}</span></li>{rows}</ol>
</figure>'''


def standing():
    rows = ""
    for k, j in f.bench.items():
        cells = ""
        for what in ("loop", "run"):
            x = j[what]
            said = f'Level</b> with {esc(x["rival"])}, {dur(x["me"])} against {dur(x["other"])}' if x["how"] == "level" else f'{"Wins" if x["how"] == "win" else "Loses"}</b> {x["times"]:.1f}× {"faster" if x["how"] == "win" else "slower"} than {esc(x["rival"])}'
            if what == "loop":  # which run this is, and how the same two did when neither had anything kept
                a, b = x["first"]
                same = f"{dur(a)} against {dur(b)}"
                said += (f'.<small>{"" if x["how"] == "level" else dur(x["me"]) + " against " + dur(x["other"]) + ". "}'
                         f'First run: {same if x["how"] == "level" else f"{max(a, b) / min(a, b):.1f}× {"faster" if a < b else "slower"}, {same}"}.</small>')
            cells += f'<td class="{x["how"]}"><b>{said}</td>'
        rows += f'<tr><th scope="row"><a href="{url("benchmarks/")}#{k}">{esc(facts.JOBS[k][1])}</a> <small>{esc(facts.JOBS[k][0])}</small></th>{cells}</tr>'
    return f'<table class="standing"><thead><tr><th scope="col">Job</th><th scope="col">After an edit, with what the first run kept</th><th scope="col">First run, nothing kept, building left out</th></tr></thead><tbody>{rows}</tbody></table>'


def first_and_edit():
    """Against the best other tool after an edit: both runs of each job that has a clear winner."""
    out = []
    for k, j in f.bench.items():
        x = j["loop"]
        if x["how"] != "level":
            a, b = x["first"]
            out.append(f'{facts.JOBS[k][0].split(",")[0].removeprefix("A ")}, Sangam and {x["rival"]}: first run {dur(a)} against {dur(b)}, after an edit {dur(x["me"])} against {dur(x["other"])}')
    return "; ".join(out) + "."


def jobs_table():
    """The numbers of all four charts."""
    rows = "".join(f'<tr><th scope="row">{esc(facts.JOBS[k][1])}</th><td>{esc(r["name"])}</td><td>{dur(r["loop"])}</td><td>{dur(r["run"])}</td><td>{dur(r["build"]) if r["build"] else "none"}</td><td>{dur(r["load"]) if r["load"] else "none"}</td><td>{r["runs"]}</td></tr>'
                   for k, j in f.bench.items() for r in sorted(j["rows"], key=lambda r: r["loop"]))
    return f'<details class="table wide"><summary>All four as one table</summary><div class="scroll" tabindex="0" role="group" aria-label="Table"><table><thead><tr><th scope="col">Job</th><th scope="col">Tool</th><th scope="col">Answer after an edit</th><th scope="col">First run, build left out</th><th scope="col">Build</th><th scope="col">Load, not counted</th><th scope="col">Runs</th></tr></thead><tbody>{rows}</tbody></table></div></details>'


def runs_table(groups):
    """Every agent's seconds: the dots of a strip as a table."""
    rows = ""
    for title, n, sets in groups:
        for t in TOOLS:
            if t in f.agents[n]["tools"]:
                v = sorted(s for s, k in f.agents[n]["tools"][t]["seconds"] if k in sets)
                rows += f'<tr><th scope="row">{esc(title)}</th><td>{TOOLS[t]}</td><td>{facts.statistics.median(v):.0f} s</td><td>{", ".join(f"{x:.0f}" for x in v)}</td></tr>'
    return f'<details class="table wide"><summary>Every run, as a table</summary><div class="scroll" tabindex="0" role="group" aria-label="Table"><table><thead><tr><th scope="col">Test</th><th scope="col">Tool</th><th scope="col">Median</th><th scope="col">Each run, in seconds</th></tr></thead><tbody>{rows}</tbody></table></div></details>'


def crowd():
    """Bars for the most processes at once, and a table of all."""
    bars, rows, sizes = "", "", sorted({n for s in f.swarms.values() for t in s["tools"].values() for n in t})
    for k, s in f.swarms.items():
        m = s["most"]
        done = sorted(((t[m]["s"], name) for name, t in s["tools"].items() if m in t))
        bars += f'<div class="set"><h3>{esc(facts.SWARMS[k])}</h3><ol>' + "".join(f'<li class="{"me" if name == "Sangam" else ""}"><span class="who">{esc(name)}</span><span class="track"><em style="width:{x / done[-1][0] * 100:.2f}%"></em></span><span class="v">{dur(x * 1000)}</span></li>' for x, name in done) + "</ol></div>"
        for name, t in sorted(s["tools"].items(), key=lambda x: x[1][max(x[1])]["s"] / max(x[1])):
            rows += f'<tr><th scope="row">{esc(name)}</th><td>{"98 MB CSV" if k == "table" else "Linux source"}</td>' + "".join(f"<td>{dur(t[n]['s'] * 1000) if n in t else 'not run'}</td>" for n in sizes) + "</tr>"
    head = "".join(f'<th scope="col">{n} at once</th>' for n in sizes)
    return f'<figure class="strip crowd">{bars}</figure><details class="table wide"><summary>From {sizes[0]} to {sizes[-1]} at once, as a table</summary><div class="scroll" tabindex="0" role="group" aria-label="Table"><table><thead><tr><th scope="col">Tool</th><th scope="col">Data</th>{head}</tr></thead><tbody>{rows}</tbody></table></div></details>'


def against(k, tool, what):
    """How another tool did against Sangam on one job, in words that hold whichever way it went."""
    rows = {r["id"]: r for r in f.bench[k]["rows"]}
    a, b = rows[tool][what], rows["sangam"][what]
    return "as fast" if max(a, b) / min(a, b) < 1.1 else f"{b / a:.1f} times as fast" if a < b else f"{a / b:.1f} times slower"


def tally(what):
    """In how many of the jobs Sangam came first, level or behind."""
    n = [sum(j[what]["how"] == h for j in f.bench.values()) for h in ("win", "level", "loss")]
    said = [t.format(x) for x, t in zip(n, ("first in {}", "level with the fastest in {}", "behind in {}")) if x]
    return ", ".join(said[:-1]) + " and " + said[-1] if len(said) > 1 else said[0]


def twins():
    return len(glob.glob(facts.path("tests/twins/*.py")))


def rivals():
    """How many different tools, with each tool's variants counted once."""
    return len({re.split(r",| from ", r["name"])[0] for j in f.bench.values() for r in j["rows"] if r["id"] != "sangam"})


# ---- agents ----

TOOLS = {"sangam": "Sangam", "duckdb": "DuckDB", "python": "Python"}


def strip(groups, top):
    """Every run as a dot. groups: (title, round, sets of tasks)."""
    out = ""
    for title, n, sets in groups:
        rows = ""
        for t in TOOLS:
            if t not in f.agents[n]["tools"]:
                continue
            v = sorted(s for s, k in f.agents[n]["tools"][t]["seconds"] if k in sets)
            m = facts.statistics.median(v)
            dots = "".join(f'<i style="left:{x / top * 100:.2f}%" title="{x:.0f} s"></i>' for x in v)
            rows += f'<li class="{"me" if t == "sangam" else ""}"><span class="who">{TOOLS[t]}</span><span class="track"><b style="left:{m / top * 100:.2f}%"></b>{dots}</span><span class="v">{m:.0f} s</span></li>'
        out += f'<div class="set"><h3>{esc(title)}</h3><ol>{rows}</ol></div>'
    step = 60 if top > 120 else 30
    axis = "".join(f'<span style="left:{x / top * 100:.2f}%">{x}{" s" if x == 0 else ""}</span>' for x in range(0, int(top) + 1, step))
    return f'<figure class="strip">{out}<div class="set foot"><ol><li><span class="who"></span><span class="track axis">{axis}</span><span class="v">median</span></li></ol></div></figure>'


def secs(n, sets, tool, how=facts.statistics.median):
    """Seconds of a run in round n, over the runs on these sets of data."""
    return f"{how(s for s, k in f.agents[n]['tools'][tool]['seconds'] if k in sets):.0f}"


mean = facts.statistics.mean


def rounds_table():
    rows = ""
    for n, a in f.agents.items():
        for t in TOOLS:
            if t in a["tools"]:
                x = a["tools"][t]
                rows += f'<tr><th scope="row">{n}</th><td>{esc(a["what"])}</td><td>{TOOLS[t]}</td><td>{x["right"]} of {x["of"]}</td><td>{x["median"]:.0f} s</td><td>{x["failed"]} of {x["programs"]}</td><td>{len(x["seconds"])}</td></tr>'
    return f'<div class="scroll" tabindex="0" role="group" aria-label="Table"><table><thead><tr><th scope="col">Round</th><th scope="col">Data</th><th scope="col">Tool</th><th scope="col">Right answers</th><th scope="col">Median time</th><th scope="col">Failed program runs</th><th scope="col">Agents</th></tr></thead><tbody>{rows}</tbody></table></div>'


# ---- the rule ----

def rule():
    out = ""
    for r in f.compiler["rule"]:
        first = r["says"].splitlines()[0]
        said = output(r["says"], "The compiler's answer") if not r["ok"] else f'<p>Accepted. On the guide\'s small sample file it prints:</p>{output(r["says"])}'
        out += f'<details name="rule" class="{"yes" if r["ok"] else "no"}"{" open" if r["id"] == "assign" else ""}><summary><code>{color(r["line"])}</code><span>{"merges" if r["ok"] else "refused"}</span></summary>{said}</details>'
    return out


# ---- the story ----

def steps():
    """The story's steps, each with a name of its own to link to. Two steps can share a commit."""
    seen = {}
    for e in json.load(open(os.path.join(HERE, "pages/story.json"))):
        n = seen[e["commit"]] = seen.get(e["commit"], 0) + 1
        yield {**e, "id": f"c-{e['commit']}" + (f"-{n}" if n > 1 else "")}


def story():
    out = ""
    for e in steps():
        c = f.commits.get(e["commit"])
        if not c:
            sys.exit(f"story.json: no commit {e['commit']}")
        out += f'''<li class="{e["kind"]}" id="{e["id"]}"><p class="when"><time datetime="{c["when"]}">{clock(c["when"])}</time> {commit(e["commit"])}</p><h3>{esc(e["title"])}</h3><p>{fill(e["text"])}</p></li>'''
    return out


def tries_table():
    rows = "".join(f'<tr class="{"" if t["kept"] else "loss"}"><th scope="row">{esc(t["job"])}</th><td>{markdown(t["try"])[3:-4]}</td><td>{esc(t["before"])}</td><td>{esc(t["after"])}</td><td>{"kept" if t["kept"] else "dropped"}</td></tr>' for t in f.tries)
    return f'<div class="scroll" tabindex="0" role="group" aria-label="Table"><table class="tries"><thead><tr><th scope="col">Job</th><th scope="col">What we tried</th><th scope="col">Before</th><th scope="col">After</th><th scope="col">Outcome</th></tr></thead><tbody>{rows}</tbody></table></div>'


# ---- the language ----

def guide_file():
    """The guide that agents get. The short one takes the place of the long one when it is ready."""
    return next(p for p in ("skill/sangam/SKILL.md", "skill/short/SKILL.md") if "\n## Small differences from Python\n" in facts.text(p))


def differences():
    return markdown(re.search(r"\n(1\. .*?)\n\n", facts.text(guide_file()), re.S).group(1))


def guide(start, end):
    t = facts.text(guide_file())
    a = t.index(f"\n## {start}\n") + len(start) + 5
    b = t.index(f"\n## {end}\n") if end else len(t)
    return markdown(t[a:b])


def example(name, title):
    p = facts.text(f"skill/sangam/examples/{name}.sgm").rstrip()
    o = facts.path(f"skill/sangam/examples/{name}.out")
    m = re.match(r"(?:(?:#|//)[^\n]*\n)*", p)  # the comment at the top is the description
    first, rest = " ".join(l.lstrip("#/ ") for l in m.group().splitlines()), p[m.end():]
    said = output(re.sub(r"\nexit 0$", "", open(o).read().rstrip())) if os.path.exists(o) else ""
    return f'<section class="example" id="{name.replace("_", "-")}"><div><h3>{esc(title)}</h3>{markdown(first)}</div><div>{code(rest)}{said}</div></section>'


# ---- pages for one use each ----

def took(k, tool, what="run"):
    """How long a tool took for a job, reading the raw file."""
    return dur(next(r[what] for r in f.bench[k]["rows"] if r["id"] == tool))


def shell(line):
    return f'<pre class="code" data-lang="sh" tabindex="0" aria-label="Command"><code>{esc(line, quote=False)}</code></pre>'


def use(name, title, words):
    """One of site/programs with what it printed; capture.py ran it."""
    e = f.examples["programs"][name]
    program = facts.text(f"site/programs/{name}.sgm").rstrip()
    if e["program"] != program:
        sys.exit(f"site/programs/{name}.sgm changed: run site/capture.py")
    return f'<section class="example" id="{name}"><div><h3>{esc(title)}</h3><p>{words}</p></div><div>{code(program)}{output(e["output"])}</div></section>'


def rival(k, file, title, note=""):
    """A program of the benchmark, as it was timed."""
    p = f"bench/jobs/{k}/{file}"
    t = re.sub(r"^import sys\nsys\.path\.pop\(0\)\n", "import sys\n", facts.text(p).rstrip())
    lang = {"sgm": "sangam", "sh": "sh", "py": "python"}[file.split(".")[-1]]
    pre = code(t) if lang == "sangam" else f'<pre class="code" data-lang="{lang}" tabindex="0" aria-label="{esc(title)}"><code>{esc(t, quote=False)}</code></pre>'
    more = f"<p>{esc(note)}</p>" if note else ""
    return f'<section class="example"><div><h3>{esc(title)}</h3>{more}<p>{src(p, "As it was timed")}</p></div><div>{pre}</div></section>'


def job_table(k):
    says = lambda r: "the second column starts from what the first run kept" if r["id"] == "sangam" else f"a load of {dur(r['load'])} not counted" if r["load"] else f"a build of {dur(r['build'])} in the second column" if r["build"] else ""
    rows = "".join(f'<tr class="{"me" if r["id"] == "sangam" else ""}"><th scope="row">{esc(r["name"])}</th><td>{dur(r["run"])}</td><td>{dur(r["loop"])}</td><td>{says(r)}</td></tr>' for r in sorted(f.bench[k]["rows"], key=lambda r: r["run"]))
    return f'<div class="scroll" tabindex="0" role="group" aria-label="Table"><table class="times"><thead><tr><th scope="col">Tool</th><th scope="col">First run</th><th scope="col">Answer after an edit</th><th scope="col">Note</th></tr></thead><tbody>{rows}</tbody></table></div>'


def phrasebook():
    """Every question of the long tests in both languages."""
    out, kind = "", {0: ("of one kind", f.race), 1: ("harder questions", f.hard)}
    for i, sql in enumerate(f.sql):
        words, series = kind[i]
        for k in ("crates", "covid"):
            r = series[k]
            rows = ""
            for j, ((name, q), program) in enumerate(zip(sql[k], r["questions"])):
                program = re.sub(r"^# .*\n", "", program) if name else program
                rows += (f'<li class="pair"><h3>{esc(name[0].upper() + name[1:]) if name else f"Question {j + 1}"}</h3>{code(program)}'
                         f'<pre class="code" data-lang="sql" tabindex="0" aria-label="The same in SQL"><code>{esc(q, quote=False)}</code></pre>'
                         f'<p class="cond">Sangam <b>{dur(r["own"][j])}</b>, DuckDB <b>{dur(r["own_columns"][j])}</b></p></li>')
            out += f'<section class="pairs" aria-labelledby="{"harder-" if i else ""}{k}"><div class="head"><h2 id="{"harder-" if i else ""}{k}">{RACE_FILES[k]}: {len(sql[k])} {words}</h2></div><ol>{rows}</ol></section>'
    return out


def uses(but=""):
    """Links to the pages for one use each."""
    return "".join(f'<li><a href="{url(n + "/")}">{esc(METAS[n][0]["short"])}</a></li>' for n in C["uses"] if n != but)


def more(name):
    return f'<section class="further" aria-labelledby="more"><h2 id="more">More</h2><ul>{uses(name)}<li><a href="{url("language/")}">The language on one page</a></li><li><a href="{url()}#try-it">Install it</a></li></ul></section>'


# ---- the paper as a page ----

PAPER = thesis.Paper()
# Where the numbers of a figure stand as a table.
BEHIND = {"followups": "questions-in-a-row", "harder": "questions-in-a-row", "jobs": "four-jobs", "many": "many-programs-at-once", "ledger": "every-try-at-more-speed", "agents": "coding-agents"}


def paper_body():
    def figure(m):
        n, name = int(m.group(1)), m.group(2)
        out = ""
        if n in FIGURES:
            file, w, h = FIGURES[n]
            out = f'<img src="{url("img/paper/" + file)}" width="{w * 2}" height="{h * 2}" alt="Figure {n} of the paper, described below it" loading="lazy">'
            if n in PAPER.wide:
                out = f'<div class="pic" tabindex="0" role="group" aria-label="Figure {n}">{out}</div>'
        if name == "timeline":
            out += "<ol class=\"events\">" + "".join(f"<li>{PAPER.words(a)} {commit(h)}</li>" for a, h in re.findall(r"\\evkey\{\d+\}\{(.*?)\}\{(\w+)\}", facts.text("paper/gen/events.tex"))) + "</ol>"
        if name in BEHIND:
            out += f'<p class="cond"><a href="{url("benchmarks/")}#{BEHIND[name]}">The numbers as a table</a></p>'
        if name == "wait":
            out += f'<p class="cond">{src("experiments/agent-time/RESULTS.md", "The numbers as a table")}</p>'
        return out
    return re.sub(r"\{\{figure (\d+) (\w+)\}\}", figure, PAPER.body)


# ---- questions and answers ----

def faq():
    return [(q["q"], fill(q["a"])) for q in json.load(open(os.path.join(HERE, "pages/questions.json")))]


def answers(only=None):
    qs = faq()
    picked = [qs[i] for i in only] if only else qs
    slug = lambda q: re.sub(r"[^a-z0-9]+", "-", q.lower()).strip("-")
    return "".join(f'<section class="qa" id="{slug(q)}"><h3>{esc(q)}</h3><div>{a}</div></section>' for q, a in picked)


# ---- pages ----

def canonical(name, address):
    if name == "404":
        return '<meta name="robots" content="noindex">'
    return (f'<link rel="canonical" href="{address}">\n<meta name="robots" content="index, follow, max-snippet:-1, max-image-preview:large">\n'
            f'<link rel="alternate" type="text/markdown" href="{address}index.html.md" title="This page as Markdown">')


def picture(name):
    """The image that a shared link shows: the page's own, if it has one."""
    return f"img/social/{name}.jpg" if os.path.exists(os.path.join(HERE, f"static/img/social/{name}.jpg")) else "img/social.png"


def changed(name):
    """When this page's words or the results that it shows last changed."""
    return facts.changed(f"site/pages/{name}.html", *C["sources"].get(name, []))


def fill(t, **more):
    env = dict(globals(), **more)
    def one(m):
        v = eval(m.group(1), env)
        return str(v)
    return re.sub(r"\{\{(.+?)\}\}", one, t, flags=re.S)


def anchored(h):
    """Gives every heading a name to link to, and the link itself."""
    seen = set(re.findall(r'\bid="([^"]+)"', h))
    def one(m):
        level, attrs, words = m.groups()
        if 'class="unseen"' in attrs:
            return m.group()
        name = re.search(r'\bid="([^"]+)"', attrs)
        if name:
            name = name.group(1)
        else:
            base = re.sub(r"[^a-z]+", "-", html.unescape(re.sub(r"<[^>]+>", "", words)).lower().replace("'", "").replace("’", "")).strip("-") or "part"
            before = [x for x in re.findall(r'<section class="(?:qa|example)" id="([^"]+)">', h[:m.start()])][-1:]
            if before and h.rindex(f'id="{before[0]}"', 0, m.start()) > h.rfind("</section>", 0, m.start()):
                name = before[0]  # its section has the name already
            else:
                name, i = base, 2
                while name in seen:
                    name, i = f"{base}-{i}", i + 1
                seen.add(name)
                attrs += f' id="{name}"'
        return f'<h{level}{attrs}>{words}<a class="anchor" href="#{name}" aria-label="Link to this part">#</a></h{level}>'
    return re.sub(r"<h([23])((?: [^>]*)?)>(.*?)</h\1>", one, h, flags=re.S)


def structured(page, meta, address, when):
    person = {"@type": "Person", "@id": C["site"] + "#author", "name": C["author"], "url": C["author_page"], "sameAs": [C["author_page"]]}
    site = {"@type": "WebSite", "@id": C["site"] + "#site", "url": C["site"], "name": "Sangam", "inLanguage": "en", "author": {"@id": person["@id"]}}
    code_ = {"@type": ["SoftwareSourceCode", "SoftwareApplication"], "applicationCategory": "DeveloperApplication", "operatingSystem": "Linux on x86-64", "isAccessibleForFree": True, "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}, "keywords": "query JSON, query CSV, log analysis, big files, programming language, coding agents, DuckDB alternative for raw files", "@id": C["site"] + "#sangam", "name": "Sangam", "alternateName": ["संगम", "సంగమం"], "description": C["description"], "url": C["site"], "license": C["repository"] + "/blob/main/LICENSE", "programmingLanguage": "Rust", "runtimePlatform": "Linux on x86-64", "author": {"@id": person["@id"]}, "dateCreated": f.started, "dateModified": f.updated}
    if C["repository_is_public"]:
        code_["codeRepository"] = C["repository"]
    graph = [person, site, code_]
    here = {"@type": "TechArticle" if page != "index" else "WebPage", "@id": address, "url": address, "headline" if page != "index" else "name": meta["title"], "description": meta["description"], "isPartOf": {"@id": site["@id"]}, "about": {"@id": code_["@id"]}, "author": {"@id": person["@id"]}, "datePublished": f.started, "dateModified": when, "image": C["site"] + picture(page), "inLanguage": "en", "encoding": {"@type": "MediaObject", "encodingFormat": "text/markdown", "contentUrl": address + "index.html.md"}}
    graph.append(here)
    if page != "index":
        graph.append({"@type": "BreadcrumbList", "itemListElement": [{"@type": "ListItem", "position": 1, "name": "Sangam", "item": C["site"]}, {"@type": "ListItem", "position": 2, "name": meta.get("nav") or meta["short"], "item": address}]})
    if page == "questions":
        here["@type"] = "FAQPage"
        here["name"] = here.pop("headline")
        here["mainEntity"] = [{"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", a))).strip()}} for q, a in faq()]
    if page == "paper":
        here.update({"@type": "ScholarlyArticle", "abstract": html.unescape(re.sub("<[^>]+>", "", PAPER.abstract)), "keywords": PAPER.keywords, "creativeWorkStatus": "Draft, not submitted", "associatedMedia": {"@type": "MediaObject", "encodingFormat": "application/pdf", "contentUrl": C["site"] + "sangam-paper.pdf"}})
    if page == "benchmarks":
        graph.append({"@type": "Dataset", "name": "Sangam benchmark results", "description": "Timings of Sangam and other tools on public data files, and of coding agents given different tools, with every loss included.", "url": address, "creator": {"@id": person["@id"]}, "dateModified": f.updated, "distribution": [{"@type": "DataDownload", "encodingFormat": "application/json", "contentUrl": C["site"] + "data/results.json"}]})
    return json.dumps({"@context": "https://schema.org", "@graph": graph}, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/")


def feed():
    """The story as an Atom feed, newest first."""
    out = ""
    for e in reversed(list(steps())):
        when = f.commits[e["commit"]]["when"]
        link = f'{C["site"]}story/#{e["id"]}'
        out += f'<entry><title>{esc(e["title"])}</title><id>{link}</id><link href="{link}"/><updated>{when}</updated><summary>{esc(html.unescape(re.sub(r"<[^>]+>", "", fill(e["text"]))))}</summary></entry>\n'
    return f'<?xml version="1.0" encoding="utf-8"?>\n<feed xmlns="http://www.w3.org/2005/Atom"><title>The story of Sangam</title><id>{C["site"]}story/</id><link href="{C["site"]}story/"/><link rel="self" href="{C["site"]}feed.xml"/><updated>{changed("story")}</updated><author><name>{esc(C["author"])}</name></author>\n{out}</feed>\n'


def paper():
    p = sorted(glob.glob(facts.path("paper/*.pdf")))
    return p[0] if p else None


def main():
    global ROOT, METAS, FIGURES
    shutil.rmtree(DIST, ignore_errors=True)
    shutil.copytree(os.path.join(HERE, "static"), DIST)
    if paper():
        shutil.copy(paper(), os.path.join(DIST, "sangam-paper.pdf"))
    FIGURES = thesis.cut_figures(paper(), os.path.join(DIST, "img/paper"), PAPER.wide) if paper() else {}
    css, js = (open(os.path.join(HERE, "static", p), "rb").read() for p in ("site.css", "js/site.js"))
    stamp = hashlib.sha256(css + js + open(os.path.join(HERE, "static/js/river.js"), "rb").read()).hexdigest()[:8]
    layout = open(os.path.join(HERE, "pages/layout.html"), encoding="utf-8").read()
    pages, texts = [], []
    metas = {}
    for name in C["pages"]:
        raw = open(os.path.join(HERE, f"pages/{name}.html"), encoding="utf-8").read()
        head, body = raw.split("\n---\n", 1)
        metas[name] = (dict(l.split(": ", 1) for l in head.splitlines()), body)
    METAS = metas
    for name, (meta, body) in metas.items():
        ROOT = "" if name == "index" else "../" if name != "404" else C["base"]
        where = "" if name == "index" else f"{name}/"
        meta = {k: fill(v) for k, v in meta.items()}
        address = C["site"] + where
        current = ' aria-current="page"'
        nav = "".join(f'<a href="{url(n + "/")}"{current if n == name else ''}>{esc(m["nav"])}</a>' for n, (m, _) in metas.items() if m.get("nav") and n != "index")
        inner = anchored(fill(body))
        when = changed(name) if name != "404" else ""
        page = fill(layout, name=name, meta=meta, address=address, nav=nav, body=inner, stamp=stamp, when=when, image=C["site"] + picture(name), data=structured(name, meta, address, when) if name != "404" else "")
        target = os.path.join(DIST, f"{name}.html" if FLAT or name == "404" else where + "index.html")
        os.makedirs(os.path.dirname(target), exist_ok=True)
        open(target, "w", encoding="utf-8").write(page)
        if name != "404":
            pages.append((name, meta, address, when))
            text = tomarkdown.convert(inner, address)
            texts.append(f"<!-- Page: {address} -->\n\n{text}")
            if not FLAT:
                open(target + ".md", "w", encoding="utf-8").write(f"---\ntitle: {json.dumps(meta['title'], ensure_ascii=False)}\ndescription: {json.dumps(meta['description'], ensure_ascii=False)}\nurl: {address}\nupdated: {when[:10]}\nauthor: {C['author']}\n---\n\n{text}")
    ROOT = ""
    write = lambda p, t: (os.makedirs(os.path.dirname(os.path.join(DIST, p)), exist_ok=True), open(os.path.join(DIST, p), "w", encoding="utf-8").write(t))
    write("sitemap.xml", '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' + "".join(f"<url><loc>{a}</loc><lastmod>{w}</lastmod></url>\n" for _, _, a, w in pages) + (f"<url><loc>{C['site']}sangam-paper.pdf</loc><lastmod>{facts.changed('paper/sangam.pdf')}</lastmod></url>\n" if paper() else "") + "</urlset>\n")
    write("robots.txt", f"# Everything here may be read by anyone, AI crawlers included. On github.io crawlers only look for robots.txt at the root of\n# the host, which has none, and that means the same. This file counts once the site has a domain of its own.\nUser-agent: *\nAllow: /\n\nSitemap: {C['site']}sitemap.xml\n")
    write("llms.txt", fill(open(os.path.join(HERE, "pages/llms.txt"), encoding="utf-8").read(), pages=pages))
    write("llms-full.txt", f"# Sangam, the whole website\n\n> {C['description']}\n\nAll {len(pages)} pages in one file, written on {day(f.updated)} from commit {f.head}. Short version: {C['site']}llms.txt\n\n\n" + "\n\n".join(texts))
    write("feed.xml", feed())
    write("data/results.json", json.dumps({"updated": f.updated, "commit": f.head, "machine": f"{f.bench['crates']['cores']} cores, {f.bench['crates']['cpu']}", "race": {k: {x: y for x, y in r.items() if x != "questions"} for k, r in f.race.items()}, "harder": {k: {x: y for x, y in r.items() if x != "questions"} for k, r in f.hard.items()}, "at_once": f.swarms, "jobs": {k: {"rows": j["rows"], "when": j["when"], "compiler": j["compiler"]} for k, j in f.bench.items()}, "agents": f.agents}, indent=1))
    write(".nojekyll", "")
    size = sum(os.path.getsize(os.path.join(d, x)) for d, _, fs in os.walk(DIST) for x in fs)
    print(f"{len(pages)} pages, {size / 1024:.0f} KB, from commit {f.head}")


if __name__ == "__main__":
    main()

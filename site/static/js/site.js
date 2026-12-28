import { confluence, delta, BANDS } from "./river.js";

const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
const $ = (s, e = document) => e.querySelector(s), $$ = (s, e = document) => [...e.querySelectorAll(s)];

addEventListener("scroll", () => document.documentElement.classList.toggle("scrolled", scrollY > 40), { passive: true });
$("#menu")?.addEventListener("keydown", (e) => { if (e.key === "Enter") e.target.click(); });

// A canvas that keeps its size and sharpness, and draws only while it can be seen.
function surface(canvas, draw, { fps = 60 } = {}) {
  const c = canvas.getContext("2d");
  let seen = false, last = 0, w = 0, h = 0, going = true;
  const size = () => {
    const r = canvas.getBoundingClientRect(), d = Math.min(2, devicePixelRatio || 1);
    if (r.width === w && r.height === h) return;
    w = r.width; h = r.height; canvas.width = Math.round(w * d); canvas.height = Math.round(h * d);
    c.setTransform(d, 0, 0, d, 0, 0);
    draw(c, w, h, performance.now(), true);
  };
  const frame = (t) => {
    if (!seen || !going) return;
    if (t - last > 1000 / fps - 3) { last = t; if (draw(c, w, h, t, false) === false) { going = false; return; } }
    requestAnimationFrame(frame);
  };
  new ResizeObserver(size).observe(canvas);
  new IntersectionObserver(([e]) => { const was = seen; seen = e.isIntersecting; if (seen && !was) requestAnimationFrame(frame); }).observe(canvas);
  return { wake() { if (!going) { going = true; if (seen) requestAnimationFrame(frame); } } };
}

// ---- the river maps ----
function river(canvas, plate, view, seconds) {
  const still = document.createElement("canvas"), s = still.getContext("2d");
  let start = 0, drawn = 0;
  surface(canvas, (c, w, h, now, resized) => {
    const { x, y, k } = view(w, h), d = canvas.width / w;
    if (!start) start = now;
    const g = calm ? 1 : 1 - Math.pow(1 - Math.min(1, (now - start) / (seconds * 1000)), 2.4);
    if (resized) { still.width = canvas.width; still.height = canvas.height; drawn = 0; }
    s.setTransform(d * k, 0, 0, d * k, x * d, y * d);
    while (drawn < plate.bands && drawn / plate.bands <= g) plate.band(s, 0, drawn++);
    c.clearRect(0, 0, w, h);
    c.drawImage(still, 0, 0, w, h);
    c.save(); c.translate(x, y); c.scale(k, k);
    plate.water(c, 0, g, calm ? 0 : (now - start) / 26);
    c.restore();
    if (g > 0.75) canvas.parentElement.classList.add("drawn");
    return !calm;
  }, { fps: 36 });
}

const PLACES = { "l-json": [856, 158, 0], "l-csv": [1452, 212, -38], "l-logs": [1480, 318, -20], "l-tree": [1190, 722, 0], "l-answer": [520, 1012, 0] };
const hero = $("canvas[data-river=confluence]");
if (hero) {
  const view = (w, h) => {
    const narrow = w < 861;
    const k = narrow ? w / 900 : Math.max(w / 1600, h / 1060);
    return { k, x: narrow ? -640 * k : w - 1600 * k, y: narrow ? 0 : Math.min(0, (h - 1180 * k) * 0.3) };
  };
  const place = () => {
    const r = hero.getBoundingClientRect(), v = view(r.width, r.height);
    for (const [k, [x, y, a]] of Object.entries(PLACES)) {
      const e = $("." + k), px = v.x + x * v.k;
      e.style.cssText = `left:${px}px;top:${v.y + y * v.k}px;transform:rotate(${a}deg)`;
      e.hidden = px < 4 || px > r.width - 40;
    }
  };
  river(hero, confluence(), view, 4.2);
  new ResizeObserver(place).observe(hero);
}
const foot = $("canvas[data-river=delta]");
if (foot) river(foot, delta(), (w, h) => { const k = Math.max(w / 1600, h / 360); return { k, x: (w - 1600 * k) / 2, y: (h - 360 * k) / 2 }; }, 3);

// ---- the race ----
const seconds = (ms, d = 1) => (ms / 1000).toFixed(d) + " s";
const nice = (x) => { const p = 10 ** Math.floor(Math.log10(x)); return [1, 1.5, 2, 3, 4, 5, 6, 8, 10].map((s) => s * p).find((s) => s >= x); };
const short = (ms) => (ms >= 1000 ? seconds(ms) : Math.round(ms) + " ms");

for (const fig of $$("[data-race]")) {
  const all = JSON.parse($("script", fig).textContent);
  const NAMES = Object.values(all)[0].names;
  const svg = $("svg", fig), ends = $(".ends", fig), grid = $(".grid", fig), range = $("input", fig), out = $("output", fig), asked = $(".asked", fig), far = $("[data-far]", fig);
  let file = "crates", n = all[file].tools.sangam.length, on = false, from = null, timer = 0;
  $$("[hidden]", fig).forEach((e) => (e.hidden = false));

  const state = () => {
    const d = all[file], total = d.tools.sangam.length, last = on ? Math.ceil((d.meet * 1.12) / 10) * 10 : total;
    const upto = on ? total : n, tools = Object.keys(d.tools).filter((k) => !on || k !== "process"), at = (k, i) => {
      const v = d.tools[k];
      return i <= total ? v[i - 1] : v[total - 1] + (i - total) * d.pace[k];
    };
    const top = nice(Math.max(...tools.map((k) => at(k, on ? last : total))) / 1000);
    return { d, total, last, upto, tools, at, top };
  };

  function paint(s, x1, top) {
    const X = (i) => ((i / x1) * 100).toFixed(2), Y = (ms) => (100 - (ms / 1000 / top) * 100).toFixed(2);
    svg.innerHTML = s.tools.slice().reverse().map((k) => {
      const v = s.d.tools[k].slice(0, s.upto), load = s.d.loads[k] > 1 ? [[0, s.d.loads[k]]] : [];
      const main = [[0, 0], ...load, ...v.map((y, i) => [i + 1, y])].map(([x, y]) => `${X(x)} ${Y(y)}`).join("L");
      const next = on ? `<path class="${k} next" d="M${X(s.total)} ${Y(v[v.length - 1])}L${X(s.last)} ${Y(s.at(k, s.last))}"/>` : "";
      return `<path class="${k}" d="M${main}"/>${next}`;
    }).join("");
    // Lines that end close together: the words move apart and the dots stay on the lines.
    const wide = innerWidth > 860, room = wide ? 66 : 38, high = $(".plot", fig).clientHeight || 1;
    let low = -99;
    $$(".end", ends).map((e) => [e, (Math.max(0, Math.min(99, (s.at(e.dataset.k, on ? s.last : s.upto) / 1000 / top) * 100)) * high) / 100]).sort((a, b) => a[1] - b[1]).forEach(([e, y], i) => {
      const under = !wide && !i && y > 44; // on a narrow screen the lowest line has its words below it
      e.classList.toggle("under", under);
      const at = under ? y : (low = Math.max(low + room, y));
      if (under) low = y - room;
      e.style.bottom = at + "px";
      e.style.setProperty("--off", at - y + "px");
      e.style.left = wide ? `calc(${X(Math.min(on ? s.last : s.upto, x1))}% + 16px)` : "";
    });
  }

  function render(smooth) {
    const s = state();
    ends.innerHTML = s.tools.map((k) => `<span class="end ${k}" data-k="${k}"><b>${seconds(s.at(k, on ? s.last : s.upto))}</b> ${NAMES[k]}</span>`).join("");
    ends.classList.toggle("plain", on);
    grid.innerHTML = [0, 1, 2, 3, 4].map((i) => `<span class="y" style="bottom:${i * 25}%">${+((s.top * i) / 4).toFixed(2)}${i === 4 ? " s" : ""}</span>`).join("");
    $(".xend", fig).textContent = on ? s.last : s.total;
    $(".xname", fig).textContent = on ? `dashed from ${s.total} on, at the pace of the last 15` : "questions asked";
    const goal = [s.last, s.top];
    cancelAnimationFrame(timer);
    if (!smooth || calm || !from) { from = goal; paint(s, ...goal); } else {
      const a = from, t0 = performance.now();
      const go = (t) => {
        const p = Math.min(1, (t - t0) / 1100), e = 1 - Math.pow(1 - p, 3);
        from = [a[0] + (goal[0] - a[0]) * e, a[1] + (goal[1] - a[1]) * e];
        paint(s, ...from);
        if (p < 1) timer = requestAnimationFrame(go);
      };
      timer = requestAnimationFrame(go);
    }
    const q = s.d.questions?.[n - 1];
    out.textContent = n;
    asked.replaceChildren();
    if (q) { const pre = document.createElement("pre"); pre.textContent = q; pre.tabIndex = 0; pre.setAttribute("aria-label", "The program that asked"); asked.append(pre); }
    const p = document.createElement("p");
    p.textContent = `This one takes Sangam ${short(s.d.each[n - 1])}, and DuckDB with the needed columns already in memory ${short(s.d.theirs[n - 1])}. After ${n}: ${s.tools.map((k) => `${NAMES[k]} ${seconds(s.d.tools[k][n - 1], 2)}`).join("; ")}.`;
    asked.append(p);
    $(".ask", fig).hidden = on;
  }

  addEventListener("resize", () => render(false));
  range.addEventListener("input", () => { n = +range.value; render(false); });
  $$("[data-file]", fig).forEach((b) => b.addEventListener("click", () => {
    file = b.dataset.file;
    $$("[data-file]", fig).forEach((x) => x.setAttribute("aria-pressed", x === b));
    const hard = file.startsWith("hard_"); // too few questions to say how they would go on
    if (hard && on) far.click();
    far.style.visibility = hard ? "hidden" : "";
    n = range.max = range.value = all[file].tools.sangam.length;
    render(true);
  }));
  far.addEventListener("click", () => { on = !on; far.setAttribute("aria-pressed", on); far.textContent = on ? "Back to the questions we asked" : "Go on past the last question"; render(true); });
  $(".plot", fig).addEventListener("pointermove", (e) => {
    if (on || e.pointerType === "touch") return;
    const r = svg.getBoundingClientRect(), i = Math.round(((e.clientX - r.left) / r.width) * all[file].tools.sangam.length);
    if (i >= 1 && i <= +range.max && i !== n) { n = i; range.value = i; render(false); }
  });
  $(".plot", fig).addEventListener("pointerleave", () => { if (!on) { n = +range.max; range.value = n; render(false); } });
  render(false);
  if (!calm) { // the lines grow when they first come into view
    n = 1; range.value = 1; render(false);
    const io = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting) return;
      io.disconnect();
      const t0 = performance.now(), max = +range.max;
      const go = (t) => { if (range.matches(":active") || on) return; n = Math.max(1, Math.min(max, Math.ceil(((t - t0) / 2600) * max))); range.value = n; render(false); if (n < max) requestAnimationFrame(go); };
      requestAnimationFrame(go);
    }, { threshold: 0.45 });
    io.observe($(".plot", fig));
  }
}

// ---- single jobs: sort by either time ----
for (const fig of $$("[data-job]")) {
  const list = $(".rows", fig), buttons = $$("[data-sort]", fig);
  buttons.forEach((b) => b.addEventListener("click", () => {
    const rows = $$("li[data-run]", list), was = new Map(rows.map((r) => [r, r.getBoundingClientRect().top]));
    buttons.forEach((x) => x.setAttribute("aria-pressed", x === b));
    rows.sort((x, y) => x.dataset[b.dataset.sort] - y.dataset[b.dataset.sort]).forEach((r) => list.append(r));
    if (!calm) rows.forEach((r) => r.animate([{ transform: `translateY(${was.get(r) - r.getBoundingClientRect().top}px)` }, { transform: "none" }], { duration: 620, easing: "cubic-bezier(.2,.7,.2,1)" }));
  }));
}

// ---- what happens in a run ----
const stage = $("[data-walk]");
if (stage) {
  const canvas = stage.appendChild(document.createElement("canvas")), steps = $$(".steps li");
  const COLS = 12, ROWS = 9, MORE = 9, CORE = ["#C98A5E", "#8FA36B", "#5E9AA0", "#C2A04A"];
  let step = "first", t0 = 0;
  const words = {
    first: ["the file, in pieces", "4 cores"], report: ["not read again", "the kept result"], question: ["read once more", "fields kept on disk"],
    kept: ["stays closed", "kept fields"], grown: ["old pieces kept, new ones read", "4 cores"],
  };
  const paint = surface(canvas, (c, w, h, now, resized) => {
    if (!t0 || resized) t0 = t0 || now;
    const T = calm ? 9 : (now - t0) / 1000;
    c.clearRect(0, 0, w, h);
    const small = w < 560, cell = Math.min((w * 0.56) / COLS, (h - 90) / (ROWS + 1)), left = 2, top = Math.max(34, small ? 34 : (h - ROWS * cell) * 0.32), gap = Math.max(2, cell * 0.12);
    const total = COLS * ROWS + (step === "grown" ? MORE : 0), reading = step === "first" || step === "question" ? COLS * ROWS : step === "grown" ? MORE : 0;
    const pace = reading > MORE ? 38 : 4, done = Math.min(reading, T * pace), end = reading / pace;
    const font = (s, i) => `${i ? "italic " : ""}400 ${s}px Newsreader, Georgia, serif`;
    c.font = font(small ? 15 : 19, true); c.fillStyle = "#56605d"; c.textAlign = "left"; c.fillText(words[step][0], left, top - 14);
    for (let i = 0; i < total; i++) {
      const x = left + (i % COLS) * cell, y = top + Math.floor(i / COLS) * cell, s = cell - gap;
      const isNew = i >= COLS * ROWS, order = step === "grown" ? i - COLS * ROWS : i, busy = reading && order >= 0;
      const core = (i * 7 + Math.floor(i / 5)) % 4;
      c.globalAlpha = 1;
      if (busy && order < done) {
        const age = Math.min(1, (done - order) / 5);
        c.fillStyle = CORE[core]; c.globalAlpha = 1 - age * 0.45; c.fillRect(x, y, s, s);
      } else if (step === "grown" && !isNew) { c.fillStyle = "#CBD5B3"; c.globalAlpha = 0.55; c.fillRect(x, y, s, s); }
      else { c.strokeStyle = "#c9c3b2"; c.lineWidth = 1; c.strokeRect(x + 0.5, y + 0.5, s - 1, s - 1); }
    }
    c.globalAlpha = 1;
    // Four streams that become one, on the right.
    const X = left + COLS * cell + 14, W = w - X - 4, mid = top + (ROWS * cell) / 2, y4 = (k) => top + ((k + 0.5) * ROWS * cell) / 4;
    const live = reading > 0, flow = live ? Math.min(1, T / Math.max(0.6, end * 0.35)) : Math.min(1, T / 0.7), join = X + W * 0.5;
    const width = small ? 5 : 8, low = top + ROWS * cell * 0.5 + 34;
    c.lineCap = "butt";
    const stream = (k, color, lw) => { c.beginPath(); c.moveTo(X, y4(k)); c.bezierCurveTo(X + W * 0.3, y4(k), X + W * 0.24, mid + (k - 1.5) * lw * 1.02, join, mid + (k - 1.5) * lw * 1.02); c.lineTo(X + W, mid + (k - 1.5) * lw * 1.02); c.strokeStyle = color; c.lineWidth = lw; const L = W * 1.6; c.setLineDash([L * flow, L * 3]); c.stroke(); c.setLineDash([]); };
    if (live) for (let k = 0; k < 4; k++) stream(k, CORE[k], width);
    else {
      const by = top + ROWS * cell * 0.5, bw = W * 0.34;
      for (let k = 0; k < (step === "report" ? 1 : 5); k++) { c.fillStyle = BANDS[k * 2 % 10]; c.fillRect(X + 4, by - (step === "report" ? 22 : 50) + k * 21, bw, step === "report" ? 44 : 17); }
      c.beginPath(); c.moveTo(X + bw + 8, mid); c.lineTo(X + bw + 8 + (W - bw - 8) * flow, mid); c.strokeStyle = "#0a6a9a"; c.lineWidth = width * 2; c.stroke();
    }
    if (step === "question") { const p = Math.max(0, Math.min(1, T / end)); for (let k = 0; k < 5; k++) { c.fillStyle = BANDS[(k * 2) % 10]; c.fillRect(X + W * 0.6, low + k * 17, (W * 0.4 - 4) * p, 13); } }
    c.font = font(small ? 15 : 19, true); c.fillStyle = "#56605d"; c.textAlign = "right"; c.fillText(words[step][1], w - 4, step === "question" ? low + 104 : top - 14);
    if (T > (live ? end : 0.7)) { c.fillStyle = "#0b4b6e"; c.font = font(small ? 17 : 30, true); c.fillText("the answer", w - 4, mid - width * 2 - 12); }
    return !(calm || T > Math.max(end, 1) + 1.4);
  });
  const show = (li) => {
    if (li.dataset.step === step && li.classList.contains("on")) return;
    steps.forEach((x) => x.classList.toggle("on", x === li));
    step = li.dataset.step; t0 = performance.now(); paint.wake();
  };
  const io = new IntersectionObserver((es) => es.forEach((e) => e.isIntersecting && show(e.target)), { rootMargin: innerWidth < 861 ? "-62% 0px -30% 0px" : "-42% 0px -48% 0px" });
  steps.forEach((s) => io.observe(s));
  steps[0].classList.add("on");
}

// ---- the story's river ----
const course = $("canvas[data-story]");
if (course) {
  let entries = [];
  const measure = () => {
    const r = course.getBoundingClientRect();
    entries = $$(".course li").map((e) => { const b = e.getBoundingClientRect(); return { y: b.top - r.top + 38, kind: e.classList[0], left: b.left - r.left, right: b.right - r.left }; });
  };
  surface(course, (c, w, h) => {
    measure();
    const narrow = w < 780, mid = narrow ? 36 : w * 0.5, amp = narrow ? 9 : Math.min(60, w * 0.045), wide = narrow ? 11 : 24;
    c.clearRect(0, 0, w, h);
    const last = entries[entries.length - 1].y + 200;
    const X = (y, a = amp) => mid + Math.sin(y / 118) * a + Math.sin(y / 71 + 1.3) * a * 0.35;
    const line = (a, y0 = 0, y1 = last) => { c.beginPath(); for (let y = y0; y <= y1; y += 6) c.lineTo(X(y, a), y); };
    c.lineCap = "round"; c.lineJoin = "round";
    for (let k = 0; k < 8; k++) { line(amp * (-0.6 + k * 0.2)); c.strokeStyle = "#17201f"; c.globalAlpha = 0.22; c.lineWidth = wide + 1.4; c.stroke(); c.globalAlpha = 1; c.strokeStyle = BANDS[(k * 3) % 10]; c.lineWidth = wide; c.stroke(); }
    for (const e of entries) {
      if (e.kind === "stem") continue;
      const x = X(e.kind === "dry" ? e.y - 58 : e.y + 60), out = narrow ? 70 : e.kind === "dry" ? e.right + 16 : e.left - 18;
      const path = () => { c.beginPath(); c.moveTo(out, e.y); if (e.kind === "dry") c.bezierCurveTo(out + (x - out) * 0.45, e.y - 6, x - (x - out) * 0.25, e.y - 30, x, e.y - 58); else c.bezierCurveTo(out + (x - out) * 0.45, e.y - 4, x + (out - x) * 0.25, e.y + 18, x, e.y + 60); };
      const lw = narrow ? 5 : 10;
      if (e.kind === "dry") { // a bed with no water: two dashed banks
        path(); c.setLineDash([5, 6]); c.strokeStyle = "#a8521a"; c.lineWidth = lw; c.stroke(); c.setLineDash([]); path(); c.strokeStyle = "#efe2d2"; c.lineWidth = lw - 2.6; c.stroke();
      } else { path(); c.strokeStyle = "#0b4b6e"; c.lineWidth = lw + 2.6; c.stroke(); path(); c.strokeStyle = "#edf5f5"; c.lineWidth = lw; c.stroke(); path(); c.setLineDash([22, 16]); c.strokeStyle = "#0a6a9a"; c.lineWidth = 0.9; c.stroke(); c.setLineDash([]); }
    }
    line(amp); c.strokeStyle = "#0b4b6e"; c.lineWidth = wide + 3; c.stroke();
    line(amp); c.strokeStyle = "#edf5f5"; c.lineWidth = wide; c.stroke();
    c.strokeStyle = "#0a6a9a"; c.lineWidth = 0.9; c.globalAlpha = 0.75;
    for (let k = 0; k < (narrow ? 2 : 4); k++) { c.beginPath(); const o = (k - (narrow ? 0.5 : 1.5)) * (wide / (narrow ? 3 : 4.6)); for (let y = 0; y <= last; y += 6) c.lineTo(X(y) + o, y); c.setLineDash([30 + k * 9, 30]); c.lineDashOffset = k * 47; c.stroke(); }
    c.setLineDash([]); c.globalAlpha = 1;
    // It runs on past the last entry and fades.
    const g = c.createLinearGradient(0, last - 150, 0, last + 20); g.addColorStop(0, "rgba(248,246,240,0)"); g.addColorStop(1, "#f8f6f0"); c.fillStyle = g; c.fillRect(0, last - 150, w, 400);
    return false;
  });
  document.fonts?.ready.then(() => course.style.setProperty("height", "calc(100% + 0.1px)"));
}

// Draws the river map. Each bend is a sine-generated curve (Langbein and Leopold, 1966): the direction of the
// water swings as a sine of the distance travelled. Bends grow until their necks nearly touch, then a new
// course starts. Former courses stay as coloured bands. A fixed seed makes the map the same each time.

export function random(seed) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const mix = (a, b, t) => a + (b - a) * t;
const ease = (t) => t * t * (3 - 2 * t);

// Mean of cos(w sin p): how far a bend of swing w gets for each step of water.
function gain(w) {
  let sum = 0;
  for (let i = 0; i < 16; i++) sum += Math.cos(w * Math.sin(((i + 0.5) * Math.PI) / 16));
  return sum / 16;
}

// The valley: a smooth line through a few points, with even spacing.
function valley(points) {
  const raw = [];
  const p = [points[0], ...points, points[points.length - 1]];
  for (let i = 1; i < p.length - 2; i++) {
    for (let k = 0; k < 24; k++) {
      const t = k / 24, a = p[i - 1], b = p[i], c = p[i + 1], d = p[i + 2];
      raw.push([0, 1].map((j) => 0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t
        + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t * t * t)));
    }
  }
  raw.push(points[points.length - 1]);
  const len = [0];
  for (let i = 1; i < raw.length; i++) len.push(len[i - 1] + Math.hypot(raw[i][0] - raw[i - 1][0], raw[i][1] - raw[i - 1][1]));
  const total = len[len.length - 1];
  return {
    total,
    // A point with the direction taken over a longer stretch, so that offsets don't show the joints.
    along(x, reach) {
      const p = this.at(x), a = this.at(x - reach), b = this.at(x + reach);
      const dx = b[0] - a[0], dy = b[1] - a[1], d = Math.hypot(dx, dy) || 1;
      return [p[0], p[1], dx / d, dy / d];
    },
    at(x) {
      x = Math.max(0, Math.min(total, x));
      let lo = 0, hi = len.length - 1;
      while (hi - lo > 1) { const m = (lo + hi) >> 1; if (len[m] <= x) lo = m; else hi = m; }
      const t = (x - len[lo]) / (len[hi] - len[lo] || 1), a = raw[lo], b = raw[hi];
      const dx = b[0] - a[0], dy = b[1] - a[1], d = Math.hypot(dx, dy) || 1;
      return [mix(a[0], b[0], t), mix(a[1], b[1], t), dx / d, dy / d];
    },
  };
}

export class River {
  // short: how far before the mouth its former courses end, in widths.
  // points: its valley, source to mouth. into, at: the river it joins and how far along that one's valley.
  constructor({ name, points, width, seed = 1, bend = 3.1, swing = [0.9, 1.95], ages = 1, into = null, at = 1, gain = 0.4, short = 0.4 }) {
    Object.assign(this, { name, width, into, at, short, joinGain: gain });
    if (into) points = [...points, into.valley.at(at * into.valley.total).slice(0, 2)];
    this.valley = valley(points);
    const rnd = random(seed);
    this.ages = Array.from({ length: ages }, () => {
      const bends = [];
      let x = -rnd() * width * bend;
      while (x < this.valley.total) {
        const l = width * bend * mix(0.72, 1.5, rnd());
        bends.push({ x, l, swing: mix(swing[0], swing[1], Math.pow(rnd(), 0.6)) });
        x += l;
      }
      return { bends, side: rnd() < 0.5 ? 1 : -1, drift: mix(0.5, 1.1, rnd()) * width };
    });
  }

  // The centre line in the given age, when its bends have grown to g (0 to 1).
  course(age, g) {
    const { bends, side, drift } = this.ages[age], V = this.valley, out = [];
    const swings = bends.map((b) => {
      const mid = b.x + b.l / 2;
      const calm = Math.min(1, Math.max(0.1, (V.total - mid) / (this.width * 9)));
      return Math.min(1.98, b.swing * mix(0.22, 1, ease(g)) * (this.into ? calm : 1));
    });
    const height = bends.map((b, k) => {
      let y = 0;
      const s = b.l / gain(swings[k]);
      for (let i = 0; i < 24; i++) y += Math.sin(swings[k] * Math.sin(((i + 0.5) * Math.PI) / 24)) * (s / 24);
      return y;
    });
    const apex = (k) => {
      const a = height[Math.max(0, k - 1)], b = height[Math.min(height.length - 1, k)];
      return ((k % 2 ? 1 : -1) * side * (a + b)) / 4;
    };
    bends.forEach((b, k) => {
      const s = b.l / gain(swings[k]), n = Math.max(10, Math.round(s / 7)), dir = (k % 2 ? -1 : 1) * side;
      let x = b.x, y = 0;
      const y0 = apex(k), fix = apex(k + 1) - y0 - dir * height[k];
      for (let i = 0; i < n; i++) {
        const X = x + drift * g;
        if (X >= 0 && X <= V.total) {
          const [vx, vy, tx, ty] = V.along(X, this.width * 2), Y = y0 + y + fix * (i / n);
          out.push([vx - ty * Y, vy + tx * Y, X]);
        }
        const a = swings[k] * Math.sin(((i + 0.5) * Math.PI) / n);
        x += Math.cos(a) * (s / n); y += dir * Math.sin(a) * (s / n);
      }
    });
    return out;
  }
}

function banks(p, widthAt) {
  const l = [], r = [];
  for (let i = 0; i < p.length; i++) {
    const a = p[Math.max(0, i - 1)], b = p[Math.min(p.length - 1, i + 1)];
    const tx = b[0] - a[0], ty = b[1] - a[1], t = Math.hypot(tx, ty) || 1, w = widthAt(i / (p.length - 1)) / 2;
    l.push([p[i][0] - (ty / t) * w, p[i][1] + (tx / t) * w]);
    r.push([p[i][0] + (ty / t) * w, p[i][1] - (tx / t) * w]);
  }
  return [l, r.reverse()];
}

function trace(c, p, start) {
  if (start) c.moveTo(p[0][0], p[0][1]); else c.lineTo(p[0][0], p[0][1]);
  for (let i = 1; i < p.length - 1; i++) c.quadraticCurveTo(p[i][0], p[i][1], (p[i][0] + p[i + 1][0]) / 2, (p[i][1] + p[i + 1][1]) / 2);
  c.lineTo(p[p.length - 1][0], p[p.length - 1][1]);
}

export const BANDS = ["#EBCBA6", "#E7B79E", "#F1DFB6", "#CBD5B3", "#B7CFCA", "#D8DFC1", "#E2C084", "#DDA88F", "#ECD1C6", "#C4D4DC"];

export class Plate {
  constructor(rivers, { bands = 10 } = {}) { this.rivers = rivers; this.bands = bands; }

  line(r, age, g) {
    const p = r.course(age, g);
    if (!r.into) return p;
    // End where the bed of the other river begins, then bend into its direction. Former courses end there too.
    const stop = g < 1 ? this.line(r, age, 1).mouth - r.width * r.short : Infinity;
    const m = r.into.course(age, g), near = r.into.width * 0.3;
    for (let i = Math.floor(p.length * 0.5); i < p.length; i++) {
      const [x, y, far] = p[i], j = m.findIndex((q) => Math.abs(q[0] - x) < near && Math.hypot(q[0] - x, q[1] - y) < near);
      if (j >= 0 || far > stop) {
        const line = p.slice(0, i).concat(j >= 0 ? m.slice(j, j + 3) : []);
        line.mouth = far;
        return line;
      }
    }
    p.mouth = Infinity;
    return p;
  }

  widthOf(r) {
    const joins = this.rivers.filter((x) => x.into === r);
    return (t) => joins.reduce((w, j) => w + j.width * j.joinGain * Math.max(0, Math.min(1, (t - j.at) * 12 + 0.4)), r.width * mix(0.7, 1, Math.min(1, t * 3)));
  }

  shape(c, r, line, taper) {
    const w = this.widthOf(r), n = line.length - 1;
    // Former courses of a side river thin out where it meets the other one.
    const [a, b] = banks(line, taper && r.into ? (t) => w(t) * Math.min(1, ((1 - t) * n) / 9) : w);
    c.beginPath(); trace(c, a, true); trace(c, b, false); c.closePath();
  }

  band(c, age, k) {
    this.rivers.forEach((r, i) => {
      this.shape(c, r, this.line(r, age, k / this.bands), true);
      c.globalAlpha = 1; c.fillStyle = BANDS[(k + age * 3 + i * 4) % BANDS.length]; c.fill();
      c.globalAlpha = 0.32; c.strokeStyle = "#17201F"; c.lineWidth = 0.7; c.stroke();
    });
    c.globalAlpha = 1;
  }

  water(c, age, g, phase = 0) {
    const lines = this.rivers.map((r) => this.line(r, age, g));
    c.lineJoin = "round"; c.lineCap = "round";
    this.rivers.forEach((r, i) => { this.shape(c, r, lines[i]); c.strokeStyle = "#0B4B6E"; c.lineWidth = 2.2; c.stroke(); });
    this.rivers.forEach((r, i) => { this.shape(c, r, lines[i]); c.fillStyle = "#EDF5F5"; c.fill(); });
    c.strokeStyle = "#0A6A9A"; c.lineWidth = 0.9; c.globalAlpha = 0.7;
    this.rivers.forEach((r, i) => {
      const p = lines[i], w = this.widthOf(r), lanes = Math.max(3, Math.round(r.width / 5));
      for (let k = 0; k < lanes; k++) {
        const o = ((k + 0.5) / lanes - 0.5) * 1.5;
        const [lane] = banks(p, (t) => w(t) * o);
        c.beginPath(); trace(c, lane, true);
        c.setLineDash([24 + ((k * 37) % 44), 30 + ((k * 53) % 50)]);
        c.lineDashOffset = -phase * (1 + 0.4 * Math.cos(o * 2)) - k * 61;
        c.stroke();
      }
    });
    c.setLineDash([]); c.globalAlpha = 1;
  }
}

// One wide river from side to side, for the foot of each page.
export function delta() {
  const main = new River({ name: "", seed: 42, width: 34, bend: 3.6, swing: [1.1, 1.9], points: [[-120, 190], [400, 170], [900, 200], [1300, 175], [1740, 185]] });
  return new Plate([main]);
}

export function confluence() {
  const main = new River({ name: "JSON", seed: 11, width: 25, bend: 3.9, points: [[1080, -80], [1090, 160], [1010, 380], [935, 580], [850, 800], [770, 1120]] });
  const b = new River({ name: "CSV", seed: 5, width: 19, bend: 3.9, into: main, at: 0.33, points: [[1500, -80], [1420, 120], [1240, 260]] });
  const d = new River({ name: "logs", seed: 23, width: 17, bend: 4.1, into: main, at: 0.5, short: 1.5, points: [[1700, 340], [1500, 400], [1230, 530]] });
  const e = new River({ name: "source trees", seed: 8, width: 19, bend: 4, into: main, at: 0.76, points: [[1700, 900], [1430, 830], [1080, 850]] });
  return new Plate([b, d, e, main]);
}

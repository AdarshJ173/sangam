import { closeSync, openSync, readSync } from "fs"
let total = 0
const by = new Map()
for (const l of lines(process.argv[2])) {
  const r = JSON.parse(l)
  total++
  if (r.status >= 500) {
    const s = by.get(r.path)
    if (s) { s.n++; s.w = Math.max(s.w, r.ms) } else by.set(r.path, { n: 1, w: r.ms })
  }
}
console.log(total + " requests")
for (const [p, s] of [...by].sort((a, b) => b[1].n - a[1].n || (a[0] < b[0] ? -1 : 1)).slice(0, 10)) console.log(`${s.n} ${s.w.toFixed(3)} ${p}`)

// Reads 4 MiB at a time and cuts at line ends; readline is several times slower.
function* lines(path) {
  const f = openSync(path), b = Buffer.allocUnsafe(1 << 22)
  let kept = 0
  for (;;) {
    const n = readSync(f, b, kept, b.length - kept)
    const end = n ? b.lastIndexOf(10, kept + n - 1) + 1 : kept
    if (end) {
      const s = b.toString("utf8", 0, end)
      for (let at = 0, e; at < s.length; at = e + 1) {
        e = s.indexOf("\n", at)
        if (e < 0) e = s.length
        yield s.slice(at, e)
      }
    }
    if (!n) return closeSync(f)
    b.copy(b, 0, end, kept + n)
    kept += n - end
  }
}

import { closeSync, openSync, readSync } from "fs"
const by = new Map()
let h
for (const l of lines(process.argv[2])) {
  const f = l.split(",")
  if (!h) { h = [f.indexOf("path"), f.indexOf("bytes"), f.indexOf("ms")]; continue }
  let s = by.get(f[h[0]])
  if (!s) by.set(f[h[0]], s = { n: 0, b: 0, m: 0 })
  s.n++
  s.b += +f[h[1]]
  s.m += +f[h[2]]
}
for (const [p, s] of [...by].sort((a, b) => b[1].b - a[1].b || (a[0] < b[0] ? -1 : 1)).slice(0, 10)) console.log(`${p} ${s.n} ${s.b} ${(s.m / s.n).toFixed(2)}`)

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

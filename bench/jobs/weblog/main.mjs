import { closeSync, openSync, readSync } from "fs"
const codes = new Map(), lost = new Map()
for (const l of lines(process.argv[2])) {
  const q = l.indexOf('"'), e = l.indexOf('"', q + 1)
  const path = l.slice(q + 1, e).split(" ", 2)[1], status = +l.slice(e + 2, e + 5)
  codes.set(status, (codes.get(status) ?? 0) + 1)
  if (status === 404) lost.set(path, (lost.get(path) ?? 0) + 1)
}
for (const [k, n] of [...codes].sort((a, b) => a[0] - b[0])) console.log(`${k} ${n}`)
for (const [k, n] of [...lost].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1)).slice(0, 10)) console.log(`${n} ${k}`)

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

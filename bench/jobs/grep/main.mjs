import { closeSync, openSync, readSync } from "fs"
let n = 0
for (const l of lines(process.argv[2])) if (l.includes(" 503 ")) n++
console.log(n)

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

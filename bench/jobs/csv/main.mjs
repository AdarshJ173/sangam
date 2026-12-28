import { createReadStream } from "fs"
import { createInterface } from "readline"
const by = new Map()
let h
for await (const l of createInterface({ input: createReadStream(process.argv[2]) })) {
  const f = l.split(",")
  if (!h) { h = [f.indexOf("path"), f.indexOf("bytes"), f.indexOf("ms")]; continue }
  let s = by.get(f[h[0]])
  if (!s) by.set(f[h[0]], s = { n: 0, b: 0, m: 0 })
  s.n++
  s.b += +f[h[1]]
  s.m += +f[h[2]]
}
for (const [p, s] of [...by].sort((a, b) => b[1].b - a[1].b || (a[0] < b[0] ? -1 : 1)).slice(0, 10)) console.log(`${p} ${s.n} ${s.b} ${(s.m / s.n).toFixed(2)}`)

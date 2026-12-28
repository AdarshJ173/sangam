import { createReadStream } from "fs"
import { createInterface } from "readline"
let total = 0
const by = new Map()
for await (const l of createInterface({ input: createReadStream(process.argv[2]) })) {
  const r = JSON.parse(l)
  total++
  if (r.status >= 500) {
    const s = by.get(r.path)
    if (s) { s.n++; s.w = Math.max(s.w, r.ms) } else by.set(r.path, { n: 1, w: r.ms })
  }
}
console.log(total + " requests")
for (const [p, s] of [...by].sort((a, b) => b[1].n - a[1].n || (a[0] < b[0] ? -1 : 1)).slice(0, 10)) console.log(`${s.n} ${s.w.toFixed(3)} ${p}`)

import { readdirSync, readFileSync } from "fs"
let n = 0, hits = 0
const walk = d => {
  for (const e of readdirSync(d, { withFileTypes: true })) {
    if (e.name[0] === ".") continue
    const p = d + "/" + e.name
    if (e.isDirectory()) walk(p)
    else if (e.isFile()) {
      const b = readFileSync(p)
      let k = 0
      for (let i = b.indexOf("EXPORT_SYMBOL_GPL("); i >= 0; ) {
        k++
        const l = b.indexOf(10, i)
        i = l < 0 ? -1 : b.indexOf("EXPORT_SYMBOL_GPL(", l)
      }
      if (k) hits++
      n += k
    }
  }
}
walk(process.argv[2])
console.log(`${n} lines in ${hits} files`)

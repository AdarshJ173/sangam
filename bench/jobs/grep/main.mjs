import { createReadStream } from "fs"
import { createInterface } from "readline"
let n = 0
for await (const l of createInterface({ input: createReadStream(process.argv[2]) })) if (l.includes(" 503 ")) n++
console.log(n)

const n = +process.argv[2]
let inside = 0
for (let r = 0; r < n; r++) {
  const ci = 2 * r / n - 1
  for (let q = 0; q < n; q++) {
    const cr = 3 * q / n - 2
    let x = 0, y = 0, i = 0
    while (i < 200 && x * x + y * y <= 4) { const t = x * x - y * y + cr; y = 2 * x * y + ci; x = t; i++ }
    if (i === 200) inside++
  }
}
console.log(inside)

let best = 0
for (let i = 1, n = +process.argv[2]; i < n; i++) {
  let x = i, s = 0
  while (x !== 1) { x = x % 2 === 0 ? x / 2 : 3 * x + 1; s++ }
  best = Math.max(best, s * 100000000 + i)
}
console.log(Math.floor(best / 100000000), best % 100000000)

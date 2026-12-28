const S = 4 * Math.PI * Math.PI, Y = 365.24
const mk = (x, y, z, vx, vy, vz, m) => ({ x, y, z, vx: vx * Y, vy: vy * Y, vz: vz * Y, m: m * S })
const B = [
  mk(0, 0, 0, 0, 0, 0, 1),
  mk(4.84143144246472090e+00, -1.16032004402742839e+00, -1.03622044471123109e-01, 1.66007664274403694e-03, 7.69901118419740425e-03, -6.90460016972063023e-05, 9.54791938424326609e-04),
  mk(8.34336671824457987e+00, 4.12479856412430479e+00, -4.03523417114321381e-01, -2.76742510726241540e-03, 4.99852801234917238e-03, 2.30417297573763929e-05, 2.85885980666130812e-04),
  mk(1.28943695621391310e+01, -1.51111514016986312e+01, -2.23307578892655734e-01, 2.96460137564761618e-03, 2.37847173959480950e-03, -2.96589568540237556e-05, 4.36624404335156298e-05),
  mk(1.53796971148509165e+01, -2.59193146099879641e+01, 1.79258772950371181e-01, 2.68067772490389322e-03, 1.62824170038242295e-03, -9.51592254519715870e-05, 5.15138902046611451e-05),
]
function energy() {
  let e = 0
  for (let i = 0; i < 5; i++) {
    const a = B[i]
    e += 0.5 * a.m * (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz)
    for (let j = i + 1; j < 5; j++) {
      const b = B[j], x = a.x - b.x, y = a.y - b.y, z = a.z - b.z
      e -= a.m * b.m / Math.sqrt(x * x + y * y + z * z)
    }
  }
  return e
}
function advance(dt) {
  for (let i = 0; i < 5; i++) {
    const a = B[i]
    for (let j = i + 1; j < 5; j++) {
      const b = B[j], x = a.x - b.x, y = a.y - b.y, z = a.z - b.z
      const d2 = x * x + y * y + z * z, g = dt / (d2 * Math.sqrt(d2)), mi = a.m * g, mj = b.m * g
      a.vx -= x * mj; a.vy -= y * mj; a.vz -= z * mj
      b.vx += x * mi; b.vy += y * mi; b.vz += z * mi
    }
  }
  for (const b of B) { b.x += dt * b.vx; b.y += dt * b.vy; b.z += dt * b.vz }
}
const p = [0, 0, 0]
for (const b of B) { p[0] += b.vx * b.m; p[1] += b.vy * b.m; p[2] += b.vz * b.m }
B[0].vx = -p[0] / S; B[0].vy = -p[1] / S; B[0].vz = -p[2] / S
console.log(energy().toFixed(9))
for (let i = 0, n = +process.argv[2]; i < n; i++) advance(0.01)
console.log(energy().toFixed(9))

package main

import (
	"fmt"
	"math"
	"os"
	"strconv"
)

const sun = 4 * math.Pi * math.Pi
const yr = 365.24

type body struct{ x, y, z, vx, vy, vz, m float64 }

func energy(b []body) float64 {
	e := 0.0
	for i := range b {
		p := &b[i]
		e += 0.5 * p.m * (p.vx*p.vx + p.vy*p.vy + p.vz*p.vz)
		for j := i + 1; j < len(b); j++ {
			q := &b[j]
			dx, dy, dz := p.x-q.x, p.y-q.y, p.z-q.z
			e -= p.m * q.m / math.Sqrt(dx*dx+dy*dy+dz*dz)
		}
	}
	return e
}
func advance(b []body, dt float64) {
	for i := range b {
		p := &b[i]
		for j := i + 1; j < len(b); j++ {
			q := &b[j]
			dx, dy, dz := p.x-q.x, p.y-q.y, p.z-q.z
			d2 := dx*dx + dy*dy + dz*dz
			mag := dt / (d2 * math.Sqrt(d2))
			mi, mj := p.m*mag, q.m*mag
			p.vx -= dx * mj
			p.vy -= dy * mj
			p.vz -= dz * mj
			q.vx += dx * mi
			q.vy += dy * mi
			q.vz += dz * mi
		}
	}
	for i := range b {
		p := &b[i]
		p.x += dt * p.vx
		p.y += dt * p.vy
		p.z += dt * p.vz
	}
}
func main() {
	n, _ := strconv.Atoi(os.Args[1])
	b := []body{
		{0, 0, 0, 0, 0, 0, sun},
		{4.84143144246472090e+00, -1.16032004402742839e+00, -1.03622044471123109e-01, 1.66007664274403694e-03 * yr, 7.69901118419740425e-03 * yr, -6.90460016972063023e-05 * yr, 9.54791938424326609e-04 * sun},
		{8.34336671824457987e+00, 4.12479856412430479e+00, -4.03523417114321381e-01, -2.76742510726241540e-03 * yr, 4.99852801234917238e-03 * yr, 2.30417297573763929e-05 * yr, 2.85885980666130812e-04 * sun},
		{1.28943695621391310e+01, -1.51111514016986312e+01, -2.23307578892655734e-01, 2.96460137564761618e-03 * yr, 2.37847173959480950e-03 * yr, -2.96589568540237556e-05 * yr, 4.36624404335156298e-05 * sun},
		{1.53796971148509165e+01, -2.59193146099879641e+01, 1.79258772950371181e-01, 2.68067772490389322e-03 * yr, 1.62824170038242295e-03 * yr, -9.51592254519715870e-05 * yr, 5.15138902046611451e-05 * sun},
	}
	var px, py, pz float64
	for _, p := range b {
		px += p.vx * p.m
		py += p.vy * p.m
		pz += p.vz * p.m
	}
	b[0].vx, b[0].vy, b[0].vz = -px/sun, -py/sun, -pz/sun
	fmt.Printf("%.9f\n", energy(b))
	for range n {
		advance(b, 0.01)
	}
	fmt.Printf("%.9f\n", energy(b))
}

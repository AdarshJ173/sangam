package main

import (
	"fmt"
	"os"
	"runtime"
	"strconv"
	"sync"
	"sync/atomic"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	a, b, c := make([]float64, n*n), make([]float64, n*n), make([]float64, n*n)
	for i := range a {
		a[i], b[i] = float64(i*7%13)+0.5, float64(i*5%11)-2.5
	}
	var next atomic.Int64
	var wg sync.WaitGroup
	for range runtime.NumCPU() {
		wg.Go(func() {
			for i := int(next.Add(1)) - 1; i < n; i = int(next.Add(1)) - 1 {
				row := c[i*n : i*n+n]
				for k := range n {
					x := a[i*n+k]
					for j, y := range b[k*n : k*n+n] {
						row[j] += x * y
					}
				}
			}
		})
	}
	wg.Wait()
	s := 0.0
	for _, x := range c {
		s += x
	}
	fmt.Printf("%.1f\n", s)
}

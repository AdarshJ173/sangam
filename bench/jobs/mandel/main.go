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
	var next, total atomic.Int64
	var wg sync.WaitGroup
	for range runtime.NumCPU() {
		wg.Go(func() {
			c := int64(0)
			for r := int(next.Add(1)) - 1; r < n; r = int(next.Add(1)) - 1 {
				ci := 2*float64(r)/float64(n) - 1
				for q := range n {
					cr := 3*float64(q)/float64(n) - 2
					x, y, i := 0.0, 0.0, 0
					for i < 200 && x*x+y*y <= 4 {
						x, y = x*x-y*y+cr, 2*x*y+ci
						i++
					}
					if i == 200 {
						c++
					}
				}
			}
			total.Add(c)
		})
	}
	wg.Wait()
	fmt.Println(total.Load())
}

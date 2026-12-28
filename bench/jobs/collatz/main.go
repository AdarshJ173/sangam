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
	var next atomic.Int64
	var mu sync.Mutex
	var wg sync.WaitGroup
	best := 0
	for range runtime.NumCPU() {
		wg.Go(func() {
			b := 0
			for lo := int(next.Add(10000)) - 10000; lo < n; lo = int(next.Add(10000)) - 10000 {
				for i := max(lo, 1); i < min(lo+10000, n); i++ {
					x, s := i, 0
					for x != 1 {
						if x%2 == 0 {
							x /= 2
						} else {
							x = 3*x + 1
						}
						s++
					}
					b = max(b, s*100000000+i)
				}
			}
			mu.Lock()
			best = max(best, b)
			mu.Unlock()
		})
	}
	wg.Wait()
	fmt.Println(best/100000000, best%100000000)
}

package main

import (
	"bytes"
	"fmt"
	"os"
	"runtime"
	"sync"
	"sync/atomic"
	"syscall"
)

func main() {
	n := 0
	for _, k := range each(mapped(), func(d []byte) int {
		n, w := 0, []byte(" 503 ")
		for {
			i := bytes.Index(d, w)
			if i < 0 {
				return n
			}
			n++
			e := bytes.IndexByte(d[i:], '\n')
			if e < 0 {
				return n
			}
			d = d[i+e+1:]
		}
	}) {
		n += k
	}
	fmt.Println(n)
}

func pieces(d []byte) [][]byte {
	var v [][]byte
	for at := 0; at < len(d); {
		e := at + 4<<20
		if e >= len(d) {
			e = len(d)
		} else if i := bytes.IndexByte(d[e:], '\n'); i >= 0 {
			e += i + 1
		} else {
			e = len(d)
		}
		v = append(v, d[at:e])
		at = e
	}
	return v
}

// each runs f on every piece, one goroutine per core, and hands back the results in order.
func each[T any](d []byte, f func([]byte) T) []T {
	ps := pieces(d)
	out := make([]T, len(ps))
	var next atomic.Int64
	var wg sync.WaitGroup
	for range runtime.NumCPU() {
		wg.Go(func() {
			for i := int(next.Add(1)) - 1; i < len(ps); i = int(next.Add(1)) - 1 {
				out[i] = f(ps[i])
			}
		})
	}
	wg.Wait()
	return out
}

func mapped() []byte {
	f, _ := os.Open(os.Args[1])
	st, _ := f.Stat()
	d, err := syscall.Mmap(int(f.Fd()), 0, int(st.Size()), syscall.PROT_READ, syscall.MAP_PRIVATE)
	if err != nil {
		panic(err)
	}
	return d
}

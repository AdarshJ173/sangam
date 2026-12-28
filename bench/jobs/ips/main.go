package main

import (
	"bytes"
	"fmt"
	"os"
	"runtime"
	"sort"
	"sync"
	"sync/atomic"
	"syscall"
)

func num(b []byte) (n int64) {
	for _, c := range b {
		n = n*10 + int64(c-'0')
	}
	return
}

func main() {
	by := map[string]int64{}
	for _, p := range each(mapped(), func(d []byte) map[string]int64 {
		r := map[string]int64{}
		for len(d) > 0 {
			ip := d[:bytes.IndexByte(d, ' ')]
			d = d[bytes.IndexByte(d, '"')+1:]
			d = d[bytes.IndexByte(d, '"')+2:]
			d = d[bytes.IndexByte(d, ' ')+1:]
			r[string(ip)] += num(d[:bytes.IndexByte(d, ' ')])
			e := bytes.IndexByte(d, '\n')
			if e < 0 {
				break
			}
			d = d[e+1:]
		}
		return r
	}) {
		for k, v := range p {
			by[k] += v
		}
	}
	fmt.Println(len(by), "addresses")
	var ks []string
	for k, v := range by {
		if v > 250000 {
			ks = append(ks, k)
		}
	}
	sort.Slice(ks, func(i, j int) bool { return by[ks[i]] > by[ks[j]] || by[ks[i]] == by[ks[j]] && ks[i] < ks[j] })
	for _, k := range ks[:min(10, len(ks))] {
		fmt.Println(by[k], k)
	}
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

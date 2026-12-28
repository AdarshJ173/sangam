package main

import (
	"bytes"
	"encoding/json/v2"
	"fmt"
	"os"
	"runtime"
	"sort"
	"sync"
	"sync/atomic"
	"syscall"
)

type version struct {
	Name   string `json:"name"`
	Yanked bool   `json:"yanked"`
}
type stat struct{ n, yanked int }

func main() {
	by := map[string]stat{}
	total := 0
	for _, p := range each(mapped(), func(d []byte) map[string]stat {
		r := map[string]stat{}
		for len(d) > 0 {
			e := bytes.IndexByte(d, '\n')
			if e < 0 {
				e = len(d) - 1
			}
			var v version
			if err := json.Unmarshal(d[:e+1], &v); err != nil {
				panic(err)
			}
			d = d[e+1:]
			s := r[v.Name]
			s.n++
			if v.Yanked {
				s.yanked++
			}
			r[v.Name] = s
		}
		return r
	}) {
		for k, v := range p {
			s := by[k]
			by[k] = stat{s.n + v.n, s.yanked + v.yanked}
			total += v.n
		}
	}
	fmt.Println(total, "versions of", len(by), "crates")
	var ks []string
	for k := range by {
		ks = append(ks, k)
	}
	sort.Slice(ks, func(i, j int) bool {
		a, b := by[ks[i]], by[ks[j]]
		return a.yanked > b.yanked || a.yanked == b.yanked && ks[i] < ks[j]
	})
	for _, k := range ks[:min(10, len(ks))] {
		fmt.Println(by[k].yanked, "of", by[k].n, k)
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

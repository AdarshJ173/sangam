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

type req struct {
	Path   string  `json:"path"`
	Status int64   `json:"status"`
	Ms     float64 `json:"ms"`
}
type stat struct {
	n     int64
	worst float64
}
type part struct {
	total int64
	by    map[string]stat
}

func main() {
	by := map[string]stat{}
	var total int64
	for _, p := range each(mapped(), func(d []byte) part {
		r := part{by: map[string]stat{}}
		for len(d) > 0 {
			e := bytes.IndexByte(d, '\n')
			if e < 0 {
				e = len(d) - 1
			}
			var q req
			if err := json.Unmarshal(d[:e+1], &q); err != nil {
				panic(err)
			}
			d = d[e+1:]
			r.total++
			if q.Status >= 500 {
				s := r.by[q.Path]
				s.n++
				s.worst = max(s.worst, q.Ms)
				r.by[q.Path] = s
			}
		}
		return r
	}) {
		total += p.total
		for k, v := range p.by {
			s := by[k]
			s.n += v.n
			s.worst = max(s.worst, v.worst)
			by[k] = s
		}
	}
	fmt.Println(total, "requests")
	var ks []string
	for k := range by {
		ks = append(ks, k)
	}
	sort.Slice(ks, func(i, j int) bool {
		a, b := by[ks[i]], by[ks[j]]
		return a.n > b.n || a.n == b.n && ks[i] < ks[j]
	})
	for _, k := range ks[:min(10, len(ks))] {
		fmt.Printf("%d %.3f %s\n", by[k].n, by[k].worst, k)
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

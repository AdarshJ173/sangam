package main

import (
	"bytes"
	"fmt"
	"os"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
)

type stat struct {
	cases, worst float64
}

// Splits on commas by hand: this file has no quoted fields, and encoding/csv is several times slower.
func main() {
	d := mapped()
	h := bytes.IndexByte(d, '\n')
	at := map[string]int{}
	for i, n := range strings.Split(string(d[:h]), ",") {
		at[n] = i
	}
	pc, bc, mc := at["location"], at["new_cases"], at["new_deaths"]
	by := map[string]*stat{}
	for _, p := range each(d[h+1:], func(d []byte) map[string]*stat {
		by := map[string]*stat{}
		f := make([][]byte, len(at))
		for len(d) > 0 {
			e := bytes.IndexByte(d, '\n')
			l := d
			if e >= 0 {
				l, d = d[:e], d[e+1:]
			} else {
				d = nil
			}
			n := 0
			for {
				c := bytes.IndexByte(l, ',')
				if c < 0 {
					f[n] = l
					break
				}
				f[n] = l[:c]
				l = l[c+1:]
				n++
			}
			s := by[string(f[pc])]
			if s == nil {
				s = &stat{}
				by[string(f[pc])] = s
			}
			c, _ := strconv.ParseFloat(string(f[bc]), 64) // empty means 0 here
			w, _ := strconv.ParseFloat(string(f[mc]), 64)
			s.cases += c
			s.worst = max(s.worst, w)
		}
		return by
	}) {
		for k, v := range p {
			s := by[k]
			if s == nil {
				s = &stat{}
				by[k] = s
			}
			s.cases += v.cases
			s.worst = max(s.worst, v.worst)
		}
	}
	var ks []string
	for k := range by {
		ks = append(ks, k)
	}
	sort.Slice(ks, func(i, j int) bool {
		a, b := by[ks[i]], by[ks[j]]
		return a.cases > b.cases || a.cases == b.cases && ks[i] < ks[j]
	})
	for _, k := range ks[:min(10, len(ks))] {
		s := by[k]
		fmt.Printf("%.0f %.0f %s\n", s.cases, s.worst, k)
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

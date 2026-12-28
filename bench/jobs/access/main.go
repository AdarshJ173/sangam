package main

import (
	"bytes"
	"fmt"
	"os"
	"runtime"
	"slices"
	"sync"
	"sync/atomic"
	"syscall"
)

type part struct {
	status map[int64]int64
	bytes  map[string]int64
}

func num(b []byte) (n int64) {
	for _, c := range b {
		n = n*10 + int64(c-'0')
	}
	return
}

func main() {
	status, by := map[int64]int64{}, map[string]int64{}
	for _, p := range each(mapped(), func(d []byte) part {
		r := part{map[int64]int64{}, map[string]int64{}}
		for len(d) > 0 {
			q := bytes.IndexByte(d, '"')
			d = d[q+1:]
			sp := bytes.IndexByte(d, ' ')
			m := d[:sp]
			d = d[bytes.IndexByte(d, '"')+2:]
			s := bytes.IndexByte(d, ' ')
			r.status[num(d[:s])]++
			d = d[s+1:]
			s = bytes.IndexByte(d, ' ')
			r.bytes[string(m)] += num(d[:s])
			e := bytes.IndexByte(d, '\n')
			if e < 0 {
				break
			}
			d = d[e+1:]
		}
		return r
	}) {
		for k, v := range p.status {
			status[k] += v
		}
		for k, v := range p.bytes {
			by[k] += v
		}
	}
	var ks []int64
	for k := range status {
		ks = append(ks, k)
	}
	slices.Sort(ks)
	for _, k := range ks {
		fmt.Println(k, status[k])
	}
	var ms []string
	for k := range by {
		ms = append(ms, k)
	}
	slices.Sort(ms)
	for _, k := range ms {
		fmt.Println(k, by[k])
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

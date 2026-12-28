package main

import (
	"bufio"
	"bytes"
	"cmp"
	"fmt"
	"maps"
	"os"
	"slices"
)

// The file is 2 MB, so one goroutine is enough.
func main() {
	f, err := os.Open(os.Args[1])
	if err != nil {
		panic(err)
	}
	codes, lost := map[string]int{}, map[string]int{}
	s := bufio.NewScanner(f)
	s.Buffer(nil, 1<<20)
	for s.Scan() {
		_, l, _ := bytes.Cut(s.Bytes(), []byte{'"'})
		req, rest, _ := bytes.Cut(l, []byte{'"'})
		code := rest[1:4]
		codes[string(code)]++
		if string(code) == "404" {
			lost[string(bytes.SplitN(req, []byte{' '}, 3)[1])]++
		}
	}
	if s.Err() != nil {
		panic(s.Err())
	}
	for _, k := range slices.Sorted(maps.Keys(codes)) {
		fmt.Println(k, codes[k])
	}
	ks := slices.SortedFunc(maps.Keys(lost), func(a, b string) int { return cmp.Or(lost[b]-lost[a], cmp.Compare(a, b)) })
	for _, k := range ks[:min(10, len(ks))] {
		fmt.Println(lost[k], k)
	}
}

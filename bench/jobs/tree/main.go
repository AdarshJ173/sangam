package main

import (
	"bytes"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"sync"
	"sync/atomic"
)

func main() {
	word := []byte("EXPORT_SYMBOL_GPL(")
	paths := make(chan string, 1024)
	var n, hits atomic.Int64
	var wg sync.WaitGroup
	for range 2 * runtime.NumCPU() {
		wg.Go(func() {
			for p := range paths {
				b, err := os.ReadFile(p)
				if err != nil {
					panic(err)
				}
				k := int64(0)
				for {
					i := bytes.Index(b, word)
					if i < 0 {
						break
					}
					k++
					e := bytes.IndexByte(b[i:], '\n')
					if e < 0 {
						break
					}
					b = b[i+e+1:]
				}
				if k > 0 {
					hits.Add(1)
					n.Add(k)
				}
			}
		})
	}
	filepath.WalkDir(os.Args[1], func(p string, d fs.DirEntry, err error) error {
		if d.Name()[0] == '.' {
			if d.IsDir() {
				return filepath.SkipDir
			}
			return nil
		}
		if d.Type().IsRegular() {
			paths <- p
		}
		return err
	})
	close(paths)
	wg.Wait()
	fmt.Println(n.Load(), "lines in", hits.Load(), "files")
}

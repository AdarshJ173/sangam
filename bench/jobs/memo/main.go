package main

import (
	"fmt"
	"os"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	m := map[int]int{}
	x := 1
	for i := range n {
		x = (x*48271 + m[x%100003]) % 2147483647
		m[x%100003] = i
	}
	fmt.Println(x, len(m))
}

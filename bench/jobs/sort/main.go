package main

import (
	"fmt"
	"os"
	"slices"
	"strconv"
)

func main() {
	n, _ := strconv.Atoi(os.Args[1])
	xs := make([]int, 0, n)
	x := 42
	for range n {
		x = (x*1103515245 + 12345) % 2147483648
		xs = append(xs, x)
	}
	slices.Sort(xs)
	h := 0
	for i, v := range xs {
		h = (h*31 + v*(i%7)) % 1000000007
	}
	fmt.Println(xs[0], xs[n/2], xs[n-1], h)
}

#include <stdio.h>
#include <stdlib.h>
long fib(long n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
int main(int c, char **v) { printf("%ld\n", fib(atol(v[1]))); }

#include <stdio.h>
#include <stdlib.h>
static int cmp(const void *a, const void *b) { long x = *(long *)a, y = *(long *)b; return (x > y) - (x < y); }
int main(int c, char **v) {
    long n = atol(v[1]), x = 42, h = 0, *a = malloc(n * 8);
    for (long i = 0; i < n; i++) a[i] = x = (x * 1103515245 + 12345) % 2147483648;
    qsort(a, n, 8, cmp);
    for (long i = 0; i < n; i++) h = (h * 31 + a[i] * (i % 7)) % 1000000007;
    printf("%ld %ld %ld %ld\n", a[0], a[n / 2], a[n - 1], h);
}

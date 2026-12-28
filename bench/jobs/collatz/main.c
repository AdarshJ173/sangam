#include <stdio.h>
#include <stdlib.h>
int main(int c, char **v) {
    long n = atol(v[1]), best = 0;
#pragma omp parallel for schedule(dynamic, 10000) reduction(max : best)
    for (long i = 1; i < n; i++) {
        long x = i, s = 0;
        while (x != 1) x = x % 2 == 0 ? x / 2 : 3 * x + 1, s++;
        long k = s * 100000000 + i;
        best = k > best ? k : best;
    }
    printf("%ld %ld\n", best / 100000000, best % 100000000);
}

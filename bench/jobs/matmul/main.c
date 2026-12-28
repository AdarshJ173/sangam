#include <stdio.h>
#include <stdlib.h>
int main(int c, char **v) {
    long n = atol(v[1]);
    double *a = malloc(n * n * 8), *b = malloc(n * n * 8), *m = calloc(n * n, 8), s = 0;
    for (long i = 0; i < n * n; i++) a[i] = i * 7 % 13 + 0.5, b[i] = i * 5 % 11 - 2.5;
#pragma omp parallel for
    for (long i = 0; i < n; i++)
        for (long k = 0; k < n; k++)
            for (long j = 0; j < n; j++) m[i * n + j] += a[i * n + k] * b[k * n + j];
    for (long i = 0; i < n * n; i++) s += m[i];
    printf("%.1f\n", s);
}

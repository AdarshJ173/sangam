#include <stdio.h>
#include <stdlib.h>
int main(int c, char **v) {
    long n = atol(v[1]), count = 0;
    char *s = calloc(n + 1, 1);
    for (long i = 2; i <= n; i++)
        if (!s[i]) {
            count++;
            for (long j = i * i; j <= n; j += i) s[j] = 1;
        }
    printf("%ld\n", count);
}

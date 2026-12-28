#include <stdio.h>
#include <stdlib.h>
int main(int c, char **v) {
    long n = atol(v[1]), in = 0;
#pragma omp parallel for schedule(dynamic, 8) reduction(+ : in)
    for (long r = 0; r < n; r++)
        for (long q = 0; q < n; q++) {
            double cr = 3.0 * q / n - 2, ci = 2.0 * r / n - 1, x = 0, y = 0;
            int i = 0;
            for (; i < 200 && x * x + y * y <= 4; i++) {
                double t = x * x - y * y + cr;
                y = 2 * x * y + ci;
                x = t;
            }
            in += i == 200;
        }
    printf("%ld\n", in);
}

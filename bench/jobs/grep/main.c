#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#define PIECE (4L << 20)
int main(int c, char **v) {
    int f = open(v[1], O_RDONLY);
    struct stat st;
    fstat(f, &st);
    char *d = mmap(0, st.st_size, PROT_READ, MAP_PRIVATE, f, 0), *end = d + st.st_size;
    long n = 0;
    // Each piece owns the lines that start in it.
#pragma omp parallel for schedule(dynamic) reduction(+ : n)
    for (long at = 0; at < st.st_size; at += PIECE) {
        char *p = d + at, *e = d + at + PIECE < end ? d + at + PIECE : end;
        if (at) p = memchr(p - 1, '\n', end - p + 1), p = p ? p + 1 : end;
        if (e < end) e = memchr(e - 1, '\n', end - e + 1), e = e ? e + 1 : end;
        while (p < e && (p = memmem(p, e - p, " 503 ", 5))) {
            n++;
            if (!(p = memchr(p, '\n', e - p))) break;
        }
    }
    printf("%ld\n", n);
}

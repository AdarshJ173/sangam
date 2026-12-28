#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
int main(int c, char **v) {
    int f = open(v[1], O_RDONLY);
    struct stat st;
    fstat(f, &st);
    char *d = mmap(0, st.st_size, PROT_READ, MAP_PRIVATE | MAP_POPULATE, f, 0), *e = d + st.st_size;
    long n = 0;
    for (char *p = d; p < e && (p = memmem(p, e - p, " 503 ", 5)); n++)
        if (!(p = memchr(p, '\n', e - p))) { n++; break; }
    printf("%ld\n", n);
}

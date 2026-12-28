#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <vector>
int main(int c, char **v) {
    long n = atol(v[1]), x = 42, h = 0;
    std::vector<long> a(n);
    for (long &y : a) y = x = (x * 1103515245 + 12345) % 2147483648;
    std::sort(a.begin(), a.end());
    for (long i = 0; i < n; i++) h = (h * 31 + a[i] * (i % 7)) % 1000000007;
    printf("%ld %ld %ld %ld\n", a[0], a[n / 2], a[n - 1], h);
}

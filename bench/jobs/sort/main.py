import sys
def main(n):
    x, xs = 42, []
    for _ in range(n):
        x = (x * 1103515245 + 12345) % 2147483648
        xs.append(x)
    xs.sort()
    h = 0
    for i, v in enumerate(xs):
        h = (h * 31 + v * (i % 7)) % 1000000007
    print(xs[0], xs[n // 2], xs[-1], h)
main(int(sys.argv[1]))

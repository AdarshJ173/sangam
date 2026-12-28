import sys
def main(n):
    m, x = {}, 1
    for i in range(n):
        x = (x * 48271 + m.get(x % 100003, 0)) % 2147483647
        m[x % 100003] = i
    print(x, len(m))
main(int(sys.argv[1]))

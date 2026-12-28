# Runs in Python and in Sangam, and must print the same: `//` divides, whatever stands behind it.
xs = [1, 2, 3, 4, 5, 6, 7]
n = 2
mid = len(xs) // n
half = 100 // len(xs)
print(mid, half, xs[len(xs) // 2], 7 // (n + 1), -7 // n)  # a comment
for i in range(len(xs) // n): print(i)
print(*[x // n for x in xs if x // n > 1], sum(x // n for x in xs), len(xs) // n if n else 0)
d = {"n": 3}
print(17 // d["n"], 17 // n // n, (17
      // n), 9.5 // n)
total = 0
for x in xs:
    total += x // n
    while total // n > 100:
        total = total // n
print(total, total // xs[0], total // max(xs), f"{total // n}")
k = 90
n = 7
j = k // n
half = (k * 20 + n) // (n * 2)
print(j, half, k // abs(-7), k // (n + 1), k // len("abc"), k // max(1, 7), 60 // 3, k // 2.0, k // 0.5); print(k // n if k else 0)
x = 47
x //= 5
y = 2
y **= 5
long = x + \
    y
print(x, y, long)

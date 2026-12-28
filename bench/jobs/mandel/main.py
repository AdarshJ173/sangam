import sys
def main(n):
    inside = 0
    for r in range(n):
        ci = 2.0 * r / n - 1.0
        for q in range(n):
            cr = 3.0 * q / n - 2.0
            x = y = 0.0
            for _ in range(200):
                if x * x + y * y > 4.0:
                    break
                x, y = x * x - y * y + cr, 2.0 * x * y + ci
            else:
                inside += 1
    print(inside)
main(int(sys.argv[1]))

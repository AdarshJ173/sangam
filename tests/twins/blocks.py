# Runs in Python and in Sangam, and must print the same.
import re
from collections import Counter


def grade(n: int) -> str:
    if n > 90:
        g = "A"
    elif n > 50:
        g = "B"
    else:
        g = "C"
    n = n + 1
    return g + str(n)


def main():
    counts = Counter()
    for line in ["to be or", " not to be ", "", "that is the be"]:
        line = line.strip()
        if not line:
            continue
        for w in re.findall(r"\w+", line):
            counts[w] += 1
    for w, n in counts.most_common(3):
        print(w, n)
    print(grade(95), grade(60), grade(1))
    a, b = 1, 2
    a, b = b, a
    print(a, b)
    last = 0
    for i in range(5):
        if i % 2 == 0:
            last = i
            for j in range(3):
                if j == i: print("in", i,
                      j)
        x = i * 2.5
        if i > 3: break
    while a > 0:
        a -= 1
        seen = [a]
        seen.append(5)
    print(last, x, *seen)
    if a == 0:
        if b == 7:
            print("no")
    else:
        print("wrong else")
    if a == 1:
        print("no")
    else:
        print("right else")
    for i in range(10, 0, -4): print(i)
    total = sum(range(0, 100, 7)); print(total)
    words = []
    for w in ["a", "bb"]:
        words.append(w)
        if len(w) > 1:
            words.append(w + w)
    print(" ".join(words), words[-1], words[1][:1])
    a = b = 3
    b += 1
    t = a, b
    print(a, b, t[1], *words[::-1], *reversed(range(3)), *words)


if __name__ == "__main__":
    main()

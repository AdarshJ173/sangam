import sys
n = int(sys.argv[1])
s = bytearray(b"\1") * (n + 1)
s[0] = s[1] = 0
i = 2
while i * i <= n:
    if s[i]:
        s[i * i::i] = bytes(len(range(i * i, n + 1, i)))
    i += 1
print(sum(s))

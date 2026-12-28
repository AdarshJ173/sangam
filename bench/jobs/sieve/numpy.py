import sys
sys.path.pop(0)
import numpy as np
n = int(sys.argv[1])
s = np.ones(n + 1, bool)
s[:2] = False
i = 2
while i * i <= n:
    if s[i]:
        s[i * i::i] = False
    i += 1
print(int(s.sum()))

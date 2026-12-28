import sys
sys.path.pop(0)  # this file's own name would shadow the library
import numpy as np
n = int(sys.argv[1])
i = np.arange(n * n)
a = ((i * 7 % 13) + 0.5).reshape(n, n)
b = ((i * 5 % 11) - 2.5).reshape(n, n)
print(f"{(a @ b).sum():.1f}")

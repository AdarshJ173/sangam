import sys
with open(sys.argv[1], "rb") as f:
    print(sum(1 for line in f if b" 503 " in line))

import os, sys
n = hits = 0
for d, ds, fs in os.walk(sys.argv[1]):
    ds[:] = [x for x in ds if x[0] != "."]
    for f in fs:
        if f[0] == ".":
            continue
        p = os.path.join(d, f)
        if os.path.islink(p):
            continue
        with open(p, "rb") as h:
            b = h.read()
        if b"EXPORT_SYMBOL_GPL(" in b:
            k = sum(b"EXPORT_SYMBOL_GPL(" in l for l in b.split(b"\n"))
            hits += 1
            n += k
print(n, "lines in", hits, "files")

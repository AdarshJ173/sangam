# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
m = {}
for w in "a b a c a".split():
    if w not in m:
        m[w] = {"n": 0, "l": 0.5}
    row = m[w]
    row["n"] += 1
    row["l"] += 2
for k in sorted(m):
    print(k, m[k]["n"], m[k]["l"])

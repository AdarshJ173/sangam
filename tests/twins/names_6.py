# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
m = {"a": [3, 1], "b": [2]}
for k, g in m.items():
    g.append(9)
print(len(m["a"]), len(m["b"]))

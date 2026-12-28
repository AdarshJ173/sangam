# Runs in Python and in Sangam, and must print the same: copies that are meant, and work that is written back.
x = [1, 2]
y = x.copy()
y.append(3)
z = list(x)
z.append(4)
w = x[:]
w.append(1)
print(len(x), len(y), len(z), len(w), "héllo"[:])
m = {"a": 1}
k = dict(m)
k["b"] = 2
j = m.copy()
j["c"] = 3
print(len(m), len(k), len(j))
groups = {}
for name, v in [("a", 3), ("b", 1), ("a", 2)]:
    g = groups.get(name, [])
    g.append(v)
    groups[name] = g
    # The order of a copy may differ.
    s = groups[name]
    s.sort()
    print(name, len(s), s[0])
print(len(groups["a"]), len(groups["b"]))
old = [0]
new = [1]
for i in range(4):
    old = new
    new = []
    new.append(i)
print(len(old), old[0], new[0])

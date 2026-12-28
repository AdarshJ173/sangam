# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
commits = {}
files = [""]
for line in ["commit a", " x", " y", "commit b", " z"]:
    if line.startswith("commit "):
        files = []
        commits[line[7:]] = files
    else:
        files.append(line[1:])
for c, fs in commits.items():
    print(c, len(fs))
a = b = [3, 1]
b.sort()
print(a[0], b[0])
d = {"x": [1]}
e = d["x"]
d["x"].append(2)
print(len(e))
xs = [1, 3, 2]
f = xs
xs.sort(reverse=True)
print(f[0], f[2])

n = 0
for n, line in enumerate(["start", "ok", "ERROR disk", "ok"], 1):
    if "ERROR" in line:
        break
print("first error on line", n)
cur = 0
for cur in [1, 5, 7]:
    pass
print(cur)
i = 100
for i in range(3):
    pass
i += 1
print(i)
name = ""
size = 0
sizes = {"a": 1, "b": 2}
for name, size in sizes.items():
    if size == 2:
        break
print(name, size)
last = {"n": 0, "s": "a"}
rows = [{"n": 1, "s": "x"}, {"n": 2, "s": "y"}]
for last in rows:
    last["n"] += 1
print(last["n"], rows[1]["n"])

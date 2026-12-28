# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
import re
n = {}
for k, v in re.findall(r"(\w+)=(\w+)", "id=7 page=2 id=9"):
    n[k] = n.get(k, 0) + 1
print(n["id"], n["page"])
for k, v in [p.split("=") for p in "a=1&b=2".split("&")]:
    print(k, v)
print(sum(a for a, b in [[5, 2], [6, 4]]))

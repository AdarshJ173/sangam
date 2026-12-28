# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
rows = []
m = {}
cur = {"id": "", "n": 0, "w": 0.0}
for line in ["c a", "x", "x", "c b", "x", "c c"]:
    if line.startswith("c "):
        cur = {"id": line[2:], "n": 0, "w": 0.0}
        rows.append(cur)
        m[line[2:]] = cur
    else:
        cur["n"] += 1
        cur["w"] += 0.5
for r in rows:
    print(r["id"], r["n"], r["w"], m[r["id"]]["n"])
first = rows[0]
other = first
other["n"] = 100
print(first["n"], rows[0]["n"], other["n"])
rows.sort(key=lambda r: -r["n"])
print(rows[0]["id"], first["id"])

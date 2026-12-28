# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
rows = [{"n": 1, "t": ["a"]}, {"n": 2, "t": []}]
for r in rows:
    r["t"].append("z")
print(len(rows[0]["t"]), len(rows[1]["t"]))

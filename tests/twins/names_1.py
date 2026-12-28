# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
rows = [{"n": 1, "t": ["a"]}, {"n": 2, "t": []}]
for r in rows:
    r["n"] = r["n"] * 10
print(rows[0]["n"], rows[1]["n"])

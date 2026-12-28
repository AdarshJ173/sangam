# Runs in Python and in Sangam, and must print the same: one list, map or record with several names, and pairs taken apart.
rows = []
files = []
for line in ["c 1", "x", "x", "c 2", "x"]:
    if line.startswith("c "):
        files = []
        rows.append({"id": line[2:], "files": files})
    else:
        files.append(line)
for r in rows:
    print(r["id"], len(r["files"]))

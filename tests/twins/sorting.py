# Runs in Python and in Sangam, and must print the same.
ws = ["pear", "fig", "apple", "kiwi", "date"]
print(*sorted(ws, reverse=True))
print(*sorted(ws, key=lambda w: w[0], reverse=True))
print(*sorted(ws, key=lambda w: (len(w), w), reverse=True))
print(*sorted(ws, key=lambda w: len(w), reverse=True))
ws.sort(reverse=True)
print(*ws)
m = {"b": 1, "a": 1, "c": 2}
for k, v in sorted(m.items(), reverse=True): print(k, v)
for k, v in sorted(m.items(), key=lambda kv: kv[0], reverse=True): print(k, v)
for k, v in sorted(m.items(), key=lambda kv: kv[1], reverse=True): print(k, v)
for k in sorted(m, reverse=True): print(k)
ts = [(1, "a"), (2, "b"), (1, "c")]
for a, b in sorted(ts, reverse=True): print(a, b)
ts.sort(key=lambda t: t[1], reverse=True)
for a, b in ts: print(a, b)
print(max(ts)[1], min(ts)[1], max(ws), max(ws, key=len))
print(max(m, key=m.get), min(m, key=m.get), *sorted(m, key=m.get, reverse=True))
print(*sorted(m, key=lambda k: (-m[k], k)), max(m), min(m))
print(max(m.items(), key=lambda kv: kv[1])[0], min(m.items(), key=lambda kv: (kv[1], kv[0]))[0])
print(*sorted(["b", "A", "c"], key=str.lower), max(ws, key=lambda w: w[1]), max(ws, key=lambda w: w))
print(max(len(w) for w in ws), max([3, 9, 2]), max(3, 4))
s = {"bb", "a", "ccc"}
print(*sorted(s, key=len), *sorted(s, key=lambda x: -len(x)), max(s))
print(len({w[0] for w in ws}), len({a for (a, b), c in [((1, 2), 3), ((1, 3), 3)]}), int("a" in {"a", "b"}))

d = {0: 7, 1: 5, 9: 40}
ks = sorted(d)
print(ks[0], ks[1], len(ks))
top = sorted(d.items(), key=lambda kv: -kv[1])
print(top[0][0], top[0][1])
for k, v in top[:2]:
    print(k, v)
for k, v in sorted(d.items()):
    print(k, v)
for i, (k, v) in enumerate(sorted(d.items(), key=lambda kv: kv[1])):
    print(i, k, v)
k, v = sorted(d.items(), key=lambda kv: kv[1], reverse=True)[0]
print(k, v)
for k in sorted(d, key=lambda k: -d[k]):
    print(k, d[k])

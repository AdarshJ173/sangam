# Runs in Python and in Sangam, and must print the same: text is counted in characters.
s = "naïve café, ß 日本語"
print(len(s), s[2], s[:3], s[-3:], s[1:4], s.find("é"), s.rfind("本"), s.find("z"), s.index("ß"), len(s[3:]))
for i in range(len(s)):
    if s[i] == "é": print(i)
long = (s + " and some more ") * 300
n = 0
for i in range(0, len(long), 7):
    if long[i] == "é" or long[i:i + 2] == "本語": n += i
print(len(long), n, long[5000:5010], long.find("z"), long.rfind("é"), long[len(long) - 5:], long[-7])
plain = "abcdefghij" * 1000
n = 0
for i in range(len(plain)):
    if plain[i] == "c": n += i
print(n, plain[9990:10005], len(plain[3:9]))
parts = []
for k in range(3):
    t = ""
    for i in range(900): t += ["é", "ab", "日本"][k]
    parts.append(f"{len(t)} {t[700]} {t[899:]}"[:20])
print(*parts)
print(round(2.5), round(3.5), round(-1.5), round(2.675, 2), round(1.005, 2), 1e16, 1.5e-7, 0.0001, 0.00001, 800.0 // 0.4, sum([0.1] * 10), 83216446438196.77 + 881.854, -42.0 // -49.0)
print(f"{'é':>4}|{'日本':<4}|", "a\u00a0b c".split()[0], "\u00a0x ".strip() + "|", "ß".title())

# Runs in Python and in Sangam, and must print the same.
import re, math
from collections import Counter, defaultdict
line = "a=12 b=7 A=3 $x 5"
m = re.search(r"a=(\d+)", line)
if m: print(m.group(1), m[1], m.group(0), m.group())
for x in re.findall(r"\d+", line): print(x)
print(re.sub(r"\d", "#", line), re.sub(r"(\w)=(\d+)", r"\2:$1\g<1>", line))
print("|".join(re.split(r"\s+", line)))
if not re.match(r"b", line): print("no match at the start")
if re.match(r"a|b", line): print("start")
if not re.fullmatch(r"a=12|b", line): print("not all")
for m in re.finditer(r"(\w)=(\d+)", line, re.I): print(m.group(0), m.group(1), m[2], len(m.groups()))
for m in re.finditer(r"\d+", line): print(m.group())
pat = re.compile(r"A=(\d)", re.IGNORECASE)
print(pat.search(line).group(1), len(pat.findall(line)), pat.sub("-", line))
print(re.findall("A", line, flags=re.I | re.M)[0])
print(math.floor(math.sqrt(17)), round(math.log(10), 3))
c = Counter()
d = defaultdict(int)
for w in line.split(): c[w[0]] += 1; d[len(w)] += 1
print(c.most_common(1)[0][0], d[2])

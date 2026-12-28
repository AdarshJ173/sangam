# Runs in Python and in Sangam, and must print the same.
import re, math
from collections import defaultdict, Counter

LOG = """2024-01-02 10:00:01 INFO api.users took 120ms
2024-01-02 10:00:05 ERROR api.orders took 340ms
2024-01-02 10:01:09 INFO api.users took 95ms
2024-01-03 11:00:00 WARN db.main took 1200ms
2024-01-03 11:00:02 ERROR api.orders took 10ms"""

PAT = re.compile(r"^(\S+) (\S+) (\w+) (\S+) took (\d+)ms$")

def parse(line: str) -> (str, str, str, int):
    m = PAT.match(line)
    if not m:
        return "", "", "", 0
    day, time_, level, svc, ms = m.groups()
    return day, level, svc, int(ms)

by_svc = defaultdict(list)
errors = Counter()
days = set()
for line in LOG.splitlines():
    day, level, svc, ms = parse(line)
    if not svc:
        continue
    by_svc[svc].append(ms)
    days.add(day)
    if level in ("ERROR", "WARN"):
        errors[svc] += 1

print(f"{'service':<12}{'n':>4}{'avg':>8}{'max':>6}")
for svc, xs in sorted(by_svc.items(), key=lambda t: -sum(t[1])):
    avg = sum(xs) / len(xs)
    print(f"{svc:<12}{len(xs):>4}{avg:>8.1f}{max(xs):>6}")
print("days:", ", ".join(sorted(days)))
print("errors:", " ".join(f"{k}={v}" for k, v in sorted(errors.items())))
print("-" * 20)
total = 0
for i, (svc, xs) in enumerate(sorted(by_svc.items()), 1):
    total += len(xs)
    print("%d. %s %d" % (i, svc, len(xs)))
print(total, round(math.sqrt(total), 2))
for m in [7, 12, -3]:
    print(f"{m:02}|{m:0>4}|{m:+}|{m:+05d}|{m:_^7}|{m / 8:+.2f}|{m / 8:+.1%}|{m:*<5}|{m * 12345:+,}")
print(f"{'ab':*^9}|{'ab':->5}|{'é':.<4}|")

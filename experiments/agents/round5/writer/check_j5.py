import json
n=0
for l in open('/tmp/questions/answers/J5.txt',encoding='utf8'):n+=l.count('|')==5
print(n)

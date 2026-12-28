import datetime as D
LOG='/tmp/r5/L/chromium-log.txt'
def automated(e):
    e=e.lower()
    return e.endswith('gserviceaccount.com') or e.split('@')[0].endswith(('-bot','+robot','[bot]','-roller','-autoroll','-autoroller'))
def when(s):
    d,t,z=s.split();return D.datetime.fromisoformat(f'{d}T{t}{z}')
def commits():
    """yields hash, address (lower case), date string, message lines (bytes, still indented)"""
    h=a=d=None;m=[]
    for l in open(LOG,'rb'):
        if l[:1]==b' ':m.append(l[4:].rstrip(b'\n'))
        elif l[:7]==b'commit ':
            if h:yield h,a,d,m
            h=l[7:47].decode();m=[]
        elif l[:8]==b'Author: ':
            l=l.decode('utf8','replace');a=l[l.rindex('<')+1:l.rindex('>')].lower()
        elif l[:5]==b'Date:':d=l[5:].decode().strip()
    yield h,a,d,m

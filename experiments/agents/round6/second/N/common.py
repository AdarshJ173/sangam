"""Parser for data/brew-log.txt shared by 1.py .. 5.py. Works on bytes."""
import os, re
from datetime import datetime, timezone
from collections import defaultdict
HERE = os.path.dirname(os.path.abspath(__file__))
UPD = re.compile(rb'([^\s:]+) (v?[0-9]\S*)')
BOT = re.compile(rb'(\S+): (?:update|add) (\S+) bottle\.')

class C:
    __slots__ = ('hash', 'parents', 'date', 't', 'subject', 'upd', 'bot')

def commits():
    out = []
    c = None
    def done(c):
        if c.subject is None: c.subject = b''
        c.t = int(datetime.strptime(c.date, '%Y-%m-%d %H:%M:%S %z').timestamp())
        c.upd = c.bot = None
        if not c.parents:
            m = UPD.fullmatch(c.subject); c.upd = m and (m[1], m[2])
            m = BOT.fullmatch(c.subject); c.bot = m and (m[1], m[2])
        out.append(c)
    with open(os.path.join(HERE, 'data/brew-log.txt'), 'rb') as f:
        for l in f:
            l = l[:-1] if l.endswith(b'\n') else l
            if l.startswith(b'    '):
                if c.subject is None: c.subject = l[4:]
            elif l.startswith(b'commit '):
                if c: done(c)
                c = C(); c.hash = l[7:]; c.parents = None; c.subject = None
            elif l.startswith(b'Merge:'): c.parents = l[6:].split()
            elif l.startswith(b'Date:'): c.date = l[5:].strip().decode()
            else: assert l == b'' or l.startswith(b'Author:'), l
    done(c)
    return out

def bottle_index(cs):
    d = defaultdict(list)
    for c in cs:
        if c.bot: d[c.bot].append(c)
    for v in d.values(): v.sort(key=lambda c: c.t)
    return d

def bottle_for(ix, u):
    """earliest bottle commit of the same name and version, not before u"""
    return next((b for b in ix.get(u.upd, ()) if b.t >= u.t), None)

def utc_day(t): return datetime.fromtimestamp(t, timezone.utc).strftime('%Y-%m-%d')

def pos(ws, tenths):
    """value at position ceil(tenths/10 * n), 1-based"""
    ws = sorted(ws)
    return ws[(tenths * len(ws) + 9) // 10 - 1]

def save(q, lines):
    s = ''.join(l + '\n' for l in lines)
    open(os.path.join(HERE, 'out/%d.txt' % q), 'w', encoding='utf-8', newline='\n').write(s)

from fractions import Fraction as F
import statistics
def rnd(x,p):
    """half up, warns if exactly on a half"""
    x=F(x); neg=x<0; y=abs(x)*10**p; q=y.numerator//y.denominator; r=y-q
    if r==F(1,2): print('HALF',x,p)
    if r>=F(1,2): q+=1
    s=str(q).rjust(p+1,'0'); s=s if p==0 else s[:-p]+'.'+s[-p:]
    if neg and q==0: print('NEGZERO',x)
    return ('-' if neg and q else '')+s
def med(v):
    v=sorted(v);n=len(v)
    return F(v[n//2]) if n%2 else (F(v[n//2-1])+F(v[n//2]))/2
def save(name,lines):
    open(f'/tmp/questions/answers/{name}.txt','w',encoding='utf8').write('\n'.join(lines)+'\n')
    print('==',name,len(lines));print('\n'.join(lines))

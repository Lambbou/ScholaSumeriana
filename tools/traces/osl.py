"""Lecture de l'Oracc Sign List : signe -> caractère et valeurs."""
import re
SUB=str.maketrans('₀₁₂₃₄₅₆₇₈₉ₓ','0123456789x')
def norm(v):
    return v.translate(SUB).replace('š','sz').replace('ŋ','j').replace('ḫ','h').replace('ʾ','')
val={}   # value -> list of (glyph,name)
sign={}  # name -> dict(glyph,values)
cur=None
for line in open('osl/osl.asl',encoding='utf8'):
    line=line.rstrip('\n')
    m=re.match(r'@(sign|form|compoundonly)-? +(\S+)',line)
    if m:
        if m.group(1)=='sign': cur=m.group(2); sign[cur]={'g':None,'v':[],'u':None}; form=False
        else: form=True
        continue
    if line.startswith('@@'): form=False if False else form; continue
    if cur is None: continue
    m=re.match(r'@ucun\s+(\S+)',line)
    if m and not form and sign[cur]['g'] is None: sign[cur]['g']=m.group(1); continue
    m=re.match(r'@v\s+(\S.*)',line)
    if m and not form:
        v=m.group(1).strip().split()[-1]
        sign[cur]['v'].append(v)
for n,s in sign.items():
    for v in s['v']:
        if s['g']: val.setdefault(norm(v.rstrip('?')),[]).append((s['g'],n,v.endswith('?')))

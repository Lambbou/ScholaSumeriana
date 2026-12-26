"""Contours de la police (UFO) -> polygones, et gabarit d'un clou."""
import numpy as np
from shapely.geometry import Polygon
import ufo
def bez(p0,p1,p2,p3,n=14):
    t=np.linspace(0,1,n+1)[1:,None]
    p0,p1,p2,p3=map(np.array,(p0,p1,p2,p3))
    return (1-t)**3*p0+3*(1-t)**2*t*p1+3*(1-t)*t*t*p2+t**3*p3
def contour(c):
    # rotate so starts on-curve
    i=next(i for i,p in enumerate(c) if p[2]); c=c[i:]+c[:i]
    on=[];pts=[];off=[]
    on.append((c[0][:2],None)); pts.append(np.array(c[0][:2]))
    for p in c[1:]+[c[0]]:
        if p[2] is None: off.append(p[:2]); continue
        prev=on[-1][0]
        if len(off)==2: pts.extend(bez(prev,off[0],off[1],p[:2]))
        else: pts.append(np.array(p[:2]))
        on.append((p[:2],'c' if len(off)==2 else 'l')); off=[]
    return on,pts[:-1]
def glyph(ch):
    w,cs,comp=ufo.load('u%05X'%ord(ch)); 
    for k in comp:
        w2,cs2,_=ufo.load(k['base']); dx=float(k.get('xOffset',0));dy=float(k.get('yOffset',0))
        cs=cs+[[(x+dx,y+dy,t) for x,y,t in c] for c in cs2]
    ons=[];poly=None
    for c in cs:
        o,p=contour(c); ons.append(o)
        q=Polygon(p).buffer(0)
        poly=q if poly is None else poly.symmetric_difference(q)
    return w,ons,poly
def template(A,B,T,tw=13,k1=.574,p1=.197,p2=.515):
    A,B,T=map(lambda v:np.array(v,float),(A,B,T)); M=(A+B)/2; ax=T-M; L=np.hypot(*ax)
    if L<1: return None
    u=ax/L; h=np.hypot(*(B-A))/2; tw=min(tw,h*.35)
    # keep skew: corners as is
    n=np.array([-u[1],u[0]]); 
    if np.dot(A-M,n)<0: A,B=B,A
    pa=bez(A,M+u*L*p1+n*h*k1,M+u*L*p2+n*tw,T+n*tw)
    pb=bez(B,M+u*L*p1-n*h*k1,M+u*L*p2-n*tw,T-n*tw)
    inn=M+u*h*.11
    return Polygon([A,*pa,*pb[::-1],B,inn]).buffer(0)

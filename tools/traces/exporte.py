"""Applique les retouches, ordonne les clous et écrit data/strokes.json."""
import pickle,json,numpy as np
from retouches import E
R=pickle.load(open('ajuste.pkl','rb')); out={}
for n,r in R.items():
    drop,adds=E.get(n,([],[])); S=r['sol']; new=[s for i,s in enumerate(S) if i not in drop]
    for a in adds:
        if a[0]=='W': p=a[1]; new.append(('w',p,None))
        elif a[0]=='H': new.append(('h',a[1],None))
        elif a[0]=='X': new.append(('w',(S[a[1]][1][0],S[a[1]][1][1],S[a[2]][1][2]),None))
        else:
            i,j=S[a[1]][1],S[a[2]][1]; pts=[i[0],i[1],j[0],j[1]]
            best=max(((p,q) for p in pts for q in pts),key=lambda z:np.hypot(*(np.array(z[0])-z[1])))
            new.append(('w',(best[0],best[1],(np.array(i[2])+j[2])/2),None))
    fin=[]
    for k,p,g in new:
        p=[tuple(round(float(v)) for v in q) for q in p]
        if k=='w':
            # a = left of direction so heads are consistent
            A,B,T=map(np.array,p); u=T-(A+B)/2; c=(B-A)[0]*u[1]-(B-A)[1]*u[0]
            if c<0: p=[p[1],p[0],p[2]]
        fin.append((k,p))
    top=max(max(q[1] for q in p) for _,p in fin)
    def key(s):
        k,p=s; m=((p[0][0]+p[1][0])/2,(p[0][1]+p[1][1])/2) if k=='w' else p[0]
        return m[0]+.45*(top-m[1])
    fin.sort(key=key)
    out[n]={'k':[[k]+[v for q in p for v in q] for k,p in fin]}
json.dump(out,open('../../data/strokes.json','w'),ensure_ascii=False,separators=(',',':'))
print(len(out),'signes,',sum(len(v['k']) for v in out.values()),'empreintes')

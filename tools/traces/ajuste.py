"""Retrouve les clous de chaque signe : on choisit, parmi tous les clous possibles
entre les points du contour, ceux qui expliquent le mieux le bord du dessin."""
import sys,math,pickle
import numpy as np, shapely
from shapely.geometry import Polygon
import contours,osl,plan
from multiprocessing import Pool
def resample(xy,step):
    xy=np.asarray(xy,float); seg=np.hypot(*np.diff(xy,axis=0).T); s=np.r_[0,np.cumsum(seg)]
    n=max(4,int(s[-1]/step)); t=np.linspace(0,s[-1],n,endpoint=False)
    return np.c_[np.interp(t,s,xy[:,0]),np.interp(t,s,xy[:,1])]
def hookpoly(A,N,Q,Q2,bow,ob=0):
    A,N=np.array(A,float),np.array(N,float)
    ax=N-A; ax/=np.hypot(*ax); 
    def side(q):
        q=np.array(q,float); s=abs((q-A)@np.array([-ax[1],ax[0]]))/439; c=26*max(.75,min(1,s*1.4))
        sg=np.sign((q-A)@np.array([-ax[1],ax[0]])); per=np.array([-ax[1],ax[0]])*sg
        d=q+ax*c*.8-per*c*.57
        v=d-N; l=np.hypot(*v); n=np.array([-v[1],v[0]])/l; n*=np.sign(n@(q-A-(N-A)*.5)-0) or 1
        if n@(A-N)<0: n=-n
        m=(d+N)/2+n*l*bow
        w_=q-A; lw=np.hypot(*w_); no=np.array([-w_[1],w_[0]])/lw
        if no@(N-A)<0: no=-no
        o=[A+w_*t+no*lw*ob*4*t*(1-t) for t in (.25,.5,.75)]
        return [*o,q,d,(d+m)/2+n*l*bow*.25,m,(m+N)/2+n*l*bow*.25]
    u=side(Q);w=side(Q2)
    return Polygon([A,*u,N,*w[::-1]])
PROF=[(13,.574,.197,.515),(13,.72,.25,.6),(13,.62,.33,.66),(9,.574,.2,.5),(11,.75,.35,.75),(13,.8,.3,.6)]
def cands(ch):
    w,ons,poly=contours.glyph(ch); fat=poly.buffer(5)
    pts=[];caps=[]
    for o in ons:
        for i,(p,t) in enumerate(o[1:]): pts.append(p)
    P=np.unique(np.round(np.array(pts),1),axis=0)
    # merge very close
    tails=[p for p in P]
    for i in range(len(P)):
        for j in range(i):
            d=np.hypot(*(P[i]-P[j]))
            if d<62: tails.append((P[i]+P[j])/2)
    T=np.array(tails); C=[]
    shapely.prepare(fat)
    for i in range(len(P)):
        for j in range(len(P)):
            if i==j: continue
            a,b=P[i],P[j]; ch_=b-a; L=np.hypot(*ch_)
            if not 50<L<520: continue
            n=np.array([-ch_[1],ch_[0]])/L; M=(a+b)/2
            if not shapely.contains_xy(fat,*(M+n*L*.2)): continue
            v=T-M; D=np.hypot(v[:,0],v[:,1]); ok=(D>L*.75)|((L>280)&(D>L*.45)); ok&=(L<280)|(D<L*1.2)
            cs=np.where(ok,(v@n)/np.maximum(D,1),0); ok&=cs>math.cos(math.radians(13))
            for k in np.nonzero(ok)[0]:
                t=T[k]
                xs=np.linspace(.15,.97,9)[:,None]; q=M+(t-M)*xs
                if not shapely.contains_xy(fat,q[:,0],q[:,1]).all(): continue
                dev=math.degrees(math.acos(min(1,cs[k])))
                u=ch_/L
                for e in (a-u*22+n*4,b+u*22+n*4):
                    if shapely.contains_xy(poly,*e): dev+=34
                for pr in PROF:
                    g=contours.template(a,b,t,*pr)
                    if g is None or g.geom_type!='Polygon': continue
                    C.append(('w',(a,b,t),g,dev))
    for A in P:
        for N in P:
            if not (abs(N[1]-A[1])<9 and 25<N[0]-A[0]<330): continue
            k=N[0]-A[0]
            U=[q for q in P if q[0]-A[0]>k*1.15 and .7<(q[1]-A[1])/(q[0]-A[0])<1.35 and k>.35*(q[0]-A[0])]
            D=[q for q in P if q[0]-A[0]>k*1.15 and .7<(A[1]-q[1])/(q[0]-A[0])<1.35 and k>.35*(q[0]-A[0])]
            for q in U:
                for r in D:
                    x=(q[1]-A[1])/(A[1]-r[1])
                    if not .8<x<1.25: continue
                    for bow,ob in ((0,0),(.05,0),(.05,.03),(.08,.045),(0,.03)):
                        g=hookpoly(A,N,q,r,bow,ob)
                        if g.is_valid: C.append(('h',(A,N,q,r),g,0))
    cp=[]
    for o in ons:
        for i in range(1,len(o)):
            if o[i][1]=='l':
                d=np.hypot(o[i][0][0]-o[i-1][0][0],o[i][0][1]-o[i-1][0][1])
                if 8<d<34: cp+= [np.array(o[i][0]),np.array(o[i-1][0])]
    for N in P:
        for q in cp:
            for r in cp:
                dy=(q[1]-r[1])/2
                if not (40<dy<480 and abs(q[0]-r[0])<.18*dy and abs((q[1]+r[1])/2-N[1])<.14*dy): continue
                x=(q[0]+r[0])/2
                if not .25*dy<x-N[0]<.75*dy: continue
                for sl in (.92,1.0,1.076):
                    A=np.array([x-dy/sl,(q[1]+r[1])/2])
                    if A[0]>N[0]-20 or not shapely.contains_xy(fat,*A): continue
                    for bow,ob in ((.05,.03),(0,0),(.08,.045)):
                        g=hookpoly(A,N,q,r,bow,ob)
                        if g.is_valid: C.append(('h',(A,N,q,r),g,4))
    return w,poly,fat,C
def solve(ch):
    w,poly,fat,C=cands(ch)
    bs=[]
    for g in getattr(poly,'geoms',[poly]):
        for r in [g.exterior,*g.interiors]: bs.append(resample(r.coords,8))
    B=np.concatenate(bs)
    K=[]
    for kind,par,g,dev in C:
        out=resample(g.exterior.coords,8)
        inside=shapely.contains_xy(fat,out[:,0],out[:,1]).mean()
        if inside<.93: continue
        x0,y0=out.min(0)-6;x1,y1=out.max(0)+6
        near=np.nonzero((B[:,0]>x0)&(B[:,0]<x1)&(B[:,1]>y0)&(B[:,1]<y1))[0]
        if len(near)<3: continue
        d=((B[near][:,None]-out[None])**2).sum(-1).min(1)
        cov=np.zeros(len(B),np.float32); cov[near]=np.clip(1.6-np.sqrt(d)/5,0,1)
        K.append((kind,par,g,cov,(1-inside)*len(out),dev,len(out)))
    if not K: return dict(w=w,poly=poly,sol=[],cov=0,B=B,left=B)
    cov=np.array([k[3] for k in K]); pen=np.array([k[4]*1.5+k[5]*.35+3+k[6]*.03 for k in K])
    kd=np.array([k[0]=='w' for k in K]); H=np.array([(np.array(k[1][0])+k[1][1])/2 if k[0]=='w' else k[1][0] for k in K],float)
    Tt=np.array([k[1][2] if k[0]=='w' else k[1][1] for k in K],float); W=np.array([np.hypot(*(np.array(k[1][0])-k[1][1])) if k[0]=='w' else 60 for k in K])
    V=Tt-H; Ln=np.hypot(V[:,0],V[:,1]); V=V/Ln[:,None]
    def confl(i):
        d=H-H[i]; dist=np.hypot(d[:,0],d[:,1]); al=(V@V[i])
        same=(kd==kd[i])&(al>.9)&(dist<.6*np.maximum(W,W[i]))
        # collinear overlap
        along=d@V[i]; perp=np.abs(d@np.array([-V[i][1],V[i][0]]))
        col=kd&kd[i]&(al>.97)&(along>-5)&(along<Ln[i]*.93)&(perp<W[i]*.3)
        along2=-(d*V).sum(1); perp2=np.abs(d[:,0]*V[:,1]-d[:,1]*V[:,0])
        col2=kd&kd[i]&(al>.97)&(along2>-5)&(along2<Ln*.93)&(perp2<W*.3)
        return same|col|col2
    cur=np.zeros(len(B),np.float32); sol=[]
    def gain(sel):
        c=cov[sel].max(0) if sel else np.zeros(len(B),np.float32)
        g=np.maximum(cov-c,0).sum(1)-pen
        for s in sel: g[CF(s)]=-9
        return g
    cc={}
    def CF(s):
        if s not in cc: cc[s]=confl(s)
        return cc[s]
    for it in range(60):
        g=gain(sol); i=int(g.argmax())
        if g[i]<3: break
        sol.append(i)
    for rnd in range(4):
        ch_=False
        for s in list(sol):
            rest=[x for x in sol if x!=s]
            g=gain(rest); i=int(g.argmax())
            if g[i]<3: sol=rest; ch_=True
            elif i!=s: sol=rest+[i]; ch_=True
        if not ch_: break
    cur=cov[sol].max(0)
    return dict(w=w,poly=poly,sol=[K[i][:3] for i in sol],cov=float(cur.mean()),B=B,left=B[cur<.5])
def job(n): return n,solve(osl.sign[n]['g'])
if __name__=='__main__':
    names=[n for u in plan.UNITS for l in u for n in l.split()]
    with Pool() as p: R=dict(p.map(job,names,chunksize=1))
    pickle.dump(R,open('ajuste.pkl','wb'))
    print('  '.join(f"{n}:{len(r['sol'])}/{r['cov']:.2f}" for n,r in R.items()))

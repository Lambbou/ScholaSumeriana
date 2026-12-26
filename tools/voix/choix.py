"""Compare deux séries de sons et garde, pour chacun, la prise la mieux reconnue."""
import sys,json,shutil,soundfile as sf
from multiprocessing import get_context
def f(s):
    from jury import juger; from fabrique import fichier
    r=[]
    for d in sys.argv[2:4]:
        a,sr=sf.read(d+'/'+fichier(s)); n,m,v=juger(a,sr,s); r.append((n+min(m,1.5),float(n),float(m),v))
    return s,r
if __name__=='__main__':
    from fabrique import fichier
    L=[l.split('\t')[0] for l in open(sys.argv[1],encoding='utf8')]
    with get_context('spawn').Pool() as p: R=p.map(f,L,chunksize=6)
    for k in (0,1): print('série',k+1,'note',round(sum(r[k][1] for _,r in R)/len(R),2),'confondus',sum(r[k][2]<0 for _,r in R))
    out={}
    for s,r in R:
        k=int(r[1][0]>r[0][0]); shutil.copy(sys.argv[2+k]+'/'+fichier(s),sys.argv[4]); out[s]=r[k][1:]
    print('retenus : note',round(sum(v[0] for v in out.values())/len(out),2),'confondus',sum(v[1]<0 for v in out.values()))
    json.dump(out,open('retenus.json','w'),ensure_ascii=False)
    for s,(n,m,v) in sorted(out.items(),key=lambda x:x[1][0]+min(x[1][1],1.5))[:30]: print(s,round(n,2),round(m,2),v)

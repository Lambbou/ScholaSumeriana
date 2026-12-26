"""Lecture des glyphes de Noto Sans Cuneiform (sources UFO)."""
import plistlib,xml.etree.ElementTree as ET
D='noto-src/sources/NotoSansCuneiform-Regular.ufo/glyphs/'
c=plistlib.load(open(D+'contents.plist','rb'))
def load(n):
    r=ET.parse(D+c[n]).getroot(); o=r.find('outline')
    w=float(r.find('advance').get('width'))
    return w,([[ (float(p.get('x')),float(p.get('y')),p.get('type')) for p in k.findall('point')] for k in o.findall('contour')] if o is not None else []),[k.attrib for k in (o.findall('component') if o is not None else [])]

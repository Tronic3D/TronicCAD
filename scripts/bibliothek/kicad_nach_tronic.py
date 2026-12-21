"""Wandelt die KiCad-Bibliotheken in einen TronicCAD-Bibliotheksordner um.

Aufruf und Regeln: docs/KI_BAUTEILE_ANLEITUNG.md
"""
import argparse, csv, hashlib, json, math, re, shutil, tarfile, time
from pathlib import Path
from datetime import date
from urllib.request import Request, urlopen
from collections import Counter

PROJECTS = dict(symbols='kicad-symbols', footprints='kicad-footprints', **{'3dmodels':'kicad-packages3d'})
BASE = 'https://gitlab.com/kicad/libraries/'
def fetch(url):
    return urlopen(Request(url,headers={'User-Agent':'TronicCAD-Bibliothekswandler'}),timeout=180)

def latest():
    groups=[]
    for project in PROJECTS.values():
        tags=set()
        page='1'
        while page:
            with fetch(f'https://gitlab.com/api/v4/projects/kicad%2Flibraries%2F{project}/repository/tags?per_page=100&page={page}') as response:
                tags.update(t['name'] for t in json.load(response) if re.fullmatch(r'\d+\.\d+\.\d+',t['name']))
                page=response.headers.get('X-Next-Page')
        groups.append(tags)
    return max(set.intersection(*groups), key=lambda v:tuple(map(int,v.split('.'))))

def download(work,tag,no3d=False):
    work.mkdir(parents=True,exist_ok=True)
    for kind,project in PROJECTS.items():
        if no3d and kind=='3dmodels': continue
        path=work/f'{project}-{tag}.tar.gz'
        if path.is_file(): continue
        tmp=path.with_suffix('.part')
        for attempt in range(4):
            try:
                print('Lade',path,flush=True)
                with fetch(f'{BASE}{project}/-/archive/{tag}/{path.name}') as src,tmp.open('wb') as dst:
                    shutil.copyfileobj(src,dst,1024*1024)
                    if src.headers.get('Content-Length') and dst.tell()!=int(src.headers['Content-Length']):
                        raise ValueError('Unvollständig')
                with tmp.open('rb') as f:
                    if f.read(2)!=b'\x1f\x8b': raise ValueError('Kein gzip-Archiv')
                import gzip
                with gzip.open(tmp) as f:
                    while f.read(4*1024*1024): pass
                tmp.replace(path)
                break
            except Exception as e:
                print(e,flush=True)
                if attempt==3: raise
                time.sleep(3*(attempt+1))

def unpack(work,tag,kind):
    base=work/tag/('step' if kind=='3dmodels' else kind)
    if (base/'.fertig').exists(): return base
    base.mkdir(parents=True,exist_ok=True)
    suffix={'symbols':'.kicad_sym','footprints':'.kicad_mod','3dmodels':('.step','.stp')}[kind]
    with tarfile.open(work/f'{PROJECTS[kind]}-{tag}.tar.gz','r|gz',bufsize=1048576) as archive:
        for member in archive:
            parts=member.name.split('/')
            if not member.isfile() or len(parts)<2 or any(
                p in ('','.','..') or '\\' in p or ':' in p or p.endswith((' ','.')) for p in parts): continue
            if not parts[-1].lower().endswith(suffix) and parts[-1] not in ('LICENSE','LICENSE.md'): continue
            dest=base.joinpath(*parts[1:])
            if not dest.resolve().is_relative_to(base.resolve()): continue
            dest.parent.mkdir(parents=True,exist_ok=True)
            with dest.open('wb') as out: shutil.copyfileobj(archive.extractfile(member),out)
    (base/'.fertig').touch()
    return base

def parse(source):
    stack=[[]]
    for token in re.findall(r'"(?:\\.|[^"\\])*"|[()]|[^\s()"]+',source):
        if token=='(':
            stack[-1].append([])
            stack.append(stack[-1][-1])
        elif token==')': stack.pop()
        else:
            if token.startswith('"'):
                token=re.sub(r'\\(["\\nrt])',lambda m:dict(n='\n',r='\r',t='\t').get(m[1],m[1]),token[1:-1])
            stack[-1].append(token)
    if len(stack)!=1 or len(stack[0])!=1: raise ValueError('Klammern')
    return stack[0][0]

def kids(node,key):
    return (v for v in node if isinstance(v,list) and v and v[0]==key)
def get(node,key):
    return next(kids(node,key),[])
def val(node,key,default=''):
    v=get(node,key)
    return v[1] if len(v)>1 else default
def hidden(n):
    return 'hide' in n or bool(get(n,'hide') and val(n,'hide')!='no')
def nm(v): return round(float(v)*1e6)
def pt(x,y): return dict(x=round(x),y=round(y))
def point(n,sign=1,shift=0): return pt(nm(n[1])+shift,sign*nm(n[2]))
def arc(a,b,c):
    x,y=a.values()
    u,v=b['x']-x,b['y']-y
    w,h=c['x']-x,c['y']-y
    d=2*(u*h-w*v)
    if not d: return dict(type='line',points=[a,b,c])
    i,j=u*u+v*v,w*w+h*h
    x+=(i*h-j*v)/d
    y+=(j*u-i*w)/d
    start,mid,end=[math.degrees(math.atan2(p['y']-y,p['x']-x))%360 for p in (a,b,c)]
    if (mid-start)%360>(end-start)%360: start,end=end,start
    return dict(type='arc',center=pt(x,y),radius=round(math.hypot(a['x']-x,a['y']-y)),
                start_deg=round(start)%360,end_deg=round(end)%360)

def graphic(n,sym,shift,log):
    def p(key): return point(get(n,key),-1 if sym else 1,shift)
    t=n[0].removeprefix('fp_')
    # „background“ tönt nur den Grundkörper (OPV, Gatter) und bleibt ein Umriss.
    filled=val(get(n,'fill'),'type') in ('outline','color') if sym else val(n,'fill') in ('yes','solid')
    if t in ('rect','rectangle'):
        g=dict(type='rect',a=p('start'),b=p('end'))
        if not sym: g['filled']=filled
        return g
    if t=='line': return dict(type='line',points=[p('start'),p('end')])
    if t in ('polyline','poly','bezier'):
        points=[point(q,-1 if sym else 1,shift) for q in kids(get(n,'pts'),'xy')]
        if t=='bezier': log('bezier','Kontrollpunkte verbunden')
        if len(points)<2: return None
        if t=='poly' or (filled and t!='bezier' and len(points)>=3):
            return dict(type='polygon',points=points,filled=filled)
        return dict(type='line',points=points)
    if t=='circle':
        center=p('center')
        r=nm(val(n,'radius')) if sym else round(math.dist(tuple(center.values()),tuple(p('end').values())))
        return dict(type=t,center=center,radius=r,filled=filled)
    if t=='arc': return arc(p('start'),p('mid'),p('end'))
    if t=='text':
        if hidden(n) or (n[0]=='fp_text' and n[1]!='user'): return
        text=n[2 if n[0]=='fp_text' else 1]
        if not text or (not sym and ('$'+'{' in text or text in ('%R','%V'))): return
        if len(text)>100: log('text','Text gekürzt')
        size=nm(val(get(get(n,'effects'),'font'),'size',1.27))
        return dict(type=t,at=p('at'),text=text[:100],**{'size' if sym else 'height':size})

def segments(g,log):
    if g['type']=='line' and len(g['points'])>200:
        log('points','Linie in zusammenhängende Abschnitte aufgeteilt')
        pts=g['points']
        for i in range(0,len(pts)-1,199):
            yield dict(type='line',points=pts[i:i+200])
    else:
        yield g

def bounds(g):
    if 'a' in g: return [g['a'],g['b']]
    if 'points' in g: return g['points']
    if 'at' in g: return [g['at']]
    x,y=g['center'].values()
    r=g['radius']
    a,b=g.get('start_deg',0),g.get('end_deg',360)
    angles=[a,b]+[i for i in range(0,360,90) if b==360 or (i-a)%360<=(b-a)%360]
    return [pt(x+r*math.cos(math.radians(i)),y+r*math.sin(math.radians(i))) for i in angles]


# ---------------------------------------------------------------- Flächen
STEP=10  # Grad je Abschnitt eines Bogens

def turn(p,angle):
    """Dreht gegen den Uhrzeigersinn (Y zeigt nach unten), wie KiCad ein Pad."""
    a=math.radians(angle)
    return (p[0]*math.cos(a)+p[1]*math.sin(a),-p[0]*math.sin(a)+p[1]*math.cos(a))

def bow(center,r,start,sweep):
    """Punkte auf einem Bogen, Winkel in Grad, beide Enden dabei."""
    steps=max(1,math.ceil(abs(sweep)/STEP-1e-9))
    return [(center[0]+r*math.cos(math.radians(start+sweep*i/steps)),
             center[1]+r*math.sin(math.radians(start+sweep*i/steps))) for i in range(steps+1)]

def capsule(a,b,r):
    if math.dist(a,b)<1: return bow(a,r,0,360)[:-1]
    d=math.degrees(math.atan2(b[1]-a[1],b[0]-a[0]))
    return bow(b,r,d-90,180)+bow(a,r,d+90,180)

def band(center,r,width,start,sweep):
    """Ein Bogen mit Strichbreite und runden Enden; lange Bögen in Teilen."""
    parts=math.ceil(abs(sweep)/170)
    step=sweep/parts
    h=min(width/2,r)
    out=[]
    for i in range(parts):
        s,e=start+i*step,start+(i+1)*step
        shape=bow(center,r+h,s,step)
        end=(center[0]+r*math.cos(math.radians(e)),center[1]+r*math.sin(math.radians(e)))
        sign=1 if step>0 else -1
        shape+=bow(end,h,e,180*sign)[1:-1]
        if r-h>1: shape+=bow(center,r-h,e,-step)
        else: shape.append(center)
        begin=(center[0]+r*math.cos(math.radians(s)),center[1]+r*math.sin(math.radians(s)))
        shape+=bow(begin,h,s+180,180*sign)[1:-1]
        out.append(shape)
    return out

def through(a,m,b):
    """Mittelpunkt, Radius, Startwinkel und Weg eines Bogens durch drei Punkte."""
    u,v=m[0]-a[0],m[1]-a[1]
    w,h=b[0]-a[0],b[1]-a[1]
    d=2*(u*h-w*v)
    if abs(d)<1e-6: return None
    i,j=u*u+v*v,w*w+h*h
    c=(a[0]+(i*h-j*v)/d,a[1]+(j*u-i*w)/d)
    s,t,e=[math.degrees(math.atan2(p[1]-c[1],p[0]-c[0])) for p in (a,m,b)]
    sweep=(e-s)%360
    if (t-s)%360>sweep: sweep-=360
    return c,math.dist(a,c),s,sweep

def area2(p): return sum(a[0]*b[1]-b[0]*a[1] for a,b in zip(p,p[1:]+p[:1]))

def tidy(p):
    """Ganze Nanometer, ohne wiederholte Punkte."""
    out=[]
    for x,y in p:
        q=(round(x),round(y))
        if not out or q!=out[-1]: out.append(q)
    while len(out)>1 and out[0]==out[-1]: out.pop()
    return out

def crossing(a,b,c,d):
    def side(p,q,r):
        v=(q[0]-p[0])*(r[1]-p[1])-(q[1]-p[1])*(r[0]-p[0])
        return (v>0)-(v<0)
    def on(p,q,r): return min(p[0],q[0])<=r[0]<=max(p[0],q[0]) and min(p[1],q[1])<=r[1]<=max(p[1],q[1])
    w,x,y,z=side(a,b,c),side(a,b,d),side(c,d,a),side(c,d,b)
    return (w!=x and y!=z) or (w==0 and on(a,b,c)) or (x==0 and on(a,b,d)) or (y==0 and on(c,d,a)) or (z==0 and on(c,d,b))

def simple(p):
    """Dieselbe Prüfung wie in TronicCAD: drei Punkte, Fläche, keine Berührung mit sich selbst."""
    n=len(p)
    if n<3 or area2(p)==0: return False
    return not any(crossing(p[i],p[(i+1)%n],p[j],p[(j+1)%n])
                   for i in range(n) for j in range(i+2,n) if not (i==0 and j==n-1))

def triangles(p):
    """Zerlegt auch ein Vieleck, das sich selbst berührt (Loch mit Zuleitung); None, wenn es sich kreuzt."""
    p=list(p) if area2(p)>0 else list(reversed(p))
    cross=lambda a,b,c:(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
    out=[]
    while len(p)>2:
        for i in range(len(p)):
            a,b,c=p[i-1],p[i],p[(i+1)%len(p)]
            t=cross(a,b,c)
            if t==0 or (t>0 and not any(q not in (a,b,c) and cross(a,b,q)>=0 and cross(b,c,q)>=0 and cross(c,a,q)>=0 for q in p)):
                if t: out.append([a,b,c])
                del p[i]
                break
        else: return None
    return out

def grown(p,r):
    """Vieleck, dessen Rand um r nach außen rückt, mit runden Ecken; None, wenn das nicht sauber geht."""
    if area2(p)<0: p=list(reversed(p))
    n=len(p)
    def normal(i):
        a,b=p[i%n],p[(i+1)%n]
        return math.degrees(math.atan2(a[0]-b[0],b[1]-a[1]))
    out=[]
    for i in range(n):
        s,e=normal(i-1),normal(i)
        sweep=(e-s+180)%360-180
        if sweep>=0: out+=bow(p[i],r,s,sweep)
        else:
            m=math.radians(s+sweep/2)
            k=r/math.cos(math.radians(sweep/2))
            out.append((p[i][0]+k*math.cos(m),p[i][1]+k*math.sin(m)))
    out=tidy(out)
    return out if simple(out) and area2(out)>area2(p) else None

def primitive(n,log):
    """Kupferflächen einer Teilform eines zusammengesetzten Pads, in Nanometern um die Padmitte."""
    t=n[0].removeprefix('gr_')
    def p(key): return tuple(nm(v) for v in get(n,key)[1:3])
    width=nm(val(n,'width',None) or val(get(n,'stroke'),'width',0))
    r=width/2
    fill=val(n,'fill',None)
    filled=fill in ('yes','solid') or (fill is None and width==0)
    def edges(points): return [capsule(a,b,r) for a,b in zip(points,points[1:]+points[:1])] if r else []
    if t=='line': return [capsule(p('start'),p('end'),r)] if r else []
    if t=='circle':
        c=p('center')
        radius=math.dist(c,p('end'))
        if filled or radius<=r: return [bow(c,radius+r,0,360)[:-1]]
        return band(c,radius,width,0,360)
    if t=='arc':
        if not get(n,'mid'): raise ValueError('Bogen ohne Punkt auf der Kurve')
        a,m,b=p('start'),p('mid'),p('end')
        found=through(a,m,b)
        if not r: return []
        return band(*found[:2],width,*found[2:]) if found else [capsule(a,b,r)]
    if t=='rect':
        (x0,y0),(x1,y1)=p('start'),p('end')
        points=[(x0,y0),(x1,y0),(x1,y1),(x0,y1)]
    elif t=='poly':
        points=[]
        for q in get(n,'pts')[1:]:
            if q[0]=='xy': points.append((nm(q[1]),nm(q[2])))
            elif q[0]=='arc':
                a,m,b=[tuple(nm(v) for v in get(q,k)[1:3]) for k in ('start','mid','end')]
                found=through(a,m,b)
                points+=bow(*found) if found else [a,b]
        if fill is None: filled=True
    else:
        log('customPad',f'Teilform {t} entfallen')
        return []
    points=tidy(points)
    if not filled: return edges(points)
    if len(points)<3: return edges(points)
    if r:
        bigger=grown(points,r)
        if bigger: return [bigger]
    return [points]+edges(points)

def clean(shapes,log):
    """Nur Vielecke, die TronicCAD annimmt."""
    out=[]
    for shape in shapes:
        shape=tidy(shape)
        if simple(shape): out.append(shape)
        else:
            parts=triangles(shape) if len(shape)>2 else []
            if parts is None:
                log('customPad','Teilfläche kreuzt sich selbst und entfällt')
                continue
            out+=[q for q in parts if simple(q)]
    return out

def corners(w,h,tx,ty):
    return [(-(w/2-tx/4),-(h/2-ty/4)),(w/2-tx/4,-(h/2+ty/4)),(w/2+tx/4,h/2+ty/4),(-(w/2+tx/4),h/2-ty/4)]

def rounded(w,h,r,cut={}):
    """Rechteck mit Radius r; Ecken in cut sind stattdessen um den Betrag abgeschrägt."""
    out=[]
    for name,sx,sy,start in (('bottom_right',1,1,0),('bottom_left',-1,1,90),('top_left',-1,-1,180),('top_right',1,-1,270)):
        c=cut.get(name,0)
        x,y=sx*w/2,sy*h/2
        if c:
            pair=[(x-sx*c,y),(x,y-sy*c)]
            out+=pair if sx*sy<0 else pair[::-1]
        elif r: out+=bow((x-sx*r,y-sy*r),r,start,90)
        else: out.append((x,y))
    return out

def depth(points):
    """Abstand des Ursprungs vom Rand, negativ außerhalb."""
    best=math.inf
    inside=False
    for a,b in zip(points,points[1:]+points[:1]):
        d=(b[0]-a[0],b[1]-a[1])
        l=d[0]*d[0]+d[1]*d[1]
        t=max(0,min(1,-(a[0]*d[0]+a[1]*d[1])/l)) if l else 0
        best=min(best,math.hypot(a[0]+t*d[0],a[1]+t*d[1]))
        if (a[1]>0)!=(b[1]>0) and 0<(b[0]-a[0])*(0-a[1])/(b[1]-a[1])+a[0]: inside=not inside
    return best if inside else -best

def upright(w,h,tx,ty,angle):
    """Winkel (Tausendstel Grad) auf höchstens 45 Grad bringen; ganze Vierteldrehungen gehen in die Seiten."""
    angle=(angle+180000)%360000-180000
    quarters=(abs(angle)+44999)//90000*(1 if angle>0 else -1)
    angle-=quarters*90000
    for _ in range(quarters%4): w,h,tx,ty=h,w,ty,-tx
    return w,h,tx,ty,angle

def plain(n,log):
    """Lage, Größe, Form und weitere Flächen eines Pads, ohne Bohrung."""
    shape=n[3]
    at=get(n,'at')
    turned=float(at[3]) if len(at)>3 else 0.0
    w,h=map(nm,get(n,'size')[1:3])
    x,y=nm(at[1]),nm(at[2])
    corner=tx=ty=0
    extra=[]
    if shape=='custom':
        for node in kids(n,'primitives'):
            for q in node[1:]: extra+=primitive(q,log)
        shape=val(get(n,'options'),'anchor','circle')
    if shape=='roundrect':
        corner=round(min(w,h)*min(.5,max(0,float(val(n,'roundrect_rratio',.25)))))
        cut=get(n,'chamfer')[1:]
        by=round(min(w,h)*float(val(n,'chamfer_ratio',0)))
        if cut and by:
            # Das Rechteck bleibt innerhalb der Schrägen, die genaue Form kommt als Fläche dazu.
            extra.append(rounded(w,h,corner,dict.fromkeys(cut,by)))
            inset=2*max(by,corner)
            if w-inset>=h-inset: w-=inset
            else: h-=inset
            if min(w,h)<=0: w=h=max(1,round(min(map(nm,get(n,'size')[1:3]))/4))
            corner=0
        shape='rect'
    elif shape=='trapezoid':
        dx,dy=map(nm,(get(n,'rect_delta') or [0,0,0])[1:3])
        tx,ty=2*dy,-2*dx
        shape='rect'
    shape={'rect':'rect','circle':'round','oval':'oblong'}[shape]
    if shape=='round': h=w
    if shape=='oblong' and w==h: shape='round'
    offset=get(get(n,'drill'),'offset')
    if offset:
        ox,oy=nm(offset[1]),nm(offset[2])
        if n[2] in ('smd','connect'):
            dx,dy=turn((ox,oy),turned)
            x,y=round(x+dx),round(y+dy)
        elif ox or oy:
            # Die Fläche sitzt neben der Bohrung: eine runde Grundform um die Bohrung, die genaue Form als Fläche.
            if shape=='rect': outline=corners(w,h,tx,ty) if tx or ty else rounded(w,h,corner)
            else: outline=rounded(w,h,min(w,h)/2)
            outline=[(px+ox,py+oy) for px,py in outline]
            extra.append(outline)
            room=depth(outline)
            shape,corner,tx,ty='round',0,0,0
            w=h=round(2*room) if room>0 else 1000
    extra=clean([[turn(q,turned) for q in e] for e in extra],log)
    angle=0 if shape=='round' else round(-turned*1000)
    w,h,tx,ty,angle=upright(w,h,tx,ty,angle)
    result=dict(at=pt(x,y),size=pt(w,h),shape=shape)
    for key,value in (('corner',corner),('taper_x',tx),('taper_y',ty),('angle',angle)):
        if value: result[key]=value
    if extra: result['extra']=[[pt(*q) for q in e] for e in extra]
    if len(extra)>64 or any(len(e)>500 for e in extra): raise ValueError('Zusammengesetztes Pad zu umfangreich')
    return result,round(-turned*1000)

def pad(n,log):
    number,kind=n[1:3]
    shape,angle=plain(n,log)
    result=dict(number=number,**shape,drill=None,plated=kind!='np_thru_hole')
    if kind in ('smd','connect'):
        layers=get(n,'layers')
        if 'B.Cu' in layers and 'F.Cu' not in layers: result['back']=True
        if kind=='connect' or not {'F.Paste','B.Paste','*.Paste'}.intersection(layers): result['paste']=False
    else:
        drill=get(n,'drill')
        if drill[1]=='oval':
            sides=[nm(v) for v in drill[2:4] if not isinstance(v,list)]
            if len(sides)<2: sides*=2
            result['drill']=min(sides)
            if sides[0]!=sides[1]:
                log('slot','Langloch: Bohrung mit der kleineren Breite, Maße in slot')
                result['slot']=dict(size=pt(*sides),angle=angle)
        else: result['drill']=nm(drill[1])
        if kind=='np_thru_hole': result['number']=''
    return result

def footprint(root,log):
    pads=[]
    openings=[]
    graphics=[]
    corners=[]
    for i,n in enumerate(kids(root,'pad')):
        layers=get(n,'layers')[1:]
        if n[2]!='np_thru_hole' and not any(isinstance(v,str) and v.endswith('.Cu') for v in layers):
            log('padNoCopper',f'Pad {i+1} ohne Kupferlage als Öffnung notiert ({" ".join(layers)})')
            shape,_=plain(n,log)
            for layer in ('paste','mask'):
                for side in 'FB':
                    if f'{side}.{layer.title()}' in layers or '*.'+layer.title() in layers:
                        openings.append(dict(layer=layer,**shape,**(dict(back=True) if side=='B' else {})))
            continue
        p=pad(n,log)
        if p['drill'] and any(q['drill'] and q['at']==p['at'] and q['number']==p['number'] for q in pads):
            log('padTwice',f'Pad {p["number"]}: zweite Bohrung an derselben Stelle weggelassen')
            continue
        pads.append(p)
    if not pads: raise ValueError(f'{len(pads)} Pads')
    for n in root:
        if not isinstance(n,list) or not (n[0].startswith('fp_') or n[0]=='text'): continue
        layer={'F.SilkS':'silk','F.Fab':'fab','F.CrtYd':'courtyard'}.get(val(n,'layer'))
        if not layer: continue
        g=graphic(n,False,0,log)
        if not g: continue
        for shape in segments(g,log):
            graphics.append(dict(layer=layer,width=nm(val(get(n,'stroke') or n,'width',.12)),shape=shape))
        if layer=='courtyard': corners.extend(bounds(g))
    if not corners:
        for p in pads:
            reach=[(0,0)]+[tuple(q.values()) for e in p.get('extra',[]) for q in e]
            half=(p['size']['x']/2,p['size']['y']/2)
            if p.get('angle'): half=(math.hypot(*half),)*2
            for s,f in ((-1,min),(1,max)):
                corners.append({k:round(p['at'][k]+f(s*half[i],f(q[i] for q in reach))+s*250000) for i,k in enumerate('xy')})
    box=[{k:f(p[k] for p in corners) for k in 'xy'} for f in (min,max)]
    result=dict(pads=pads,graphics=graphics,courtyard=box,silk=[],body=[])
    if openings: result['openings']=openings
    return result

GRID=1270000
def pin(n,shift,flags,log):
    at=get(n,'at')
    direction={0:'right',90:'up',180:'left',270:'down'}[float(at[3])%360]
    pos=point(at,-1,shift)
    length=nm(val(n,'length'))
    name=val(n,'name')
    if len(name)>40: log('pinName','Pinname gekürzt')
    kind={'no_connect':'not_connected','free':'passive','unspecified':'passive'}.get(n[1],n[1])
    p=dict(number=val(n,'number'),name='' if name=='~' else name[:40],kind=kind,at=pos,
           direction=direction,length=length,**flags)
    if n[2] in 'inverted clock inverted_clock input_low output_low falling_edge non_logic'.split(): p['style']=n[2]
    return p

def drawing(items,flags,log):
    """Grafik und Pins eines Teils um seinen eigenen Ursprung."""
    pins={}
    graphics=[]
    for n in items:
        if not isinstance(n,list): continue
        if n[0]=='pin':
            p=pin(n,0,flags,log)
            pins.setdefault(p['number'],p)
        else:
            g=graphic(n,True,0,log)
            if g: graphics.extend(segments(g,log))
    return dict(graphics=graphics,pins=list(pins.values()))

def letters(i):
    out=''
    while i:
        i,r=divmod(i-1,26)
        out=chr(65+r)+out
    return out

def parts(styles,flags,locked,log):
    """Die Teile eines Symbols einzeln; leer, wenn es nur eine Darstellung hat."""
    quiet=lambda *args:None
    def items(i,style): return [n for u in (0,i) for s in (0,style) for n in styles.get((u,s),[])]
    both=any(s==2 for _,s in styles)
    found=[]
    for i in sorted({u for u,_ in styles if u} or {1}):
        one=drawing(items(i,1),flags,quiet)
        if not one['pins']:
            log('unitNoPins',f'Teil {i} ohne Pins nur im Gesamtsymbol')
            continue
        unit=dict(name=letters(len(found)+1),**one)
        if both and (styles.get((i,2)) or styles.get((0,2))):
            other=drawing(items(i,2),flags,quiet)
            if {p['number'] for p in other['pins']}=={p['number'] for p in one['pins']}: unit['alternate']=other
            else: log('deMorganPins',f'Teil {i}: zweite Darstellung hat andere Pins und entfällt')
        found.append(unit)
    if len(found)<2 and not any('alternate' in u for u in found): return []
    if not locked:
        groups={}
        for u in found:
            groups.setdefault(json.dumps([sorted((p['kind'],p['name'],p['at']['x'],p['at']['y']) for p in u['pins'])]),[]).append(u)
        for number,group in enumerate((g for g in groups.values() if len(g)>1),1):
            for u in group: u['swap_group']=number
    return found

def symbol(root,allsyms,name,refs,log):
    chain=[]
    while True:
        if any(n is root for n in chain): raise ValueError('Zyklisches extends')
        chain.append(root)
        if not get(root,'extends'): break
        root=allsyms[val(root,'extends')]
    props={}
    for node in reversed(chain):
        for p in kids(node,'property'):
            props['Description' if p[1]=='ki_description' else p[1]]=p[2]
    flags={'hide_'+k:hidden(next((get(n,'pin_'+k+'s') for n in chain if get(n,'pin_'+k+'s')),[])) for k in ('number','name')}
    power=any(get(n,'power') for n in chain)
    units={}
    styles={}
    for unit in kids(root,'symbol'):
        _,idx,style=unit[1].rsplit('_',2)
        styles.setdefault((int(idx),int(style)),[]).extend(unit[2:])
        if style!='2': units.setdefault(int(idx),[]).extend(unit[2:])
    single=parts(styles,flags,'ki_locked' in props,log)
    if len(set(units)-{0})>1: log('unitsSideBySide',f'Einheiten nebeneinander, dazu {len(single)} Teile einzeln')
    graphics=[]
    pins={}
    shift=0
    for idx,items in sorted(units.items()):
        coords=[]
        for n in items:
            if not isinstance(n,list): continue
            if n[0]=='pin':
                p=pin(n,shift,flags,log)
                k=p['number']
                if not k or len(k)>16: raise ValueError('Pinnummer ungültig')
                if k in pins:
                    log('pinTwice',k)
                    continue
                pins[k]=p
                coords.append(p['at'])
            else:
                g=graphic(n,True,shift,log)
                if g:
                    graphics.extend(segments(g,log))
                    coords.extend(bounds(g))
        if idx and coords:
            xs=[p['x'] for p in coords]
            shift+=GRID*(4+round((max(xs)-min(xs))/GRID))
    if not pins: raise ValueError(f'{len(pins)} Pins')
    ds=props.get('Datasheet','')
    target=props.get('Footprint','')
    fp=None
    if target and not power:
        if target in refs and pins.keys()<=refs[target][1]: fp=refs[target][0]
        else: log('footprintMissing',target+' fehlt oder Pinnummern passen nicht')
    keywords=' '.join(props.get('ki_keywords','').splitlines())
    filters=props.get('ki_fp_filters','').split()
    if len(keywords)>200 or len(filters)>16 or any(len(f)>64 for f in filters): log('metadata','Suchangaben gekürzt')
    part=dict(footprint=fp,model_3d=None,manufacturer='',part_number='',limits=[],
              keywords=keywords[:200],footprint_filters=[f[:64] for f in filters[:16]],
              datasheet=ds if ds.startswith('https://') else None)
    if single and {p['number'] for u in single for p in u['pins']}!=set(pins):
        log('unitPins','Teile und Gesamtsymbol haben verschiedene Pins, Teile entfallen')
        single=[]
    result=dict(category='custom',kind='supply_port' if power else 'part',
                reference_prefix=props.get('Reference','').replace('?','') or 'U',
                default_value=props.get('Value') or name,description=props.get('Description',''),
                graphics=graphics,pins=list(pins.values()),part=part)
    if single: result['units']=single
    return result


def model_index(root):
    models={}
    for path in sorted(root.glob('*.3dshapes/*')):
        if path.suffix.lower() in ('.step','.stp'):
            models[(path.parent.name+'/'+path.stem).casefold()]=path
    return models

def step_reference(model,models,folder,copied,issue):
    def xyz(key,default):
        values=tuple(map(float,get(get(model,key),'xyz')[1:])) or default
        if len(values)!=3 or not all(map(math.isfinite,values)):
            raise ValueError('Ungültiger Vektor '+key)
        return values
    path=model[1].replace('\\','/')
    key='/'.join(path.split('/')[-2:]).rsplit('.',1)[0].casefold()
    source=models.get(key)
    if source is None: return issue('modelMissing',path)
    scale=xyz('scale',(1.,1.,1.))
    if len(set(scale))!=1:
        return issue('modelScaled',path)
    rotate=xyz('rotate',(0.,0.,0.))
    offset=xyz('offset',(0.,0.,0.))
    name=source.stem+'.step'
    if name.casefold() in copied:
        prev=copied[name.casefold()]
        if prev!=source and prev.read_bytes()!=source.read_bytes():
            return issue('modelCollision',path)
        name=prev.stem+'.step'
    else:
        if source.stat().st_size>256*1024*1024: return issue('modelTooLarge',path)
        raw=source.read_bytes()
        if b'ISO-10303-21;' not in raw[:256]: return issue('modelInvalid',path)
        (folder/name).write_bytes(raw)
        copied[name.casefold()]=source
    result=dict(file=name,scale=scale[0],z_offset=0.0,offset=list(offset))
    if any(rotate): result['rotate']=list(rotate)
    return result

def filename(name):
    s=re.sub(r'[\\/:*?"<>|\x00-\x1f]','_',name).rstrip(' .')
    if not s or re.match(r'(?i)^(con|prn|aux|nul|com\d|lpt\d)(\.|$)',s): s='_'+s
    return s

def unique(lib,raw,used):
    name=raw
    i=0
    while True:
        if len(name)>80:
            name=name[:71]+'_'+hashlib.sha1((lib+':'+raw+('' if i<2 else str(i))).encode()).hexdigest()[:8]
        key=filename(name).casefold()
        if key not in used: return name,key
        i+=1
        name=raw+'__'+lib+('' if i==1 else str(i))

def save(path,data):
    path.write_text(json.dumps(data,ensure_ascii=False,allow_nan=False,separators=(',',':')),encoding='utf8')

def convert(work,tag,target,no3d=False):
    start=time.monotonic()
    sources={k:unpack(work,tag,k) for k in PROJECTS if k!='3dmodels' or not no3d}
    report=target.with_name(target.name+'-Protokoll')
    for folder in (target,report):
        folder.mkdir(parents=True,exist_ok=True)
        if any(folder.iterdir()) and not (folder/'.tronic-wandler').is_file():
            raise ValueError(f'Ordner bereits belegt: {folder}')
        (folder/'.tronic-wandler').touch()
    for folder in ('symbols','footprints','3dmodels','datasheets','LIZENZEN'):
        (target/folder).mkdir(exist_ok=True)
    for folder,pattern in [('symbols','*.tronicsym'),('footprints','*.tronicfp'),('3dmodels','*.step'),('LIZENZEN','*-LICENSE.md')]:
        for old in (target/folder).glob(pattern): old.unlink()
    lic='CC BY-SA 4.0'
    author='KiCad Libraries Team'
    for k,path in sources.items():
        src=next(p for p in (path/'LICENSE.md',path/'LICENSE') if p.is_file())
        shutil.copyfile(src,target/'LIZENZEN'/(k+'-LICENSE.md'))
    origin=f'# {author} · {lic}\n\nTag {tag}, {date.today()}, umgewandelt in das TronicCAD-Format; Änderungen siehe Protokoll\n\n'
    (target/'LIZENZEN'/'HERKUNFT.md').write_text(origin+'\n'.join('- '+BASE+PROJECTS[k] for k in sources),encoding='utf8')
    save(target/'tronic-library.json',dict(format='troniclibraryfolder',format_version=1,name='Basisbibliothek '+tag,
        description=f'Symbole, Footprints und 3D-Modelle, umgewandelt aus den KiCad-Bibliotheken {tag} ({lic}, {author})',license=lic))
    files=[(report/(name+'.csv')).open('w',newline='',encoding='utf8') for name in ('zuordnung','aenderungen','ausgelassen')]
    mapping,changes,skipped=[csv.writer(f,delimiter=';').writerow for f in files]
    head=['Art','KiCad-Bibliothek','KiCad-Name']
    mapping(head+['TronicCAD-id'])
    for writer in (changes,skipped): writer(head+['Kennung','Erklärung'])
    good,bad=Counter(),Counter()
    def skip(info,code,why):
        bad[info[0]]+=1
        skipped([*info,code,str(why)])
    def progress(lib):
        print(lib,'umgewandelt',dict(good),'ausgelassen',dict(bad),flush=True)
    refs={}
    copied={}
    models=model_index(sources['3dmodels']) if not no3d else {}
    linked=0
    for kind in ('footprint','symbol'):
        used=set()
        isfp=kind=='footprint'
        paths=sources[kind+'s'].rglob('*.kicad_mod' if isfp else '*.kicad_sym')
        last=None
        for path in sorted(paths,key=lambda p:(p.parent.stem,p.stem)):
            lib=path.parent.stem if isfp else path.parent.stem if path.parent.suffix=='.kicad_symdir' else path.stem
            if lib!=last:
                progress(lib)
                last=lib
            try:
                root=parse(path.read_text(encoding='utf-8-sig'))
                entries={path.stem:root} if isfp else {n[1]:n for n in kids(root,'symbol')}
            except Exception as e:
                skip((kind,lib,path.stem),'parse',e)
                continue
            for raw,node in entries.items():
                info=(kind,lib,raw)
                def log(code,msg): changes([*info,code,msg])
                name,key=unique(lib,raw,used)
                stem=filename(name)
                ident='own:'+name
                dest=target/(kind+'s')/(stem+('.tronicfp' if isfp else '.tronicsym'))
                try:
                    obj=footprint(node,log) if isfp else symbol(node,entries,name,refs,log)
                except Exception as e:
                    skip(info,'invalid',e)
                    continue
                if name!=raw: log('rename',name)
                used.add(key)
                obj.update(name=name,id=ident,provenance=dict(source=f'KiCad-Bibliothek {lib}:{raw}, Tag {tag}, umgewandelt',
                           author=author,license=lic,reviewed=False))
                wrapper=dict(format='tronic'+kind,format_version=1,**{kind:obj})
                mapping([*info,ident])
                good[kind]+=1
                if isfp:
                    refs[lib+':'+raw]=(ident,{p['number'] for p in obj['pads']})
                    model=next((m for m in kids(node,'model') if not hidden(m)),None)
                    if model and not no3d:
                        def issue(code,why):
                            skip(('model',lib,raw),code,why)
                            log(code,why)
                        try:
                            link=step_reference(model,models,target/'3dmodels',copied,issue)
                        except (ValueError,OSError) as exc:
                            issue('modelInvalid',str(exc))
                            link=None
                        if link:
                            wrapper['model']=link
                            good['model']=len(copied)
                            linked+=1
                save(dest,wrapper)
    for f in files: f.close()
    summary=f'Tag {tag}, {date.today()}\n'+''.join(f'{k}: {good[k]} umgewandelt, {bad[k]} ausgelassen\n' for k in ('symbol','footprint','model'))
    summary+=f'{linked} Footprints mit STEP-Verweis. Modellzahlen zählen eindeutige Dateien und ausgelassene Verweise.\n'
    summary+=f'Laufzeit {time.monotonic()-start:.1f} s\n'
    (report/'zusammenfassung.txt').write_text(summary,encoding='utf8')
    print(summary)

if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('--tag')
    parser.add_argument('--ziel',required=True,type=Path)
    parser.add_argument('--arbeitsordner',type=Path,default=Path('Archive'))
    parser.add_argument('--ohne-3d',action='store_true')
    args=parser.parse_args()
    version=args.tag or latest()
    if not re.fullmatch(r'\d+\.\d+\.\d+',version): parser.error('Ungültiger Tag')
    download(args.arbeitsordner,version,args.ohne_3d)
    convert(args.arbeitsordner,version,args.ziel,args.ohne_3d)


"""Prüft die erzeugte Bibliothek ohne TronicCAD."""
from pathlib import Path
import json, sys, math, csv
from concurrent.futures import ThreadPoolExecutor

def read_file(f):
    return f, f.read_bytes()

def check_step(args):
    p,original=args
    b=p.read_bytes()
    assert 0<len(b)<=256*1024*1024 and b'ISO-10303-21;' in b[:256] and b'END-ISO-10303-21;' in b[-1024:],p
    if original is not None: assert b==original.read_bytes(),p

from collections import Counter

def check_placements(root,source):
    """Zuordnung und Platzierung unabhängig vom erzeugten Modellnamen prüfen."""
    from kicad_nach_tronic import filename
    table=root.with_name(root.name+'-Protokoll')/'zuordnung.csv'
    with table.open(encoding='utf8',newline='') as stream:
        paths={filename(key[4:]):source.parent/'footprints'/(lib+'.pretty')/(raw+'.kicad_mod')
               for kind,lib,raw,key in csv.reader(stream,delimiter=';') if kind=='footprint'}
    return paths

def compare_source(model,pads,source):
    from kicad_nach_tronic import parse,kids,hidden,get
    root=parse(source)
    positions={}
    found=set()
    unnumbered=Counter()
    skipped=0
    for pad in kids(root,'pad'):
        hole=pad[2]=='np_thru_hole'
        if not hole and not any(str(v).rsplit('.',1)[-1]=='Cu' for v in get(pad,'layers')[1:]):
            skipped+=1
            continue
        xy=tuple(round(float(v)*1_000_000) for v in get(pad,'at')[1:3])
        if pad[2] in ('smd','connect') and get(get(pad,'drill'),'offset'): xy=None
        if hole or not pad[1]: unnumbered[xy]+=1
        else: positions.setdefault(pad[1],set()).add(xy)
    for number,xy in pads:
        if number:
            assert xy in positions[number] or None in positions[number]
            found.add((number,xy))
        else: unnumbered[xy]-=1
    # Jede Lage jedes Anschlusses ist da, auch bei mehreren Pads gleicher Nummer.
    assert all(xy is None or (number,xy) in found for number,places in positions.items() for xy in places)
    assert not any(unnumbered.values())
    if model is None: return skipped
    node=next(m for m in kids(root,'model') if not hidden(m))
    assert Path(node[1]).stem.casefold()==Path(model['file']).stem.casefold()
    def vector(attr,default):
        return list(map(float,get(get(node,attr),'xyz')[1:])) or [default]*3
    assert vector('offset',0)==model['offset']
    assert vector('scale',1)==[model['scale']]*3
    angles=vector('rotate',0)
    assert angles==model.get('rotate',[0]*3) and ('rotate' in model)==any(angles)
    return skipped

def check_pad(pad):
    """Die Grenzen, die TronicCAD beim Einlesen prüft."""
    from kicad_nach_tronic import simple
    w,h=pad['size'].values()
    assert type(w)==type(h)==int and min(w,h)>0
    assert 0<=pad.get('corner',0)<=min(w,h)//2
    assert abs(pad.get('taper_x',0))<2*w and abs(pad.get('taper_y',0))<2*h and abs(pad.get('angle',0))<=45000
    assert pad['drill'] is None or pad['drill']>0
    assert len(pad.get('extra',[]))<=64
    for polygon in pad.get('extra',[]):
        assert len(polygon)<=500 and simple([tuple(p.values()) for p in polygon])

def check_units(obj):
    """Die Teile haben zusammen genau die Pins des Symbols, jedes an derselben Stelle wie dort."""
    units=obj.get('units')
    if units is None: return 0
    whole={p['number']:p for p in obj['pins']}
    assert units and len({u['name'] for u in units})==len(units)
    assert {p['number'] for u in units for p in u['pins']}==set(whole)
    for unit in units:
        numbers=[p['number'] for p in unit['pins']]
        assert numbers and len(set(numbers))==len(numbers)
        if 'alternate' in unit: assert {p['number'] for p in unit['alternate']['pins']}==set(numbers)
        own=[p for p in unit['pins'] if sum(p['number']==q['number'] for u in units for q in u['pins'])==1]
        shifts={(whole[p['number']]['at']['x']-p['at']['x'],whole[p['number']]['at']['y']-p['at']['y']) for p in own}
        assert len(shifts)<=1 and all(y==0 for _,y in shifts)
    return 1

def check(root,source=None):
    counts=Counter()
    refs={}
    models=set()
    placements=check_placements(root,source) if source else {}
    links=[]
    assert json.loads((root/'tronic-library.json').read_text(encoding='utf8'))['format']=='troniclibraryfolder'
    for kind,ext in [('footprint','tronicfp'),('symbol','tronicsym')]:
        ids=set()
        with ThreadPoolExecutor(12) as pool:
            reads=pool.map(read_file,(root/(kind+'s')).glob('*.'+ext))
        for f,raw in reads:
            try:
                data=json.loads(raw)
                assert data['format']=='tronic'+kind and data['format_version']==1
                obj=data[kind]
                key=obj['id']
                assert key=='own:'+obj['name'] and len(obj['name'])<=80 and key not in ids
                ids.add(key)
                assert obj['provenance']['reviewed'] is False
                nums=set()
                isfp=kind=='footprint'
                items=obj['pads' if isfp else 'pins']
                assert items
                for item in items:
                    n=item['number']
                    assert isfp or (n and n not in nums)
                    nums.add(n)
                    for x in item['at'].values():
                        assert type(x)==int
                    if isfp: check_pad(item)
                    else: assert type(item['length'])==int and item['length']>=0
                if isfp:
                    refs[key]=nums
                    if 'model' in data:
                        name=data['model']['file']
                        assert name==Path(name).name and name.endswith('.step')
                        model=data['model']
                        assert model['z_offset']==0 and math.isfinite(model['scale'])
                        assert len(model['offset'])==3 and all(map(math.isfinite,model['offset']))
                        counts['mit STEP']+=1
                        if 'rotate' in model:
                            assert len(model['rotate'])==3 and any(model['rotate']) and all(map(math.isfinite,model['rotate']))
                            counts['gedreht']+=1
                        models.add(name)
                    if source:
                        pads=[(p['number'],(p['at']['x'],p['at']['y'])) for p in items]
                        links.append((data.get('model'),placements[f.stem],pads))
                else:
                    counts['mehrteilig']+=check_units(obj)
                    ref=obj['part']['footprint']
                    if ref is not None:
                        assert nums<=refs[ref]
                        counts['mit Footprint']+=1
                counts[kind]+=1
            except Exception:
                print(f)
                raise
        print(kind,len(ids),flush=True)
    assert models=={p.name for p in (root/'3dmodels').iterdir()}
    originals={p.stem+'.step':p for p in source.glob('*.3dshapes/*') if p.suffix.lower() in ('.step','.stp')} if source else {}
    with ThreadPoolExecutor(8) as pool:
        for _ in pool.map(check_step,((root/'3dmodels'/n,originals[n] if source else None) for n in models)): pass
        print('STEP',len(models),flush=True)
        for (model,path,pads),(_,raw) in zip(links,pool.map(read_file,[p for _,p,_ in links])):
            try: counts['entfernte Öffnungen in übernommenen Footprints']+=compare_source(model,pads,raw.decode('utf-8-sig'))
            except Exception:
                print(path)
                raise
    counts['STEP']=len(models)
    assert counts['symbol'] and counts['footprint']
    print(dict(counts))
if __name__=='__main__': check(Path(sys.argv[1]),Path(sys.argv[2]) if len(sys.argv)>2 else None)


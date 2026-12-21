import unittest, tempfile, json, io, tarfile
from contextlib import redirect_stdout
from pruefen import check
from pathlib import Path
import kicad_nach_tronic as k

def log(*args): pass
R='''(symbol "R" (pin_names hide) (property "Reference" "R?")
(property "Footprint" "Res:R1")
(symbol "R_0_1" (rectangle (start -1 1) (end 1 -1)))
(symbol "R_1_1" (pin passive line (at 0 3.81 270) (length 2.54) (name "~") (number "1"))
(pin passive line (at 0 -3.81 90) (length 2.54) (name "~") (number "2"))))'''
IC='''(symbol "IC" (symbol "IC_1_1" (pin input clock (at -2.54 0 0) (length 2.54) (name "A") (number "1")))
(symbol "IC_2_1" (pin output line (at 2.54 0 180) (length 2.54) (name "B") (number "2")))
(symbol "IC_2_2" (pin output line (at 0 0 0) (length 2.54) (number "3"))))'''
SMD='''(footprint "R1" (pad "1" smd roundrect (at 1 2 90) (size 1 2) (layers "B.Cu"))
(pad "2" smd rect (at 3 2) (size 1 1) (layers "F.Cu" "F.Paste")))'''
THT='''(module "T" (pad 1 thru_hole circle (at 0 0) (size 2 2) (drill oval 1 1.5) (layers *.Cu))
(pad 1 thru_hole rect (at 0 0) (size 1 1) (drill 0.6) (layers *.Cu)))'''
STEP='ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n'
class Tests(unittest.TestCase):
    def test_integration(self):
        with tempfile.TemporaryDirectory() as d:
            work=Path(d)
            dest=work/'Ziel'
            tag='9.0.0'
            data={'symbols':{'Device.kicad_sym':'(kicad_symbol_lib '+R+IC+' (symbol "Leer"))'},
                  'footprints':{'Res.pretty/R1.kicad_mod':SMD[:-1]+' (model "Res.3dshapes/R1.step"))',
                                'Res.pretty/T.kicad_mod':THT[:-1]+' (model "Res.3dshapes/R1.wrl" (rotate (xyz 90 -45 0.5)) (offset (xyz 1 -2 0.4)) (scale (xyz 2 2 2))))'},
                  '3dmodels':{'Res.3dshapes/R1.step':STEP}}
            for kind,files in data.items():
                with tarfile.open(work/f'{k.PROJECTS[kind]}-{tag}.tar.gz','w:gz') as archive:
                    for name,src in {**files,'LICENSE.md':'Test','../fremd.step':'x'}.items():
                        info=tarfile.TarInfo('Quelle/'+name)
                        info.size=len(src.encode())
                        archive.addfile(info,io.BytesIO(src.encode()))
            def run():
                with redirect_stdout(io.StringIO()):
                    k.download(work,tag)
                    k.convert(work,tag,dest)
                    check(dest,work/tag/'step')
                return {p.relative_to(dest):p.read_bytes() for p in dest.rglob('*') if p.is_file()}
            first=run()
            self.assertEqual(first,run())
            self.assertEqual(first[Path('3dmodels/R1.step')],STEP.encode())
            model=json.loads(first[Path('footprints/T.tronicfp')])['model']
            self.assertEqual(model,dict(file='R1.step',offset=[1,-2,.4],scale=2.,z_offset=0.,rotate=[90,-45,.5]))
            self.assertNotIn('rotate',json.loads(first[Path('footprints/R1.tronicfp')])['model'])
            self.assertFalse((work/tag/'fremd.step').exists())
            self.assertIn('Leer',(work/'Ziel-Protokoll'/'ausgelassen.csv').read_text(encoding='utf8'))
            self.assertEqual(json.loads(first[Path('footprints/R1.tronicfp')])['model']['file'],'R1.step')
            self.assertEqual(json.loads(first[Path('symbols/R.tronicsym')])['symbol']['part']['footprint'],'own:R1')
    def test_resistor(self):
        r=k.symbol(k.parse('(symbol "Rx" (extends "R") (property "Value" "10k"))'),{'R':k.parse(R)},'Rx',{'Res:R1':('own:R1',{'1','2'})},log)
        self.assertEqual(r['part']['footprint'],'own:R1')
        self.assertEqual(r['pins'][0]['at']['y'],-3810000)
        self.assertTrue(r['pins'][1]['hide_name'])
        self.assertEqual(r['default_value'],'10k')
    def test_ic(self):
        a,b=k.symbol(k.parse(IC),{},'IC',{},log)['pins']
        self.assertEqual(a['style'],'clock')
        self.assertEqual(b['at']['x'],7620000)
    def test_smd(self):
        p=k.footprint(k.parse(SMD),log)['pads'][0]
        self.assertEqual(p['size'],dict(x=2000000,y=1000000))
        self.assertEqual(p['corner'],250000)
        self.assertNotIn('angle',p)
        self.assertTrue(p['back'] and not p['paste'])
    def test_tht(self):
        p,=k.footprint(k.parse(THT),log)['pads']
        self.assertEqual(p['drill'],1000000)
        self.assertEqual(p['slot'],dict(size=dict(x=1000000,y=1500000),angle=0))
        self.assertTrue(p['plated'])
    def test_model_exclusions(self):
        for attr in ('(rotate (xyz 0 0 90)) (scale (xyz 2 1 1))','(scale (xyz 1 1 2))'):
            m=k.parse('(model "a/b.step" '+attr+')')
            self.assertEqual(k.step_reference(m,{'a/b':Path('b.step')},None,{},lambda code,msg:code),'modelScaled')
    def test_copper(self):
        issues=[]
        root=k.parse('''(footprint "Q"
            (pad "1" smd rect (at 0 0) (size 5 5) (layers "F.Paste"))
            (pad "" smd rect (at 1 0) (size 1 1) (layers "B.Mask"))
            (pad "1" smd rect (at 2 0) (size 1 1) (layers "In1.Cu"))
            (pad "" np_thru_hole circle (at 3 0) (size 1 1) (drill 1) (layers "F.Mask")))''')
        result=k.footprint(root,lambda code,msg:issues.append(code))
        p,h=result['pads']
        self.assertEqual([(o['layer'],o.get('back',False)) for o in result['openings']],[('paste',False),('mask',True)])
        self.assertEqual(issues,['padNoCopper','padNoCopper'])
        self.assertEqual(p['at']['x'],2000000)
        self.assertFalse(h['plated'])
    def test_paste_only(self):
        with self.assertRaisesRegex(ValueError,'0 Pads'):
            k.footprint(k.parse('(footprint "X" (pad "" smd rect (at 0 0) (size 1 1) (layers "F.Paste")))'),log)
    def test_large(self):
        pads=''.join(f'(pad "{i}" smd rect (at {i} 0) (size 1 1) (layers "F.Cu"))' for i in range(401))
        self.assertEqual(len(k.footprint(k.parse('(footprint "L" '+pads+')'),log)['pads']),401)
        r=k.symbol(k.parse(R.replace('3.81','150.123').replace('2.54','1.11')),{},'R',{},log)
        self.assertEqual(r['pins'][0]['at']['y'],-150123000)
        self.assertEqual(r['pins'][0]['length'],1110000)
    def test_arc(self):
        a=k.arc(k.pt(1,0),k.pt(0,-1),k.pt(-1,0))
        self.assertEqual((a['start_deg'],a['end_deg']),(180,0))
    def pads(self,*texts):
        return k.footprint(k.parse('(footprint "F" '+' '.join(texts)+')'),log)['pads']
    def test_trapezoid_and_angle(self):
        # Breite unten = 2 + 1, gedreht um 30 Grad gegen den Uhrzeigersinn.
        p,=self.pads('(pad "1" smd trapezoid (at 0 0 30) (size 2 3) (rect_delta 0 0.5) (layers "F.Cu"))')
        self.assertEqual((p['shape'],p['taper_x'],p['angle']),('rect',1000000,-30000))
        q,=self.pads('(pad "1" smd trapezoid (at 0 0 90) (size 2 3) (rect_delta 0 0.5) (layers "F.Cu"))')
        self.assertEqual((q['size'],q['taper_y']),(dict(x=3000000,y=2000000),1000000))
        r,=self.pads('(pad "1" smd trapezoid (at 0 0) (size 2 3) (layers "F.Cu"))')
        self.assertNotIn('taper_x',r)
    def test_same_number(self):
        a,b,c=self.pads('(pad "9" smd rect (at 0 0) (size 3 3) (layers "F.Cu"))',
            '(pad "9" thru_hole circle (at 1 0) (size 0.5 0.5) (drill 0.2) (layers "*.Cu"))',
            '(pad "9" thru_hole circle (at 1 0) (size 0.6 0.6) (drill 0.2) (layers "*.Cu"))',
            '(pad "9" thru_hole circle (at -1 0) (size 0.5 0.5) (drill 0.2) (layers "*.Cu"))')
        self.assertEqual([p['number'] for p in (a,b,c)],['9']*3)
    def test_custom(self):
        # Anker und ein L, das um 90 Grad gegen den Uhrzeigersinn gedreht ist: aus rechts wird oben.
        p,=self.pads("""(pad "1" smd custom (at 5 5 90) (size 1 1) (layers "F.Cu") (options (clearance outline) (anchor rect))
            (primitives (gr_poly (pts (xy 0 0) (xy 3 0) (xy 3 1) (xy 1 1) (xy 1 2) (xy 0 2)) (width 0) (fill yes))
                        (gr_line (start 0 0) (end -2 0) (width 0.4))
                        (gr_circle (center 0 4) (end 1 4) (width 0.2) (fill no))))""")
        self.assertEqual((p['shape'],p['size']['x']),('rect',1000000))
        self.assertIn(dict(x=0,y=-3000000),p['extra'][0])
        self.assertTrue(all(k.simple([tuple(q.values()) for q in e]) for e in p['extra']))
        self.assertEqual(max(q['y'] for q in p['extra'][1]),2200000)
        ring=sum(abs(k.area2([tuple(q.values()) for q in e]))/2 for e in p['extra'][2:])/1e12
        self.assertAlmostEqual(ring,2*k.math.pi*.2,delta=.12)
    def test_chamfer(self):
        p,=self.pads('(pad "1" smd roundrect (at 0 0) (size 2 1) (roundrect_rratio 0) (chamfer_ratio 0.25) (chamfer top_left) (layers "F.Cu"))')
        outline=[tuple(q.values()) for q in p['extra'][0]]
        self.assertEqual(abs(k.area2(outline))/2,2e12-.5*.25e6*.25e6)
        self.assertNotIn((-1000000,-500000),outline)
        self.assertLess(p['size']['x'],2000000)
    def test_offset(self):
        s,t=self.pads('(pad "1" smd rect (at 1 0 90) (size 2 1) (drill (offset 0.5 0)) (layers "F.Cu"))',
            '(pad "2" thru_hole oval (at 9 0) (size 4 2) (drill 0.8 (offset 1 0)) (layers "*.Cu"))')
        self.assertEqual(s['at'],dict(x=1000000,y=-500000))
        self.assertEqual((t['at']['x'],t['shape'],t['drill']),(9000000,'round',800000))
        self.assertEqual(max(q['x'] for q in t['extra'][0]),3000000)
        self.assertLessEqual(t['size']['x'],2000000)
    def test_touching_outline(self):
        # Ein Rahmen, den eine Naht mit seinem Loch verbindet, kommt in Teilen.
        frame=[(0,0),(4,0),(4,4),(0,4),(0,0),(1,1),(1,3),(3,3),(3,1),(1,1)]
        shape=[(x*10**6,y*10**6) for x,y in frame]
        self.assertFalse(k.simple(k.tidy(shape)))
        self.assertEqual(sum(abs(k.area2(p))/2 for p in k.clean([shape],log)),12e12)
    GATES='''(symbol "G" (property "Reference" "U")
        (symbol "G_1_1" (pin input line (at -5 0 0) (length 2) (name "A") (number "1")) (pin output line (at 5 0 180) (length 2) (name "Y") (number "2")))
        (symbol "G_1_2" (pin input inverted (at -5 1 0) (length 2) (name "A") (number "1")) (pin output line (at 5 1 180) (length 2) (name "Y") (number "2")))
        (symbol "G_2_1" (pin input line (at -5 0 0) (length 2) (name "A") (number "3")) (pin output line (at 5 0 180) (length 2) (name "Y") (number "4")))
        (symbol "G_2_2" (pin input inverted (at -5 1 0) (length 2) (name "A") (number "3")) (pin output line (at 5 1 180) (length 2) (name "Y") (number "4")))
        (symbol "G_3_0" (pin power_in line (at 0 5 270) (length 2) (name "VCC") (number "8")) (pin power_in line (at 0 -5 90) (length 2) (name "GND") (number "5"))))'''
    def test_units(self):
        s=k.symbol(k.parse(self.GATES),{},'G',{},log)
        self.assertEqual([p['number'] for p in s['pins']],['1','2','3','4','8','5'])
        a,b,c=s['units']
        self.assertEqual([u['name'] for u in (a,b,c)],['A','B','C'])
        self.assertEqual([p['number'] for p in c['pins']],['8','5'])
        # Jedes Teil liegt um seinen eigenen Ursprung, im Gesamtsymbol verschoben.
        self.assertEqual(b['pins'][0]['at'],a['pins'][0]['at'])
        self.assertGreater(s['pins'][2]['at']['x'],a['pins'][0]['at']['x'])
        self.assertEqual(a['alternate']['pins'][0]['style'],'inverted')
        self.assertNotIn('alternate',c)
        self.assertEqual((a['swap_group'],b['swap_group']),(1,1))
        self.assertNotIn('swap_group',c)
    def test_locked_units(self):
        s=k.symbol(k.parse(self.GATES.replace('(property','(property "ki_locked" "") (property',1)),{},'G',{},log)
        self.assertFalse(any('swap_group' in u for u in s['units']))
    def test_fill(self):
        # „background“ ist der Grundkörper und bleibt Umriss, nur „outline“ ist voll.
        def g(shape,kind): return k.graphic(k.parse(f'({shape} (fill (type {kind})))'),True,0,log)
        line='polyline (pts (xy 0 0) (xy 1 0) (xy 1 1) (xy 0 0))'
        self.assertEqual(g(line,'background')['type'],'line')
        self.assertEqual(len(g(line,'background')['points']),4)
        self.assertTrue(g(line,'outline')['filled'])
        circle='circle (center 0 0) (radius 1)'
        self.assertFalse(g(circle,'background')['filled'])
        self.assertTrue(g(circle,'outline')['filled'])
    def test_single_symbol_has_no_units(self):
        self.assertNotIn('units',k.symbol(k.parse(R),{},'R',{},log))
    def test_letters(self):
        self.assertEqual([k.letters(i) for i in (1,26,27,52,53)],['A','Z','AA','AZ','BA'])
if __name__=='__main__': unittest.main()


"""Run with the release folder as argument, add --baseline on 1.9.0."""
from pathlib import Path
import ctypes,sys,json,zlib,struct,time,hashlib
root=Path(__file__).resolve().parents[1]
from tempfile import TemporaryDirectory
sys.path.insert(0,str(root/'review'))
from check_release import call,engine,dll,folder,binary
gallery=folder/'data/flutter_assets/assets/gallery'
index=gallery/'catalog.json'
rows=json.loads(index.read_text(encoding='utf-8-sig'))[12:]
def chunk(tag,data):
    return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data))
def picture(target,j,w,h,**cam):
    buf=ctypes.create_string_buffer(w*h*4)
    call('draw',buf,w=w,h=h,time=j['total'],camera=dict(view=4,**cam))
    raw=b''.join(b'\x00'+buf[i:i+w*4] for i in range(0,w*h*4,w*4))
    target.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b''))

def export_code(tmp):
    path=Path(tmp)/'test.gcode'
    call('save',kind='code',path=str(path))
    return hashlib.sha256(path.read_bytes()).hexdigest()

def frame(job, mode, fraction=1., **kwargs):
    pixels=ctypes.create_string_buffer(640*432*4)
    camera=dict(view=4,surface=mode,zoom=1.6,pitch=.35,yaw=.33)
    camera.update(kwargs)
    call('draw',pixels,w=640,h=432,time=job['total']*fraction,camera=camera)
    return pixels.raw

def run(tmp):
    baseline='--baseline' in sys.argv
    report=dict(engine=hashlib.sha256(binary.read_bytes()).hexdigest(),samples={})
    out=root/'review'
    reference=out/'surface-190.json'
    if not baseline:
        previous=json.loads(reference.read_text())['samples']
    assert len(rows)==12
    for m in rows:
        name=m['stl']
        src=str(gallery.parent/'sculptures'/name)
        j=call('load',open=src,profile=m['profile'])
        snap={k:j[k] for k in ('layers','usage','segments','total','count','blocked')}
        snap['gcode']=export_code(tmp)
        row=report['samples'][name]=dict(fixed=snap)
        if baseline: continue
        old=previous[name]['fixed']
        row['changes']=[k for k in snap if snap[k]!=old[k]]
        row['surface']=j['surface']
        assert j['surface']['matched']>0 and not j['blocked']
        if name=='octo.stl':
            (root/'preview').mkdir(exist_ok=True)
            for mode in range(3):
                picture(root/'preview'/f'surface-1100-{mode}.png',j,640,432,
                        yaw=.33,pitch=.35,zoom=1.6,surface=mode,finish=0)
            assert len({frame(j,i) for i in range(3)})==3
            for mode in [0,1]:
                assert len({frame(j,mode,finish=i) for i in range(4)})==4
            for opts in [dict(fraction=.53),dict(single=True),dict(trails=True),dict(color=1),dict(view=0)]:
                assert len({frame(j,i,**opts) for i in range(3)})==1,opts
            assert export_code(tmp)==snap['gcode']
        if name=='citadel.stl':
            for mode in (0,1):
                times=[]
                for i in range(64):
                    start=time.perf_counter()
                    frame(j,mode,zoom=1.1+(i%16)*.14)
                    times.append((time.perf_counter()-start)*1000)
                row[f'warmZoomP95ms{mode}']=round(sorted(times[4:])[56],2)
        a=call('load',open=src,profile={**m['profile'],'adaptive':True})
        row['adaptive']={k:a[k] for k in ['layers','segments','count','blocked','surface']}
        print(name,row['changes'],j['layers'],a['layers'],a['count'],flush=True)
        assert not a['blocked'] and not a['count'] and a['layers']>=j['layers']
        if name=='octo.stl':
            project=Path(tmp)/'sample.aprint'
            before=export_code(tmp)
            call('save',kind='project',path=str(project),time=a['total'],extra=dict(cycleVersion=2))
            b=call('load',open=str(project))
            assert b['layers']==a['layers'] and before==export_code(tmp) and before!=snap['gcode']
    if not baseline:
        from zipfile import ZipFile, ZIP_DEFLATED
        archive=Path(tmp)/'wedge.3mf'
        coords=[(0,0,0),(20,0,0),(20,16,0),(0,16,0),
                (0,0,3),(20,0,9),(20,16,9),(0,16,3)]
        faces=[(0,2,1),(0,3,2),(4,5,6),(4,6,7),(0,1,5),(0,5,4),
               (1,2,6),(1,6,5),(2,3,7),(2,7,6),(3,0,4),(3,4,7)]
        verts=''.join(f'<vertex x="{x}" y="{y}" z="{z}"/>' for x,y,z in coords)
        tris=''.join(f'<triangle v1="{x}" v2="{y}" v3="{z}"/>' for x,y,z in faces)
        with ZipFile(archive,'w',ZIP_DEFLATED) as z:
            z.writestr('3D/3dmodel.model',
                '<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">'
                '<resources><object id="1" type="model"><mesh>'
                f'<vertices>{verts}</vertices><triangles>{tris}</triangles>'
                '</mesh></object></resources><build><item objectid="1"/></build></model>')
        for retract in (0.,.8):
            j=call('load',open=str(archive),profile=dict(height=.24,adaptive=True,retract=retract))
            assert j['surface']['triangles']==12 and j['surface']['matched']>0
            assert j['layers']>38 and not j['blocked']
            assert len({frame(j,i) for i in range(3)})==3
        report['wedge3mf']=dict(layers=j['layers'],surface=j['surface'])
    target=reference if baseline else out/'surface-1100.json'
    target.write_text(json.dumps(report,indent=2),encoding='utf8')
    if not baseline:
        assert all(not r['changes'] for r in report['samples'].values())
try:
    with TemporaryDirectory() as tmp:
        run(tmp)
finally:
    dll.print_destroy(engine)

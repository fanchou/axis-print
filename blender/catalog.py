"""Regenerate only the Blender gallery entries using the packaged simulator."""
from pathlib import Path
import ctypes,sys,json,zlib,struct,time,hashlib
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'review'))
from check_release import call,engine,dll
items=json.loads((root/'blender/models.json').read_text(encoding='utf-8-sig'))
gallery=root/'assets/gallery'
index=gallery/'catalog.json'
rows=json.loads(index.read_text(encoding='utf-8-sig'))[:12]
def chunk(tag,data):
    return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data))
def picture(target,j,w,h,**cam):
    buf=ctypes.create_string_buffer(w*h*4)
    call('draw',buf,w=w,h=h,time=j['total'],camera=dict(view=4,**cam))
    raw=b''.join(b'\x00'+buf[i:i+w*4] for i in range(0,w*h*4,w*4))
    target.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b''))
for idx,(key,name,color,yaw,pitch,zoom,note) in enumerate(items,12):
    if sys.argv[2:] and str(idx) not in sys.argv[2:]:continue
    mesh=root/'assets/sculptures'/(key+'.stl')
    profile=dict(colors=[int(color,16),0xf2e7cf,0x25c4ba,0x4688f7,0xffca42,0xe65365,0x9761ee,0x90cf47,0x535e70],height=.24,fill=14.,speed=160.)
    try:
        start=time.perf_counter()
        j=call('load',open=str(mesh),profile=profile)
        print(idx,key,j['layers'],j['segments'],round(j['total']),j['blocked'],j['count'],j['warnings'][:1],round(time.perf_counter()-start,2),flush=True)
        cam=dict(yaw=yaw,pitch=pitch,zoom=zoom)
        picture(gallery/f'{idx}.png',j,512,352,**cam)
        if sys.argv[2:]:continue
        assert not j['blocked'] and j['count']==0
        size=j['span']
        rows.append(dict(id=idx,name=name,note=note,stl=mesh.name,profile=profile,colors=profile['colors'][:1],layers=j['layers'],changes=len(j['changes']),segments=j['segments'],time=round(j['total']),size=[round(v) for v in size],sha256=hashlib.sha256(mesh.read_bytes()).hexdigest(),**cam))
    except Exception as e:
        print(idx,key,repr(e))
        if not sys.argv[2:]: raise
dll.print_destroy(engine)
if not sys.argv[2:]:
    assert len(rows)==12+len(items)
    index.write_text(json.dumps(rows,ensure_ascii=False,indent=2)+'\n',encoding='utf8')


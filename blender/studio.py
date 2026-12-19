"""AXIS PRINT • Twelve studies. Run in a fresh Blender background process.
blender -b --factory-startup --python-exit-code 1 -P blender/studio.py -- <modules> [ids...]
External module: manifold3d 4.0.0 for Blender's Python ABI.
"""
from pathlib import Path
import sys, json
from math import sin,cos,sqrt,atan2,pi,tau,exp,hypot,acos,degrees
import bpy,bmesh
from mathutils import Vector
import numpy as np
assert bpy.app.background, "Use background mode with --factory-startup"
argv=sys.argv[sys.argv.index("--")+1:]
sys.path.insert(0,argv[0])
import manifold3d as mf
M=mf.Manifold
root=Path(__file__).resolve().parents[1]
dest=root/'assets/sculptures'
dest.mkdir(exist_ok=True,parents=True)
def join(parts):
    return M.batch_boolean(parts,mf.OpType.Add)
def cut(main,parts):
    return M.batch_boolean([main,*parts],mf.OpType.Subtract)
def ball(p,r,n=28):
    return M.sphere(1,n).scale(r if isinstance(r,tuple) else (r,r,r)).translate(p)
def cyl(z,r,h,rt=-1,n=64):
    return M.cylinder(h,r,rt,n).translate((0,0,z))
def az(a):
    return (cos(a),sin(a),0.)
def radial(r,a,z=0):
    return (r*cos(a),r*sin(a),z)
def steps(n):
    return [i*tau/n for i in range(n)]
def repeat(part,n,offset=0):
    return [part.rotate((0,0,offset+360*i/n)) for i in range(n)]
def rod(a,b,r,t=None,n=16):
    d=Vector(b)-Vector(a)
    return M.cylinder(d.length,r,t if t is not None else r,n).rotate((0,degrees(acos(d.z/d.length)),degrees(atan2(d.y,d.x)))).translate(a)
def normal(v):
    return v/np.linalg.norm(v)
def skin(rows,loop=False):
    # Consistent triangulation across the seam of the closed parameter surface.
    n=len(rows[0]); m=len(rows)
    v=np.asarray(rows,dtype=np.float64).reshape((-1,3))
    tri=[]
    for j in range(m if loop else m-1):
        for i in range(n):
            a=j*n+i; b=j*n+(i+1)%n; c=(b+n)%(n*m); d=(a+n)%(n*m)
            tri.extend(((a,b,c),(a,c,d)))
    if not loop:
        for i in range(1,n-1):
            tri.append((0,i+1,i))
            k=(m-1)*n
            tri.append((k,k+i,k+i+1))
    tri=np.array(tri,dtype=np.uint64)
    s=M(mf.Mesh64(v,tri))
    if s.volume()<0:
        s=M(mf.Mesh64(v,tri[:,::-1].copy()))
    assert s.volume()>0, s.status()
    return s
def tube(f,r,segments=56,sides=14,loop=False,axis=(0,0,1),shape=None):
    rows=[]
    for j in range(segments+int(not loop)):
        t=j/segments
        p=np.asarray(f(t))
        tangent=normal(np.asarray(f(t+.0001))-np.asarray(f(t-.0001)))
        u=normal(np.cross(tangent,axis)); v=np.cross(tangent,u)
        def point(a):
            x,y=shape(t,a) if shape else (cos(a),sin(a))
            return p+(x*u+y*v)*(r(t) if callable(r) else r)
        rows.append([point(a) for a in steps(sides)])
    return skin(rows,loop)
def torus(r,w,z=0,n=84):
    return tube(lambda t:radial(r,t*tau,z),w,n,12,True)
def foot(r):
    return join([cyl(0,r,1.6),cyl(1.5,r,1.3,r-1.4),cyl(2.7,r-2,1.9,r-3.4),torus(r-2.2,.67,3.35)])
def halo():
    # An armillary with pierced gear rim, graduated bezel, tilted inner orbit and star.
    ring=join([torus(34,2.18),torus(30.4,1),*[
        rod(radial(29 if i%4==0 else 30,a),radial(38.6 if i%4==0 else 36.7,a),1.15,.46,10)
        for i,a in enumerate(steps(48))]])
    axis=rod((0,0,-34),(0,0,34),1.48)
    star=join([ball((0,0,0),9,40),*[rod(radial(7,a),radial(14.6 if i%2 else 18,a),2.1,.32)
                   for i,a in enumerate(steps(16))]])
    return join([foot(21),cyl(4,13,5,5),cyl(8,5.5,4,3),torus(5.5,.9,8),
        *(r.translate((0,0,44)) for r in [axis,ring.rotate((90,0,0)),star.rotate((90,0,0)),
            torus(26,1.7).rotate((90,0,54)),torus(21,1.5).rotate((90,0,-38)),
            torus(32,1.26).rotate((90,0,-83)),ball((0,0,36),3)]),
        cyl(81,1.7,6,.3)])
def gyre():
    def field(x,y,z):
        a,b,c=(x*.209,y*.209,z*.209)
        f=sin(a)*cos(b)+sin(b)*cos(c)+sin(c)*cos(a)
        return min((.345-abs(f))*3, 7-sqrt(sum(max(abs(u)-20,0)**2 for u in (x,y,z))))
    return M.level_set(field,(-29,)*3+(29,)*3,1.34).simplify(.026)
def wyrm():
    # Paired temple horns, overlapping scutes and a hooked snout.
    core=[foot(25),ball((0,3,19),(18,16,18)),ball((0,2,40),(20,18,23),44),
        ball((0,-12,35),(15,17,12)),ball((0,-24,32),(12,10,8)),
        ball((0,-17,21),(11,14,9)),ball((0,-10,14),(13,10,13)),ball((0,-8,41),(13,14,13))]
    for s in (-1,1):
        core.extend([
            tube(lambda t:(s*(12+17*t+4*sin(t*pi*1.3)),5+17*t,51+32*t-5*sin(pi*t)),
                 lambda t: (7.5-7.1*t)*(1+.064*cos(t*17*pi)),66,20,axis=(0,1,0)),
            tube(lambda t:(s*(4+18*t),-17+22*max(t,0)**1.7,44+12*t-4*t*t),
                 lambda t:4.4-2.4*t,22,14,axis=(0,0,1)),
            ball((s*6.7,-26,35),(5.5,6,4.8)),
            rod((s*8,-24,31),(s*8.6,-28,21.5),2.1,.24),
            rod((s*14,0,47),(s*31,14,56),5.7,.45),
        ])
        for i in range(5):
            core.append(rod((s*(14-i*.55),-4,42-i*5),(s*(28-i*1.5),9,46-i*6),6.4,.52))
        for i in range(4):
            core.append(rod((s*10,-11,6+i*4.5),(s*21,-6,9+i*4.5),4.8,.3))
    for i in range(6):
        core.append(rod((0,-16+5*i,45+10*sin(i*.54)),(0,-17+7*i,51+16*sin(i*.54)),4.2,.33))
    face=join(core)
    eyes=[]
    for s in (-1,1):
        face=cut(face,[ball((s*12,-14.9,42),(7,6,4.5)),ball((s*6,-31,37),2.35)])
        eyes.extend([ball((s*11.8,-13.3,41.7),4.25),ball((s*12.5,-17,41.7),(1.,1.15,2.25),20)])
    return join([face,*eyes])
def bloom():
    parts=[cyl(0,16,7,18),ball((0,0,10),(21,21,8)),ball((0,0,17),(10,10,12))]
    for row,(n,rise,reach,width) in enumerate([(14,13,42,7.9),(12,21,35,7.7),(10,27,26,7),(8,30,17,5)]):
        rings=[]
        for t in np.linspace(0,1,22):
            w=width*(.045+sin(pi*t)**.72)
            r=6+reach*t*.86+row*2*sin(pi*t)
            z=6+row*3+rise*t**1.87
            rings.append([(r-1.8*sin(a),w*cos(a),z+1.34*sin(a)+3.8*(cos(a)**2)*sin(pi*t)) for a in steps(16)])
        parts.extend(repeat(skin(rings),n,13*row))
    for a in steps(11):
        parts.append(ball(radial(5,a,27),(1.8,1.8,3.6),16))
    return join(parts)

def citadel():
    def spire(r,h,count):
        body=join([cyl(0,r,h),cyl(h-.2,r*1.13,1.5,r*1.21),cyl(h+1.23,r*1.2,r*2.95,.5),
            cyl(h+r*2.84,.73,3,.28,12),torus(r,.53,h-2.2,36)])
        w=r*.175
        window=join([M.cube((w*2,4,r*.95),True).translate((0,r,h-r*1.2-2.6)),
            rod((0,r-2,h-r*.72-2.6),(0,r+2,h-r*.72-2.6),w,n=14)])
        return cut(body,repeat(window,count))
    keep=spire(11,58,10)
    level=join([foot(36),cyl(4,29,14,28),cyl(17.9,29,1.6,30),cyl(19.3,28,2,26)])
    portal=join([M.cube((7,12,8),True).translate((0,29,8)),rod((0,23,12),(0,37,12),3.5,n=24)])
    level=cut(level,repeat(portal,12,15))
    return join([level,keep,*repeat(spire(5,31,6).translate((24,0,0)),12),
        *repeat(spire(5.6,45,6).translate((14,0,0)),6,15),
        *repeat(M.cube((2.2,3.3,3),True).translate((28,0,21)),24,7.5)])
def knot():
    def center(t):
        a=t*tau
        return ((24+10*cos(3*a))*cos(2*a),(24+10*cos(3*a))*sin(2*a),12*sin(3*a))
    sculpt=tube(center,7.1,288,36,True,
        shape=lambda t,a: np.array((cos(a),sin(a)))*(1+.095*cos(6*a-12*t*tau)))
    return join([sculpt.translate((0,0,21)),foot(30)])
def nautilus():
    rows=[]
    for t in np.linspace(0,1,380):
        a=t*tau*2.33-.36
        R=29*exp((t-1)*3.32)
        w=R*.54*(1+.068*cos(t*64*tau))*(1+.055*cos(t*5*tau))
        c=np.array((R*cos(a),0,R*sin(a)))
        u=np.array((cos(a),0,sin(a)))
        v=np.array((0,1.,0))
        rows.append([c+w*(u*cos(b)+v*1.14*sin(b)) for b in steps(28)])
    s=skin(rows)
    # Inset the aperture along the tangent to form a thick rolled lip.
    hole=ball((0,0,0),(12.2,14.5,22),40).rotate((0,-12,0)).translate((28,0,-3))
    s=s-hole
    base=-s.bounding_box()[2]+2.4
    return join([s.translate((0,0,base)),foot(20).scale((1.27,.84,1))])
def rocket():
    hull=[cyl(0,8,4.2,6.9),torus(7.6,.58,1.2),cyl(4,7,8,11),cyl(11.9,11,41,11.2),cyl(52.8,11.2,6,10.3),
        cyl(58.7,10.3,7,7),cyl(65.6,7,12,.6),cyl(77,.6,3,.25)]
    for z in (7,10,16,19,32,50,52.5,57,60):
        hull.append(torus(10.95 if 11<z<58 else (9.6 if z>=58 else 7+(.47*(z-4))),.6,z,52))
    porthole=torus(4.6,.94).rotate((90,0,0)).translate((0,-10.6,42))
    bolts=[ball((5.6*cos(t),-10.38,42+5.6*sin(t)),.64,12) for t in steps(10)]
    hull.extend(repeat(join([porthole,*bolts]),4))
    fin=skin([[(x,-w,z),(28,-.76,z),(28,.76,z),(x,w,z)] for z,w,x in [(0,1.1,20),(3,1.7,17),(9,1.95,8)]])
    wing=M.hull_points([[x,w,z] for x,z,d in [(10,6,2),(28,8,.8),(10,35,1.4),(23,18,1)] for w in (d,-d)])
    pod=join([cyl(0,4,5,3,28),cyl(4.95,3,1.3,4.1,28),cyl(6.2,4.1,18,4.1,28),cyl(23.9,4.1,10,.37,28),
        torus(4,.53,8,32),torus(4,.6,20,32)]).translate((18,0,0))
    hull.extend(repeat(join([fin,wing,pod]),4,45))
    return cut(join(hull),repeat(ball((0,-12.8,42),4.2),4))

def medusa():
    parts=[foot(31),cyl(3,3.1,36,3.4)]
    for i,a in enumerate(steps(12)):
        def tendril(t):
            return radial(15+6*t+4*cos(t*tau+i*1.31),a+.95*t+.15*sin(t*tau+i*.6),3+t*54)
        parts.append(tube(tendril,lambda t:1.58+.52*t+.31*cos(7*pi*t),62,12,axis=az(a)))
    for a in steps(4):
        parts.append(tube(lambda t:radial(6+2*t,a+5*t,2+56*t),2.75,52,10,
                          axis=(1,0,0),shape=lambda t,u:(cos(u)*(1+.5*sin(9*tau*t)),sin(u)*.62)))
    cap=[]
    for t in np.linspace(0,1,36):
        theta=t*1.545
        cap.append([radial((32+1.2*cos(16*a)*(1-t)**2)*cos(theta),a,
                           56+22*sin(theta)+1.35*cos(16*a)*(1-t)**5) for a in steps(128)])
    # Close the scalloped rim from below with a gently bulged underside.
    cap.insert(0,[radial(24,a,50) for a in steps(128)])
    cap.insert(0,[radial(3,a,38) for a in steps(128)])
    parts.append(skin(cap))
    return join(parts)
def lantern():
    def radius(t):
        return 18+11*sin(pi*t)**2+5*sin(t*tau)
    frame=[foot(22),cyl(72,18.5,6,20)-cyl(71,15,8,17.6),torus(18.9,2.2,76),torus(17.3,1.45,71)]
    for direction in [-1,1]:
        for a in steps(12):
            frame.append(tube(lambda t:radial(radius(t),a+direction*2.05*t,3+t*73),
                lambda t:1.53+.34*cos(t*6*pi)+1.28*min(1,max(0,(t-.79)/.102)),58,10,axis=az(a)))
    frame.extend([torus(19.5,1.65,6.2),torus(18.7,1.25,79)])
    return join(frame)
def scarab():
    parts=[ball((0,3,12),(15.4,23,9)),ball((0,-12,16),(15,10,10)),
        ball((0,-21,12),(11,7,7.8)),ball((0,0,5),(10,17,5))]
    for s in (-1,1):
        parts.append(ball((s*8.5,8.5,15),(8.3,17.8,10.2),44))
        for j in range(4):
            a=.28+j*.28
            parts.append(tube(lambda t:(s*(8.45+8.2*cos(a)*sin(t*pi)),8.5-17*cos(pi*t),15+10.4*sin(a)*sin(t*pi)),
                .71,34,8,axis=(1,0,0)))
        parts.extend([ball((s*8.8,-21.5,16),3.42,24),
            tube(lambda t:(s*(5.8+5*sin(pi*t)), -24-13*t,11+4*t+4*t*t),lambda t:3-2.74*t,24,14)])
        for i in range(3):
            hip=(s*12, 13*i-13,12)
            joint=(s*(26+3*cos(i*pi)),20*i-20,17-i*2)
            footpos=(s*(33-4*cos(i*pi)),(i-1)*30+3,1.4)
            toe=(footpos[0]+s*4,footpos[1]-6,1.4)
            parts.extend([rod(hip,joint,3.45,2.65),ball(joint,3.35,20),rod(joint,footpos,2.68,1.4),
               rod(footpos,toe,1.65,.89),ball(footpos,1.73,12)])
            for k in (.22,.47,.7):
                p=tuple(a+(b-a)*k for a,b in zip(joint,footpos))
                parts.append(rod(p,(p[0]+s*4,p[1]+1,p[2]+1),1.75,.26,10))
    parts.extend([tube(lambda t:(0,-14-14*t+3*t*t,21+15*t-4*sin(pi*t)),lambda t:5-3.3*t,38,20,axis=(1,0,0)),
                  *[rod((0,-25,35),(s*5,-25,40),2.3,.33) for s in (-1,1)]])
    return join(parts).trim_by_plane((0,0,1),.6)
def octo():
    parts=[ball((0,3,23),(18,16,19),44),ball((0,7,32),(17.4,16,14),44),ball((0,0,9),(17,16,9))]
    for s in (-1,1):
        parts.extend([ball((s*9.6,-10,23),8.2),ball((s*9.6,-15.9,22.2),5.38),
            ball((s*9.3,-20,22.3),(2.2,1.3,3.5),20),ball((s*10,-21,24),.92,16)])
    parts.extend([torus(2.4,1.45,0,36).rotate((90,0,0)).translate((0,-14,16)),
                  ball((0,-12,16),3.24)])
    for i,a in enumerate(steps(8)):
        def arm(t):
            b=max(0,t-.44)*8.2
            x=10+min(.44,t)*58+7.2*sin(b)
            y=7.2*(cos(b)-1)
            return (x*cos(a)-y*sin(a),x*sin(a)+y*cos(a),7.65-5.15*t+.6*sin(pi*t)+.62*(i%2)*t**4)
        parts.append(tube(arm,lambda t:6.4-5.2*t,64,14))
        parts.append(ball(arm(1),1.25,12))
        for t in np.linspace(.3,.89,8):
            x,y,z=arm(t)
            parts.append(ball((x,y,z+5.5-4.65*t),1.51-.8*t,12))
    return join(parts).trim_by_plane((0,0,1),2.75)

data=json.loads((root/'blender/models.json').read_text(encoding='utf-8-sig'))
scene=bpy.context.scene
for obj in list(scene.objects):
    bpy.data.objects.remove(obj,do_unlink=True)
scene.unit_settings.system=next(x.identifier for x in scene.unit_settings.bl_rna.properties['system'].enum_items if x.identifier=='METRIC')
scene.unit_settings.scale_length=.001
bpy.context.preferences.filepaths.save_version=0
for idx,(key,name,color,*opts) in enumerate(data,12):
    if argv[1:] and str(idx) not in argv[1:]: continue
    print("Building",idx,key,flush=True)
    model=globals()[key]().simplify(.005 if key in ('gyre','scarab','medusa') else .042)
    pieces=sorted(model.decompose(),key=lambda p:-p.volume())
    print("solid",model.status(),len(pieces),[round(p.volume(),3) for p in pieces[:6]],flush=True)
    assert pieces and pieces[0].volume()>100
    # Ignore only sub-mm³ sampling islands along the implicit gyroid boundary.
    assert all(abs(m.volume())<.5 for m in pieces[1:])
    model=pieces[0]
    lo=model.bounding_box()
    model=model.translate((-(lo[0]+lo[3])/2,-(lo[1]+lo[4])/2,-lo[2]))
    out=model.to_mesh()
    mesh=bpy.data.meshes.new(key)
    mesh.from_pydata(out.vert_properties[:,:3].tolist(),[],out.tri_verts.tolist())
    mesh.update()
    bm=bmesh.new()
    bm.from_mesh(mesh)
    bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces))
    assert all(e.is_manifold and e.is_contiguous for e in bm.edges)
    assert all(v.is_manifold for v in bm.verts)
    assert bm.calc_volume(signed=True)>0
    from mathutils.bvhtree import BVHTree
    tree=BVHTree.FromBMesh(bm)
    bm.faces.ensure_lookup_table()
    crossings=sum(1 for a,b in tree.overlap(tree) if a<b and not set(bm.faces[a].verts).intersection(bm.faces[b].verts))
    print("crossings",key,crossings,flush=True)
    assert crossings==0, key
    bm.to_mesh(mesh)
    bm.free()
    obj=bpy.data.objects.new(f"{idx:02d} • {name}",mesh)
    scene.collection.objects.link(obj)
    obj["AXIS_name"]=name
    obj["triangles"]=len(mesh.polygons)
    obj['source']=key
    mat=bpy.data.materials.new(name)
    rgb=tuple((c/255)**2.2 for c in bytes.fromhex(color))+(1.,)
    mat.diffuse_color=rgb
    if not mat.use_nodes: mat.use_nodes=True
    shader=next(n for n in mat.node_tree.nodes if n.type=="BSDF_PRINCIPLED")
    shader.inputs['Base Color'].default_value=rgb
    shader.inputs['Metallic'].default_value=.34
    shader.inputs['Roughness'].default_value=.32
    mesh.materials.append(mat)
    for f in mesh.polygons:f.use_smooth=True
    obj.select_set(True)
    bpy.context.view_layer.objects.active=obj
    bpy.context.view_layer.update()
    print('mesh',key,len(mesh.polygons),list(obj.dimensions),flush=True)
    bpy.ops.wm.stl_export(filepath=str(dest/(key+'.stl')),export_selected_objects=True, use_scene_unit=False)
    obj.select_set(False)
    obj.location=((idx%4-1.5)*116,(1-(idx-12)//4)*125,0)
if not argv[1:]:
    for area in bpy.context.screen.areas:
        if area.type=='VIEW_3D':
            view=area.spaces.active
            view.region_3d.view_location=(0,0,25)
            view.region_3d.view_distance=515
            view.region_3d.view_rotation=Vector((0,1,-1.22)).to_track_quat('-Z','Y')
            view.clip_end=5000
            view.overlay.show_floor=False
            view.overlay.show_axis_x=view.overlay.show_axis_y=False
            view.shading.color_type=next(x.identifier for x in view.shading.bl_rna.properties['color_type'].enum_items if x.identifier=='MATERIAL')
            view.shading.show_cavity=True
    bpy.ops.wm.save_as_mainfile(filepath=str(root/'blender/AXIS-Forms.blend'),compress=True)


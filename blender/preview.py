"""Render the twelve meshes in a temporary photographic layout. No changes are saved to the .blend."""
import bpy,json
from mathutils import Matrix,Vector
from math import pi
from pathlib import Path
scene=bpy.context.scene
base=Path(__file__).resolve().parent
catalog=json.loads((base/'models.json').read_text(encoding='utf-8'))
objects={o['source']:o for o in scene.objects if 'source' in o}
# Reorient for an orthographic study. All twelve exported STLs remain at native scale.
for i,(key,name,col,yaw,pitch,_,note) in enumerate(catalog):
    ob=objects[key]
    rot=Matrix.Rotation(pitch-pi/2,4,'X') @ Matrix.Rotation(-yaw,4,'Z')
    points=[rot@v.co for v in ob.data.vertices]
    lo=Vector([min(p[a] for p in points) for a in range(3)])
    hi=Vector([max(p[a] for p in points) for a in range(3)])
    size=hi-lo
    s=min(.92/size.x,.84/size.y)
    center=Vector(((i%4-1.5)*1.12,1-i//4,0))
    shift=center-s*Vector(((hi.x+lo.x)/2,(hi.y+lo.y)/2,lo.z))
    ob.matrix_world=Matrix.Translation(shift) @ Matrix.Scale(s,4) @ rot
    # Split sharp creases on the plinths and roofs.
    ob.data.set_sharp_from_angle(angle=.63)
    mat=ob.data.materials[0]
    node=next(n for n in mat.node_tree.nodes if n.type=='BSDF_PRINCIPLED')
    node.inputs['Metallic'].default_value=.28
    node.inputs['Roughness'].default_value=.395
bpy.ops.mesh.primitive_plane_add(size=30,location=(0,0,-.015))
plane=bpy.context.object
mat=bpy.data.materials.new('Graphite')
mat.use_nodes=True
node=next(n for n in mat.node_tree.nodes if n.type=='BSDF_PRINCIPLED')
node.inputs['Base Color'].default_value=(.005,.009,.018,1)
node.inputs['Roughness'].default_value=1.
node.inputs["Specular IOR Level"].default_value=.08
plane.data.materials.append(mat)
bpy.ops.object.camera_add(location=(0,0,8))
cam=bpy.context.object
cam.data.type='ORTHO'
cam.data.ortho_scale=4.55
scene.camera=cam
def light(p,color,energy,d):
    bpy.ops.object.light_add(type='AREA',location=p)
    lamp=bpy.context.object
    lamp.rotation_euler=(-Vector(p)).to_track_quat('-Z','Y').to_euler()
    lamp.data.energy=energy
    lamp.data.color=color
    lamp.data.shape='DISK'
    lamp.data.size=d
light((-3,2,6),(1,.94,.84),595,4.5)
light((4,2,2),(.64,.82,1),390,3)
light((-.5,-4,4),(.73,.85,1),152,4)
scene.world.color=(.14,.18,.23)
scene.render.engine='CYCLES'
scene.cycles.samples=14
scene.cycles.max_bounces=4
scene.cycles.use_denoising=True
scene.render.resolution_x=1760
scene.render.resolution_y=1200
scene.render.resolution_percentage=100
scene.render.filepath=str(base/'AXIS-Forms.png')
bpy.ops.render.render(write_still=True)


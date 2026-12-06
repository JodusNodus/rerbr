# Converts "Cargas fijas y variables sobre un helicóptero" (Proxecto cREAgal, CC BY-NC-SA 4.0) to ReRBR's
# rescue_ec135.glb: metres, +Y up, nose along glTF +Z, the skids' bottom at y = 0 and the main rotor's axis at x = z = 0;
# three nodes (body, main_rotor, tail_rotor) with the rotors' origins at their hubs; base colour textures only, resized
# and written as JPEG. Usage: blender -b --factory-startup --python convert.py -- SRC.gltf OUT.glb
import bpy, bmesh, sys, mathutils, math

src, out = sys.argv[sys.argv.index('--') + 1:][:2]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=src)

arm = next(o for o in bpy.data.objects if o.type == 'ARMATURE')
arm.data.pose_position = 'REST'
bones = {b.name: arm.matrix_world @ b.head_local for b in arm.data.bones}
main_hub = bones['Rotor_Main_01_29']
tail_hub = bones['Rotor_Rear_02_27']

# Decimation ratios by object (hidden or small inside parts).
DECIMATE = {
    'Object_11': 0.08,  # cockpit buttons (34.6k)
    'Object_34': 0.06, 'Object_57': 0.06,  # pilots' bodies under the suits (28.9k each)
    'Object_22': 0.05, 'Object_45': 0.05,  # shoes (6.6k each)
    'Object_76': 0.12, 'Object_79': 0.12,  # pilot seats (14k each)
    'Object_91': 0.3,  # rear seat
    'Object_82': 0.55,  # body back (19.4k)
    'Object_94': 0.6,  # body outer (17k)
    'Object_85': 0.5,  # body inner (7.6k)
    'Object_25': 0.5, 'Object_48': 0.5,  # suits' tops
}
DROP = {'Icosphere', 'Object_16', 'Object_19', 'Object_39', 'Object_42'}  # eyes and eyelashes

for o in list(bpy.data.objects):
    if o.name in DROP:
        bpy.data.objects.remove(o, do_unlink=True)

meshes = [o for o in bpy.data.objects if o.type == 'MESH']
for o in meshes:
    # The armature at rest: apply its modifier so the vertices are where they show.
    bpy.context.view_layer.objects.active = o
    for m in list(o.modifiers):
        if m.type == 'ARMATURE':
            bpy.ops.object.modifier_apply(modifier=m.name)
    o.vertex_groups.clear()
    ratio = DECIMATE.get(o.name)
    if ratio:
        d = o.modifiers.new('dec', 'DECIMATE')
        d.ratio = ratio
        d.use_collapse_triangulate = True
        bpy.ops.object.modifier_apply(modifier='dec')

# World transforms baked into the vertices, parents dropped.
for o in meshes:
    mw = o.matrix_world.copy()
    o.parent = None
    o.matrix_world = mw
bpy.ops.object.select_all(action='DESELECT')
for o in meshes:
    o.select_set(True)
bpy.context.view_layer.objects.active = meshes[0]
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
bpy.data.objects.remove(arm, do_unlink=True)
for o in list(bpy.data.objects):
    if o.type == 'EMPTY':
        bpy.data.objects.remove(o, do_unlink=True)

# Size: the main rotor's diameter is the EC135's 10.2 m.
main = bpy.data.objects['Object_70']
tail = bpy.data.objects['Object_67']
span = main.dimensions.x
scale = 10.2 / span
floor = min((o.matrix_world @ mathutils.Vector(c)).z for o in meshes for c in o.bound_box)
# Blender z up, nose +y: to the hub's axis at the origin, the skids on z = 0, nose to -y (glTF +z), metres.
place = (mathutils.Matrix.Rotation(math.pi, 4, 'Z') @ mathutils.Matrix.Scale(scale, 4)
         @ mathutils.Matrix.Translation((-main_hub.x, -main_hub.y, -floor)))
for o in meshes:
    o.data.transform(place)
    o.matrix_world = mathutils.Matrix.Identity(4)

body = [o for o in meshes if o not in (main, tail)]
bpy.ops.object.select_all(action='DESELECT')
for o in body:
    o.select_set(True)
bpy.context.view_layer.objects.active = body[0]
bpy.ops.object.join()
body = bpy.context.view_layer.objects.active
body.name = body.data.name = 'body'

def at_origin(o, name, hub):
    hub = place @ hub
    o.data.transform(mathutils.Matrix.Translation(-hub))
    o.location = hub
    o.name = o.data.name = name

at_origin(main, 'main_rotor', main_hub)
at_origin(tail, 'tail_rotor', tail_hub)
for o in (main, tail):
    o.parent = body

# Materials: base colour only; textures resized.
SIZE = {
    'EC135_Body_Outer_Mat': 2048, 'EC135_Body_Back_Mat': 2048, 'EC135_Body_Inner_Mat': 1024,
    'EC135_Rotor_Mat': 1024, 'EC135_PilotSeat_Mat': 512, 'EC135_Bed_Mat': 512, 'EC135_CockpitButtons_Mat': 512,
    'ResucePilot_Top_Mat': 512, 'Body6': 256, 'Shoes6': 128, 'ResucePilot_Bottoms_Mat': 256,
    'ResucePilot_Helmet_Mat': 256,
}
for mat in bpy.data.materials:
    if not mat.use_nodes:
        continue
    nodes = mat.node_tree.nodes
    bsdf = next((n for n in nodes if n.type == 'BSDF_PRINCIPLED'), None)
    if bsdf is None:
        continue
    for name in ('Normal', 'Metallic', 'Roughness'):
        for link in list(bsdf.inputs[name].links):
            mat.node_tree.links.remove(link)
    for n in list(nodes):
        if n.type in ('NORMAL_MAP', 'SEPARATE_COLOR', 'SEPRGB') or (
                n.type == 'TEX_IMAGE' and not any(l.to_socket == bsdf.inputs['Base Color'] for l in n.outputs[0].links)):
            nodes.remove(n)
    bsdf.inputs['Metallic'].default_value = 0.0
    bsdf.inputs['Roughness'].default_value = 0.6
    for n in nodes:
        if n.type == 'TEX_IMAGE' and n.image:
            size = SIZE.get(mat.name, 512)
            img = n.image
            if img.size[0] > size:
                img.scale(size, size)
for img in list(bpy.data.images):
    if img.users == 0:
        bpy.data.images.remove(img)

for o in bpy.data.objects:
    print('OUT', o.name, o.type, len(o.data.polygons) if o.type == 'MESH' else '', tuple(round(v, 3) for v in o.location),
          tuple(round(v, 2) for v in o.dimensions))
print('OUT tris', sum(len(o.data.loop_triangles) for o in bpy.data.objects if o.type == 'MESH' and not o.data.calc_loop_triangles()))

bpy.ops.export_scene.gltf(
    filepath=out, export_format='GLB', export_yup=True, export_apply=True, export_animations=False,
    export_image_format='JPEG', export_jpeg_quality=85, export_texcoords=True, export_normals=True,
    export_tangents=False, export_materials='EXPORT', export_cameras=False, export_lights=False,
    export_extras=False, use_selection=False, export_draco_mesh_compression_enable=False,
)

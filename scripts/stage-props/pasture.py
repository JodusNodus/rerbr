"""Render the catalogue's farm props together at their authored scale in Blender."""

import math
import random
import sys
from pathlib import Path

import bpy
from mathutils import Vector

root = Path(sys.argv[-1]).resolve()
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
rng = random.Random(12)
library = {}


def put(key, x, y, angle=0, scale=1, z=0):
    if key not in library:
        bpy.ops.import_scene.gltf(filepath=str(root / "rerbr" / key / (key + ".glb")))
        obj = bpy.context.object
        library[key] = obj
    else:
        obj = library[key].copy()
        scene.collection.objects.link(obj)
    obj.location = (x, y, z)
    obj.rotation_mode = "XYZ"
    obj.rotation_euler[2] = math.radians(angle)
    obj.scale = (scale,) * 3


put("farm_tractor", -5.15, 0.42, -25)
put("farm_trailer", -2.95, 5.15, -25)
put("farm_cow", 1.23, -1.06, -7)
put("farm_red", 3.65, 2.77, 173)
put("farm_grazer", 5.38, -1.17, -14, 0.96)
put("farm_feeder", 0.32, 3.8)
put("farm_calf", 3.78, 0.74, 191)
put("local_gilet", -2.39, -1.83, 32)
put("local_jacket", -1.17, -2.56, -35)
for y in (-1.9, 2.1, 6.1):
    put("be_wire", -0.65, y, 90)
for x in range(-9, 12, 4):
    put("be_wire", x, 7.7)
for x in (1.42, 5.45, 9.45):
    put("be_wire", x, -3.93)
for i in range(2250):
    x = rng.uniform(-9, 9)
    y = rng.uniform(-6, 8)
    if x < -0.8 and y < -2:
        continue
    put(
        rng.choice(["red_fescue", "dry_bent", "cocksfoot", "buttercup", "yarrow"]),
        x,
        y,
        rng.uniform(0, 360),
        rng.uniform(0.24, 0.57),
        -0.047,
    )
for i in range(198):
    put(
        rng.choice(["red_fescue", "dry_bent", "cocksfoot", "buttercup"]),
        rng.uniform(-0.75, 8),
        rng.gauss(-3.92, 0.17),
        rng.uniform(0, 360),
        rng.uniform(0.59, 1.12),
        -0.03,
    )

bpy.ops.mesh.primitive_plane_add(size=200, location=(0, 0, -0.005))
mat = bpy.data.materials.new("Grass")
mat.use_nodes = True
nt = mat.node_tree
tex = nt.nodes.new("ShaderNodeTexNoise")
tex.inputs["Scale"].default_value = 480
tex.inputs["Detail"].default_value = 7
ramp = nt.nodes.new("ShaderNodeValToRGB")
ramp.color_ramp.elements[0].position = 0.25
ramp.color_ramp.elements[0].color = (0.055, 0.087, 0.019, 1)
ramp.color_ramp.elements[1].position = 0.79
ramp.color_ramp.elements[1].color = (0.39, 0.412, 0.12, 1)
nt.links.new(tex.outputs[0], ramp.inputs[0])
nt.links.new(ramp.outputs[0], nt.nodes.get("Principled BSDF").inputs[0])
bpy.context.object.data.materials.append(mat)
bpy.ops.object.camera_add(location=(3, -22, 9.5))
cam = scene.camera = bpy.context.object
cam.rotation_euler = (
    (Vector((0.05, 0.65, 1.04)) - cam.location).to_track_quat("-Z", "Y").to_euler()
)
cam.data.lens = 52
bpy.ops.object.light_add(type="SUN")
sun = bpy.context.object
sun.rotation_euler = Vector((-0.32, 0.82, -1.02)).to_track_quat("-Z", "Y").to_euler()
sun.data.energy = 3
sun.data.angle = 0.11
scene.world = bpy.data.worlds.new("Sky")
scene.world.color = (1.04, 1.13, 1.28)
scene.render.engine = "CYCLES"
scene.cycles.samples = 8
scene.cycles.use_denoising = True
scene.view_settings.look = "AgX - Medium High Contrast"
scene.render.resolution_x = 1760
scene.render.resolution_y = 904
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "JPEG"
scene.render.image_settings.quality = 94
scene.render.filepath = str(root / "pasture.jpg")
bpy.ops.render.render(write_still=True)

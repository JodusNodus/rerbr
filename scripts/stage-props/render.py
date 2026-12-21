"""Render catalogue thumbnails from the same GLBs used by the editor."""

import json
from pathlib import Path
import sys
import bpy
from mathutils import Vector

root = Path(sys.argv[-1]).resolve()
for item in json.loads((root / "props-index.json").read_text())["models"]:
    path = root / item["path"]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(path))
    scene = bpy.context.scene
    points = [
        o.matrix_world @ v.co
        for o in scene.objects
        if o.type == "MESH"
        for v in o.data.vertices
    ]
    bpy.ops.object.camera_add()
    cam = scene.camera = bpy.context.object
    cam.data.type = "ORTHO"
    rot = Vector((-4, 8, -3.35)).to_track_quat("-Z", "Y")
    cam.rotation_euler = rot.to_euler()
    coords = [rot.inverted() @ v for v in points]
    lo, hi = [Vector([op(c[k] for c in coords) for k in range(3)]) for op in (min, max)]
    cam.location = rot @ ((lo + hi) * 0.5 + Vector((0, 0, 20)))
    cam.data.ortho_scale = max((hi - lo).x, (hi - lo).y * 1.4) * 1.21
    bpy.ops.mesh.primitive_plane_add(size=200, location=(0, 0, min(p.z for p in points) - 0.002))
    mat = bpy.data.materials.new("Floor")
    mat.diffuse_color = (0.63, 0.644, 0.62, 1)
    bpy.context.object.data.materials.append(mat)
    bpy.ops.object.light_add(type="SUN")
    sun = bpy.context.object
    sun.rotation_euler = Vector((0.45, 0.42, -1)).to_track_quat("-Z", "Y").to_euler()
    sun.data.energy = 2.65
    sun.data.angle = 0.22
    scene.world = bpy.data.worlds.new("Studio")
    scene.world.color = (0.82, 0.85, 0.9)
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 6
    scene.cycles.use_denoising = True
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = "AgX - Medium High Contrast"
    scene.render.resolution_x = 700
    scene.render.resolution_y = 500
    scene.render.resolution_percentage = 100
    scene.render.filepath = str(path.with_suffix(".png"))
    bpy.ops.render.render(write_still=True)

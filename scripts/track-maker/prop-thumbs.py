#!/usr/bin/env python3
"""Render the props library's thumbnails with headless Blender (Cycles CPU), once, into the index's previews/ folder.

    scripts/track-maker/prop-thumbs.py PACKS/mat7/props-index.json [--only ID...]

Skips models whose file is missing and thumbnails already on disk. Files land at
previews/<id with / as __>.png, 160 px, transparent: the names
`Library::thumb_path` reads.
"""
import json
import os
import subprocess
import sys

INDEX = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/rerbr-tracks/assets/catalogue/packs/mat7/props-index.json")
ONLY = set(sys.argv[2:])
BASE = os.path.dirname(os.path.abspath(INDEX))
OUT = os.path.join(BASE, "previews")
BLENDER = "/usr/bin/blender"

SNAP = r"""
import bpy, math, sys
path, out, size = sys.argv[-3], sys.argv[-2], int(sys.argv[-1])
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=path)
obs = [o for o in bpy.context.scene.objects if o.type == 'MESH']
assert obs, f"no mesh in {path}"
corner = [[1e9]*3, [-1e9]*3]
for o in obs:
    for v in o.bound_box:
        w = o.matrix_world @ __import__('mathutils').Vector(v)
        for i in range(3):
            corner[0][i] = min(corner[0][i], w[i]); corner[1][i] = max(corner[1][i], w[i])
centre = [(a+b)/2 for a, b in zip(*corner)]
radius = max((b-a)/2 for a, b in zip(*corner)) or 0.5
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.samples = 32
scene.cycles.device = 'CPU'
scene.render.resolution_x = scene.render.resolution_y = size
scene.render.film_transparent = True
scene.render.image_settings.file_format = 'PNG'
scene.render.image_settings.color_mode = 'RGBA'
scene.render.filepath = out
cam = bpy.data.cameras.new("thumb")
cam.lens = 35.0
co = bpy.data.objects.new("thumb", cam)
scene.collection.objects.link(co)
scene.camera = co
d = radius / math.tan(math.radians(17.5)) * 1.25
eye = (centre[0] + d*0.55, centre[1] - d*0.75, centre[2] + d*0.55)
co.location = eye
direction = [c - e for c, e in zip(centre, eye)]
import mathutils
rot = mathutils.Vector((0, 0, -1)).rotation_difference(mathutils.Vector(direction))
co.rotation_euler = rot.to_euler()
sun = bpy.data.lights.new("sun", 'SUN')
sun.energy = 3.0
so = bpy.data.objects.new("sun", sun)
so.rotation_euler = (math.radians(50), 0, math.radians(30))
scene.collection.objects.link(so)
world = bpy.data.worlds.new("w")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs[0].default_value = (0.9, 0.9, 0.9, 1.0)
world.node_tree.nodes["Background"].inputs[1].default_value = 1.0
scene.world = world
bpy.ops.render.render(write_still=True)
print("THUMB", out)
"""

def main():
    with open(INDEX) as f:
        models = json.load(f)["models"]
    os.makedirs(OUT, exist_ok=True)
    done, missing, skipped = 0, [], 0
    for m in models:
        if ONLY and m["id"] not in ONLY:
            continue
        out = os.path.join(OUT, m["id"].replace("/", "__") + ".png")
        if os.path.exists(out):
            skipped += 1
            continue
        src = os.path.join(BASE, m["path"])
        if not os.path.exists(src):
            missing.append(m["id"])
            continue
        r = subprocess.run([BLENDER, "--background", "--python-expr", SNAP, "--", src, out, "160"],
                           capture_output=True, text=True, timeout=600)
        if r.returncode != 0 or not os.path.exists(out):
            print("FAILED", m["id"], r.stderr[-500:] if r.stderr else "")
        else:
            done += 1
            print("ok", m["id"])
    print(f"done={done} skipped={skipped} missing={len(missing)} {missing}")

if __name__ == "__main__":
    main()

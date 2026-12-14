"""Wrapped round bales (Belgian silage bales in stretch film) for the props library, built in Blender.

Run: blender -b --factory-startup -P bale-wrapped.py -- OUT_DIR [--preview]

Writes OUT_DIR/bale_wrapped_<wrap>/bale_wrapped_<wrap>.glb and bale_wrapped_<wrap>_lying (white, green, black) and their SOURCE.json (our own model,
CC0). A bale stands on its flat end as wrapped bales are set down (`_lying`: on its side, its axis along the front): 1.25 m across, 1.2 m high, the film's soft shoulders
rounded over 0.11 m, the side bulging a little, the top sagging, the film's crinkles and its layer edges (soft ridges on a
slant round the side, a star on the ends) in the shape, and a mud line at its foot: two flat colours, film and mud. glTF: +Y up, the bale's foot at y = 0, centred.
"""
import json
import math
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Vector, noise

RADIUS = 0.625
HEIGHT = 1.2
SHOULDER = 0.11
AROUND = 40
UP = 14
CAP_RINGS = 6
# A lying bale's flat where it bears on the ground (m up from its lowest point).
FLAT = 0.05

WRAPS = {
    # film, mud at the foot (linear RGB)
    "white": ((0.72, 0.73, 0.70), (0.22, 0.19, 0.14)),
    "green": ((0.035, 0.085, 0.035), (0.06, 0.05, 0.035)),
    "black": ((0.018, 0.018, 0.018), (0.05, 0.042, 0.03)),
}


def profile():
    """(radius, height) along the bale's outline from the foot's middle round the shoulder up the side to the top's
    middle, with a slight bulge and the top sagging."""
    pts = []
    # The foot: from the middle out to the shoulder.
    for k in range(CAP_RINGS):
        pts.append(((RADIUS - SHOULDER) * k / CAP_RINGS, 0.0))
    # The lower shoulder: a quarter circle.
    for k in range(5):
        a = -math.pi / 2 + (math.pi / 2) * k / 4
        pts.append((RADIUS - SHOULDER + SHOULDER * math.cos(a), SHOULDER + SHOULDER * math.sin(a)))
    # The side: a bulge of 1.5 % at mid height.
    for k in range(1, UP):
        t = k / UP
        z = SHOULDER + (HEIGHT - 2 * SHOULDER) * t
        pts.append((RADIUS * (1 + 0.015 * math.sin(math.pi * t)), z))
    # The upper shoulder, a little rounder (the film pulls over it).
    for k in range(5):
        a = (math.pi / 2) * k / 4
        r = SHOULDER * 1.15
        pts.append((RADIUS - r + r * math.cos(a), HEIGHT - r + r * math.sin(a)))
    # The top: sagging 2.5 cm towards the middle.
    for k in range(1, CAP_RINGS + 1):
        x = (RADIUS - SHOULDER * 1.15) * (1 - k / CAP_RINGS)
        sag = 0.025 * (1 - (x / RADIUS) ** 2)
        pts.append((x, HEIGHT - sag))
    return pts


def build(name, seed, lying):
    bm = bmesh.new()
    pts = profile()
    rings = []
    for i, (r, z) in enumerate(pts):
        if r < 1e-6:
            rings.append([bm.verts.new((0.0, 0.0, z))])
            continue
        ring = []
        for k in range(AROUND):
            a = 2 * math.pi * k / AROUND
            ring.append(bm.verts.new((r * math.cos(a), r * math.sin(a), z)))
        rings.append(ring)
    for lo, hi in zip(rings, rings[1:]):
        for k in range(AROUND):
            k1 = (k + 1) % AROUND
            if len(lo) == 1:
                bm.faces.new((lo[0], hi[k1], hi[k]))
            elif len(hi) == 1:
                bm.faces.new((lo[k], lo[k1], hi[0]))
            else:
                bm.faces.new((lo[k], lo[k1], hi[k1], hi[k]))
    bm.normal_update()
    # Crinkles: film creases, small and stretched round the bale; the film's layer edges as soft ridges on a slant
    # round the side (each layer overlaps the last by half its width) and as a star on the ends.
    for v in bm.verts:
        p = v.co
        a = math.atan2(p.y, p.x)
        r = math.hypot(p.x, p.y)
        q = Vector((a * 3.0 + p.z * 2.0, p.z * 9.0 - a * 1.5, seed))
        d = 0.005 * noise.noise(q) + 0.0025 * noise.noise(q * 3.1)
        if r > RADIUS - SHOULDER:
            phase = (a / (2 * math.pi) * 3.0 + p.z / 0.38 + seed) % 1.0
            d += 0.004 * max(0.0, 1.0 - abs(phase - 0.5) / 0.08)
        else:
            phase = (a / (2 * math.pi) * 6.0 + seed) % 1.0
            d += 0.003 * max(0.0, 1.0 - abs(phase - 0.5) / 0.06) * min(1.0, r / 0.3)
        if r > 0.05:
            v.co += v.normal * d
    bm.normal_update()
    if lying:
        # On its side, the axis along the front (Blender's Y, glTF's Z): flattened where it bears on the ground.
        for v in bm.verts:
            x, y, z = v.co
            v.co = Vector((x, z - HEIGHT / 2, max(y + RADIUS, FLAT) - FLAT))
        bm.normal_update()
    # Mud splashed on the film at its foot: the lowest ring of faces.
    for f in bm.faces:
        f.material_index = 1 if f.calc_center_median().z < 0.05 else 0
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for p in mesh.polygons:
        p.use_smooth = True
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def material(name, rgb, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*rgb, 1.0)
    bsdf.inputs["Roughness"].default_value = rough
    return m


def main():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = Path(argv[0])
    preview = "--preview" in argv
    for i, (wrap, tones) in enumerate(WRAPS.items()):
        for lying in (False, True):
            export(out, wrap, tones, 1.7 + i, lying, preview)


def export(out, wrap, tones, seed, lying, preview):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    name = f"bale_wrapped_{wrap}" + ("_lying" if lying else "")
    obj = build(name, seed=seed, lying=lying)
    for tone, rough in zip(tones, (0.35, 0.9)):
        obj.data.materials.append(material(f"{name}_{len(obj.data.materials)}", tone, rough))
    folder = out / name
    folder.mkdir(parents=True, exist_ok=True)
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.export_scene.gltf(
        filepath=str(folder / f"{name}.glb"),
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_apply=True,
        export_normals=True,
        export_texcoords=False,
        export_materials="EXPORT",
    )
    source = {
        "name": f"Wrapped round bale ({wrap}" + (", lying)" if lying else ")"),
        "licence": "CC0 1.0",
        "url": "",
        "authors": ["ReRBR (Blender script scripts/track-maker/bale-wrapped.py)"],
        "categories": ["farm"],
    }
    (folder / "SOURCE.json").write_text(json.dumps(source, indent=2) + "\n")
    if preview:
        render(obj, folder / "preview.png")
    tris = sum(len(p.vertices) - 2 for p in obj.data.polygons)
    print(f"BALE {name}: {tris} triangles")


def render(obj, path):
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE_NEXT" if "BLENDER_EEVEE_NEXT" in {
        e.identifier for e in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items
    } else "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 640, 480
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.55, 0.6, 0.7, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.8
    scene.world = world
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy = 3.5
    sun.rotation_euler = (math.radians(50), 0, math.radians(35))
    scene.collection.objects.link(sun)
    bpy.ops.mesh.primitive_plane_add(size=8)
    ground = bpy.context.active_object
    ground.data.materials.append(material("ground", (0.12, 0.16, 0.07), 0.9))
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    cam.location = (2.6, -2.4, 1.5)
    direction = Vector((0, 0, 0.55)) - cam.location
    cam.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(cam)
    scene.camera = cam
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)


main()

"""Generate local mesh reductions from the original editor library with Blender 5."""

import json
import sys
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Vector

BUDGET = {
    "polyhaven/boulder_01": 1150,
    "sketchfab/log_pile_game_ready_2k_pbr": 1100,
    "sketchfab/traffic__delineator__post_02": 230,
    "polyhaven/old_tyre": 960,
    "polyhaven/concrete_road_barrier": 850,
    "polyhaven/concrete_road_barrier_02": 560,
    "polyhaven/tree_stump_01": 720,
    "polyhaven/tree_stump_02": 530,
    "polyhaven/rock_07": 180,
    "polyhaven/rock_09": 160,
}


def bounds(objects):
    points = np.array(
        [tuple(obj.matrix_world @ v.co) for obj in objects for v in obj.data.vertices]
    )
    return points.min(axis=0), np.ptp(points, axis=0)


def simplify(src, dst, budget):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(src))
    objects = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    origin, extent = bounds(objects)
    count = sum(len(o.data.loop_triangles) for o in objects)
    # Several pre-reduced scans have holes. Start with the intact scan instead.
    if src.parent.name == "lo":
        scan = src.parent.parent
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(scan / (scan.name + "_1k.gltf")))
        objects = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    source_count = sum(len(o.data.loop_triangles) for o in objects)
    for obj in objects:
        # Weld coincident positions across UV splits, keeping per-corner texture coordinates.
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        bmesh.ops.remove_doubles(bm, verts=list(bm.verts), dist=1e-6)
        bm.to_mesh(obj.data)
        bm.free()
        bpy.context.view_layer.objects.active = obj
        mod = obj.modifiers.new("Reduce", "DECIMATE")
        mod.ratio = budget / source_count
        bpy.ops.object.modifier_apply(modifier=mod.name)

    # The stage builder uses the mesh bounds for its collision box and foot placement.
    low, size = bounds(objects)
    for obj in objects:
        inverse = obj.matrix_world.inverted()
        for v in obj.data.vertices:
            p = np.array(obj.matrix_world @ v.co)
            v.co = inverse @ Vector(origin + (p - low) * extent / size)
        obj.data.update()
    dst.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.export_scene.gltf(filepath=str(dst), export_format="GLB", export_yup=True)
    return count, sum(len(o.data.loop_triangles) for o in objects)


def build(root, out):
    index = json.loads((root / "props-index.json").read_text())
    records = {r["id"]: r for r in index["models"]}
    models = []
    stats = {}
    for key, budget in BUDGET.items():
        record = records[key]
        path = Path("simplified") / key / "model.glb"
        folder = out / path.parent
        source = root / record["path"]
        if record["path"] == path.as_posix():
            record = json.loads((source.parent / "original.json").read_text())
            source = root / record["path"]
        stats[key] = simplify(source, out / path, budget)
        (folder / "original.json").write_text(json.dumps(record, indent=2) + "\n")
        model = dict(
            record,
            path=path.as_posix(),
            credit=record["credit"] + " · mesh simplified by ReRBR",
        )
        (folder / "SOURCE.json").write_text(json.dumps(model, indent=2) + "\n")
        models.append(model)
    (out / "props-index.json").write_text(
        json.dumps({"version": 1, "models": models}, indent=2) + "\n"
    )
    (out / "triangles.json").write_text(json.dumps(stats, indent=2) + "\n")


if __name__ == "__main__":
    build(*map(Path, sys.argv[-2:]))

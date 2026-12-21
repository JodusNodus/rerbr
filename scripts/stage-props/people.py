"""Bake a single pose from the shipped Rocketbox crowd onto its far meshes."""

import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "crowd"))
import pack

CROWD = Path(__file__).resolve().parents[2] / "crates/rbr-render/assets/crowd"
PEOPLE = [
    (
        "local_gilet",
        "Local in a gilet",
        "people",
        ("spec_m_older_gilet", "m", "idle_breathe_01", 12),
    ),
    (
        "local_jacket",
        "Local in a jacket",
        "people",
        ("spec_f_jacket_grey", "f", "idle_look_around_01", 21),
    ),
    ("fan_wave", "Waving spectator", "people", ("spec_m_denim", "m", "wave_01", 15)),
    (
        "marshal_orange",
        "Roadside marshal",
        "people",
        ("marshal_construction_orange", "m", "idle_neutral_01", 8),
    ),
]


def transform(node):
    x, y, z, w = np.array(node.get("rotation", [0, 0, 0, 1]), float)
    skew = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    mat = np.eye(4)
    mat[:3, :3] = (
        np.eye(3) + 2 * (w * skew + skew @ skew) / (x * x + y * y + z * z + w * w)
    ) * node.get("scale", 1)
    mat[:3, 3] = node.get("translation", 0)
    return mat


def pose(doc, blob, sex, clip, frame):
    clips, data = pack.read(CROWD / f"clips_{sex}.glb")
    anim = next(a for a in clips["animations"] if a["name"] == clip)
    nodes = {n["name"]: n for n in doc["nodes"]}
    for c in anim["channels"]:
        joint = clips["nodes"][c["target"]["node"]]
        node = nodes[joint["name"]]
        key = c["target"]["path"]
        values = pack.values(clips, data, anim["samplers"][c["sampler"]]["output"])
        v = np.array(values[min(frame, len(values) - 1)])
        if key == "translation":
            v *= node[key][1] / joint[key][1]
        node[key] = v
    world = {}

    def visit(i, parent):
        node = doc["nodes"][i]
        world[i] = parent @ transform(node)
        for child in node.get("children", []):
            visit(child, world[i])

    for i in doc["scenes"][0]["nodes"]:
        visit(i, np.eye(4))
    (skin,) = doc["skins"]
    inverse = (
        np.array(pack.values(doc, blob, skin["inverseBindMatrices"]))
        .reshape(-1, 4, 4)
        .transpose(0, 2, 1)
    )
    return np.array([world[i] for i in skin["joints"]]) @ inverse


def export(path, figure, sex, clip, frame):
    doc, blob = pack.read(CROWD / f"{figure}.glb")
    palette = pose(doc, blob, sex, clip, frame)
    parts = []
    for node in doc["nodes"]:
        if "mesh" not in node or not node["name"].endswith("_lod"):
            continue
        for prim in doc["meshes"][node["mesh"]]["primitives"]:
            attrs = {
                k: np.array(pack.values(doc, blob, i))
                for k, i in prim["attributes"].items()
            }
            skin = np.einsum(
                "ni,nijk->njk", attrs["WEIGHTS_0"], palette[attrs["JOINTS_0"]]
            )
            rot = skin[:, :3, :3]
            pos = np.einsum("nij,nj->ni", rot, attrs["POSITION"]) + skin[:, :3, 3]
            norm = np.einsum("nij,nj->ni", rot, attrs["NORMAL"])
            norm /= np.maximum(np.linalg.norm(norm, axis=1, keepdims=True), 1e-8)
            parts.append((pos, norm, attrs["TEXCOORD_0"], prim))
    points = np.vstack([p[0] for p in parts])
    dims = np.ptp(points, axis=0)
    base = points.min(axis=0) + dims * [0.5, 0, 0.5]
    writer = pack.Writer()
    tris = 0
    primitives = []
    for pos, norm, uv, prim in parts:
        indices = pack.values(doc, blob, prim["indices"])
        tris += len(indices) // 3
        primitives.append(
            {
                "attributes": {
                    "POSITION": writer.accessor(
                        pos - base, "VEC3", 5126, target=34962, bounds=True
                    ),
                    "NORMAL": writer.accessor(norm, "VEC3", 5126, target=34962),
                    "TEXCOORD_0": writer.accessor(uv, "VEC2", 5126, target=34962),
                },
                "indices": writer.accessor(indices, "SCALAR", 5123, target=34963),
                "material": prim["material"],
            }
        )
    out = {
        k: doc[k] for k in ("materials", "images", "textures", "samplers") if k in doc
    }
    for image in out["images"]:
        view = doc["bufferViews"][image["bufferView"]]
        offset = view.get("byteOffset", 0)
        image["bufferView"] = writer.view(blob[offset : offset + view["byteLength"]])
    out.update(
        scene=0,
        scenes=[{"nodes": [0]}],
        nodes=[{"mesh": 0, "name": path.stem}],
        meshes=[{"primitives": primitives}],
    )
    pack.write(path, out, writer, copyright=(CROWD / "LICENSE").read_text())
    return dims[[0, 2, 1]].round(3).tolist(), tris

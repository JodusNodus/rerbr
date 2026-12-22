"""Small indexed meshes for static roadside objects. Author in metres, Z up, front -Y."""

import io
import json
import math
import struct
from functools import lru_cache

import numpy as np
from PIL import Image, ImageDraw, ImageFont

import belgium
import weather

COLOURS = {
    "cab": (56, 83, 94),
    "straw": (186, 151, 78),
    "pied_calf": (232, 224, 202),
    "pied_grazer": (222, 220, 203),
    "pied": (226, 222, 204),
    "pied_red": (224, 218, 191),
    "hide": (39, 35, 32),
    "chestnut": (130, 64, 37),
    "muzzle": (178, 125, 108),
    "oak": (145, 117, 85),
    "pine": (174, 143, 101),
    "tar": (88, 70, 53),
    "bark": (82, 67, 55),
    "end": (196, 159, 111),
    "slate": (65, 73, 79),
    "stone": (150, 143, 130),
    "brick": (146, 77, 54),
    "lime": (191, 181, 154),
    "iron": (57, 63, 66),
    "zinc": (151, 158, 158),
    "rust": (126, 67, 38),
    "rubber": (35, 36, 37),
    "black": (20, 23, 24),
    "ivory": (228, 223, 201),
    "red": (182, 38, 29),
    "gold": (242, 165, 28),
    "green": (53, 87, 72),
    "enamel": (91, 137, 128),
    "blue": (34, 73, 108),
    "orange": (235, 84, 18),
    "stripes": (233, 227, 208),
    "label": (27, 55, 81),
    "danger": (205, 211, 199),
    "distance": (221, 218, 198),
    "tread": (39, 39, 40),
}
TILE = 256


@lru_cache(None)
def tile(key):
    """Deterministic material swatches. The long axis of a beam runs along U."""
    rng = np.random.default_rng(sum((i + 1) * ord(c) for i, c in enumerate(key)))

    def field(w, h):
        return np.asarray(
            Image.fromarray(rng.standard_normal((h, w)).astype("f")).resize(
                (TILE, TILE), Image.Resampling.BICUBIC
            )
        )

    y, x = np.mgrid[:TILE, :TILE]
    stain = field(9, 8)
    fine = field(256, 256)
    n = 0.044 * stain + 0.045 * fine + 0.025 * field(41, 49)
    if key in ("oak", "pine", "tar", "bark"):
        warp = y + 2.4 * field(4, 5) + 1.4 * np.sin(x / 47 + y / 28)
        n += 0.06 * np.sin(warp * 1.65) + 0.12 * field(5, 102) + 0.09 * field(4, 31)
        n -= 0.35 * (field(9, 151) < -1.6)
        if key == "bark":
            n += 0.17 * field(17, 61) + 0.12 * fine
    if key == "end":
        r = np.hypot(x - 123, y - 135) + field(5, 5)
        n += 0.07 * np.sin(r * 1.5) - 0.22 * (r > 107)
    if key in ("stone", "slate", "brick", "lime"):
        n += 0.09 * fine + 0.06 * field(22, 16) - 0.29 * (fine > 1.65)
    if key in ("zinc", "iron", "rust"):
        n += 0.09 * field(58, 62) + 0.06 * field(6, 25)
    if key == "tread":
        n -= 0.46 * (((x + np.abs(y - 128) * 0.45) % 26 < 4) | ((y % 55) < 5))
    base = key
    if key.startswith("be_"):
        base = "blue" if key == "be_distance" else "ivory"
    rgb = np.broadcast_to(np.array(COLOURS[base], float), (TILE, TILE, 3)).copy()
    if key.startswith("pied"):
        # The two horizontal edges meet under the belly. Keep the throat dark.
        patches = (
            field(7, 7) + 0.36 * field(15, 14) + 0.13 * field(36, 38) + 0.055 * fine
        )
        patches += (
            0.38 - 1.65 * (np.abs(y - 128) / 128) ** 5 + np.maximum(x - 178, 0) / 20
        )
        rgb[patches > 0] = COLOURS[
            "chestnut" if key in ("pied_red", "pied_calf") else "hide"
        ]
        n += 0.05 * field(44, 110) - 0.22 * (np.abs(y - 128) / 128) ** 3
    if key == "cab":
        n = (
            0.24 * (x / 256 - 0.5)
            + 0.19 * (y / 256 - 0.5)
            + 0.18 * ((x + y * 0.6) % 225 < 44)
        )
    if key == "straw":
        n += 0.18 * field(21, 170) + 0.08 * fine
    if key == "stripes":
        rgb[((x + y * 0.19) % 64) < 31] = [190, 35, 27]
    if key in ("stripes", "green", "gold", "orange", "ivory", "red", "blue", "zinc"):
        chips = (fine + 0.9 * field(53, 34) + stain * 0.63) > 2.94
        rgb[chips] = [103, 83, 64]
    img = Image.fromarray(np.clip(rgb * (1 + n[:, :, None]), 0, 255).astype("uint8"))
    draw = ImageDraw.Draw(img)
    if key in ("label", "distance"):
        col = "#f5ecd4" if key == "label" else "#24282c"
        draw.rounded_rectangle((7, 7, 248, 248), 12, outline=col, width=6)
        draw.text(
            (128, 128),
            "27" if key == "label" else "12",
            font=ImageFont.truetype("DejaVuSans-Bold.ttf", 154),
            fill=col,
            anchor="mm",
        )
    if key == "danger":
        draw.polygon([(128, 9), (9, 232), (247, 232)], "#191914")
        draw.polygon([(128, 33), (28, 220), (228, 220)], "#ffbf17")
        draw.polygon(
            [(150, 69), (90, 147), (126, 140), (111, 199), (170, 116), (132, 121)],
            "#161a16",
        )
    if key.startswith("be_"):
        belgium.artwork(img, key)
    return img


def axes(a, b):
    v = np.subtract(b, a)
    v = v / np.linalg.norm(v)
    u = np.cross(v, (0, 0, 1) if abs(v[2]) < 0.98 else (0, 1, 0))
    u /= np.linalg.norm(u)
    return u, np.cross(v, u)


class Model:
    def __init__(self):
        self.faces = []

    def face(self, points, key, uv=None):
        pts = np.array(points, float)
        if uv is None:
            uv = [(0, 1), (1, 1), (1, 0), (0, 0)][: len(pts)]
        self.faces.append((pts, key, uv))

    def beam(self, a, b, width, depth, key, bevel=0):
        u, v = axes(a, b)
        w, h = width / 2, depth / 2
        k = min(bevel, w * 0.45, h * 0.45)
        shape = (
            [(-w, -h), (w, -h), (w, h), (-w, h)]
            if not k
            else [
                (-w + k, -h),
                (w - k, -h),
                (w, -h + k),
                (w, h - k),
                (w - k, h),
                (-w + k, h),
                (-w, h - k),
                (-w, -h + k),
            ]
        )
        edges = np.array([u * x + v * y for x, y in shape])
        self.sides(a + edges, b + edges, key)
        uv = [(x / width + 0.5, y / depth + 0.5) for x, y in shape]
        end = "end" if key in ("oak", "tar", "pine") else key
        self.face(a + edges[::-1], end, uv[::-1])
        self.face(b + edges, end, uv)

    def sides(self, a, b, key):
        for i in range(len(a)):
            self.face([b[i - 1], a[i - 1], a[i], b[i]], key)

    def box(self, p, size, key, bevel=0):
        x, y, z = p
        w, d, h = size
        self.beam((x - w / 2, y, z), (x + w / 2, y, z), d, h, key, bevel)

    def tube(self, a, b, r, key, n=10, end=None, r2=None):
        u, v = axes(a, b)
        vec = np.array(
            [
                u * math.cos(i * math.tau / n) + v * math.sin(i * math.tau / n)
                for i in range(n)
            ]
        )
        lo, hi = a + vec * r, b + vec * (r if r2 is None else r2)
        for i in range(n):
            j = (i + 1) % n
            self.face(
                [hi[i], lo[i], lo[j], hi[j]],
                key,
                [(1, i / n), (0, i / n), (0, (i + 1) / n), (1, (i + 1) / n)],
            )
        uv = [
            (
                0.5 + 0.5 * math.cos(i * math.tau / n),
                0.5 + 0.5 * math.sin(i * math.tau / n),
            )
            for i in range(n)
        ]
        self.face(lo[::-1], end or key, uv[::-1])
        self.face(hi, end or key, uv)

    def panel(self, x, y, z, w, h, key):
        self.face(
            [
                (x - w / 2, y, z - h / 2),
                (x + w / 2, y, z - h / 2),
                (x + w / 2, y, z + h / 2),
                (x - w / 2, y, z + h / 2),
            ],
            key,
        )

    def save(self, path, cutout=None, *, smooth=False, opaque=False, weathered=True):
        atlas = cutout
        if cutout is None:
            keys = sorted(set(k for _, k, _ in self.faces))
            cols = math.ceil(math.sqrt(len(keys)))
            assert cols <= 4
            size = cols * TILE
            atlas = Image.new("RGB", (size, size))
            for i, k in enumerate(keys):
                swatch = tile(k) if not weathered else weather.age(tile(k), k, path.stem)
                atlas.paste(swatch, ((i % cols) * TILE, (i // cols) * TILE))
        png = io.BytesIO()
        atlas.save(png, format="PNG")
        pos, norm, uv, indices = [], [], [], []
        for pts, k, coords in self.faces:
            normal = np.cross(pts[1] - pts[0], pts[2] - pts[0])
            assert np.linalg.norm(normal) > 1e-10
            normal /= np.linalg.norm(normal)
            start = len(pos)
            for t in range(2, len(pts)):
                indices.extend([start, start + t - 1, start + t])
            pos.extend(pts)
            norm.extend([normal] * len(pts))
            if cutout is not None:
                uv.extend(coords)
            else:
                i = keys.index(k)
                uv.extend(
                    (
                        np.array(coords) * (TILE - 10)
                        + 5
                        + np.array([i % cols, i // cols]) * TILE
                    )
                    / size
                )
        pos = np.array(pos)
        if smooth:
            # Merge the shading normals across UV seams without welding texture coordinates.
            _, shared = np.unique(pos, axis=0, return_inverse=True)
            shared = shared.reshape(-1)
            sums = np.zeros((shared.max() + 1, 3))
            np.add.at(sums, shared, norm)
            length = np.linalg.norm(sums, axis=1, keepdims=True)
            norm = np.where(
                length[shared] > 1e-8, (sums / np.maximum(length, 1e-8))[shared], norm
            )
        dims = np.ptp(pos, axis=0)
        pos -= pos.min(axis=0) + dims * [0.5, 0.5, 0]

        def frame(a):
            return np.array(a, dtype="<f4")[:, [0, 2, 1]] * [1, 1, -1]

        vertices = frame(pos).astype("<f4")
        assert len(pos) < 65536
        data = bytearray()
        views = []

        def append(buf):
            views.append(dict(buffer=0, byteOffset=len(data), byteLength=len(buf)))
            data.extend(buf)
            data.extend(bytes(-len(data) % 4))

        access = []
        for a, kind in [
            (vertices, "VEC3"),
            (frame(norm).astype("<f4"), "VEC3"),
            (np.array(uv, "<f4"), "VEC2"),
            (np.array(indices, "<u2"), "SCALAR"),
        ]:
            access.append(
                dict(
                    bufferView=len(views),
                    componentType=5123 if kind == "SCALAR" else 5126,
                    count=len(a),
                    type=kind,
                )
            )
            append(a.tobytes())
        access[0].update(
            min=vertices.min(axis=0).tolist(), max=vertices.max(axis=0).tolist()
        )
        append(png.getvalue())
        doc = dict(
            asset=dict(version="2.0", generator="ReRBR stage props"),
            scene=0,
            scenes=[dict(nodes=[0])],
            nodes=[dict(mesh=0, name=path.stem)],
            buffers=[dict(byteLength=len(data))],
            bufferViews=views,
            accessors=access,
            images=[dict(bufferView=4, mimeType="image/png")],
            textures=[dict(source=0)],
            materials=[
                dict(
                    pbrMetallicRoughness=dict(
                        baseColorTexture=dict(index=0),
                        metallicFactor=0,
                        roughnessFactor=0.78,
                    )
                )
            ],
            meshes=[
                dict(
                    primitives=[
                        dict(
                            attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2),
                            indices=3,
                            material=0,
                        )
                    ]
                )
            ],
        )
        if cutout is not None and not opaque:
            doc["materials"][0].update(
                alphaMode="MASK", alphaCutoff=0.5, doubleSided=True
            )
        meta = json.dumps(doc, separators=(",", ":")).encode()
        meta += b" " * (-len(meta) % 4)
        path.write_bytes(
            struct.pack(
                "<4sIIII", b"glTF", 2, 28 + len(meta) + len(data), len(meta), 0x4E4F534A
            )
            + meta
            + struct.pack("<II", len(data), 0x004E4942)
            + data
        )
        return dims.round(3).tolist(), len(indices) // 3

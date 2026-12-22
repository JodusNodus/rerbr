#!/usr/bin/env python3
"""Packs Blender's crowd .glb (`rb.py`) into the shipped ones (`crates/rbr-render/assets/crowd/`).

    pack.py IN_DIR OUT_DIR

- A figure (`<name>.glb`): its tree, skin, meshes, materials and images as Blender wrote them (the images were
  sized and toned before, `build.sh`), no animation; the weights as normalised bytes, attributes the renderer does
  not read (tangents, colours) dropped.
- A clip set (`clips_m.glb`, `clips_f.glb`): the skeleton's nodes and the animations only, resampled to RATE
  samples a second (WALK_RATE for the walk and the run): a rotation channel per bone as normalised shorts, a
  single key when it does not change, the hips' translation as floats, no scale, nothing for the face's bones.

Standard library only.
"""
import json, math, os, struct, sys

RATE = 15
WALK_RATE = 30
FACE = ("Bip01 Head",)  # the face's bones are the head's descendants: kept still


def read(path):
    with open(path, "rb") as source:
        data = source.read()
    magic, _, _ = struct.unpack_from("<4sII", data, 0)
    assert magic == b"glTF", path
    n, kind = struct.unpack_from("<II", data, 12)
    doc = json.loads(data[20:20 + n])
    off = 20 + n
    bn, _ = struct.unpack_from("<II", data, off)
    return doc, data[off + 8:off + 8 + bn]


COMPONENTS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
FORMATS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}


def values(doc, blob, index):
    a = doc["accessors"][index]
    view = doc["bufferViews"][a["bufferView"]]
    n = COMPONENTS[a["type"]]
    fmt = FORMATS[a["componentType"]]
    size = struct.calcsize(fmt)
    stride = view.get("byteStride", size * n)
    base = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    out = []
    for i in range(a["count"]):
        v = struct.unpack_from(f"<{n}{fmt}", blob, base + i * stride)
        if a.get("normalized"):
            v = tuple(x / {5121: 255, 5123: 65535, 5120: 127, 5122: 32767}[a["componentType"]] for x in v)
        out.append(v if n > 1 else v[0])
    return out


class Writer:
    """A new binary chunk with its views and accessors."""

    def __init__(self):
        self.blob = bytearray()
        self.views = []
        self.accessors = []

    def view(self, data, target=None):
        while len(self.blob) % 4:
            self.blob.append(0)
        v = {"buffer": 0, "byteOffset": len(self.blob), "byteLength": len(data)}
        if target:
            v["target"] = target
        self.blob += data
        self.views.append(v)
        return len(self.views) - 1

    def accessor(self, items, kind, ctype, normalized=False, target=None, bounds=False):
        n = COMPONENTS[kind]
        fmt = FORMATS[ctype]
        flat = [x for v in items for x in (v if n > 1 else (v,))]
        a = {"bufferView": self.view(struct.pack(f"<{len(flat)}{fmt}", *flat), target), "componentType": ctype,
             "count": len(items), "type": kind}
        if normalized:
            a["normalized"] = True
        if bounds:
            cols = list(zip(*[v if n > 1 else (v,) for v in items]))
            a["min"] = [min(c) for c in cols]
            a["max"] = [max(c) for c in cols]
        self.accessors.append(a)
        return len(self.accessors) - 1


COPYRIGHT = ("Microsoft Rocketbox avatars and animations (MIT), Copyright (c) 2020 Microsoft; "
             "vest, camera, push and far LOD by the ReRBR authors")


def write(path, doc, w, copyright=COPYRIGHT):
    doc["buffers"] = [{"byteLength": len(w.blob)}]
    doc["bufferViews"] = w.views
    doc["accessors"] = w.accessors
    doc["asset"] = {"version": "2.0", "generator": "ReRBR scripts/crowd/pack.py", "copyright": copyright}
    js = json.dumps(doc, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    blob = bytes(w.blob) + b"\0" * (-len(w.blob) % 4)
    out = struct.pack("<4sII", b"glTF", 2, 12 + 8 + len(js) + 8 + len(blob))
    out += struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(blob), 0x004E4942) + blob
    open(path, "wb").write(out)
    return len(out)


def bytes_weights(ws):
    """Weights as bytes summing to 255."""
    out = []
    for w in ws:
        total = sum(w) or 1.0
        q = [round(x / total * 255) for x in w]
        q[q.index(max(q))] += 255 - sum(q)
        out.append(tuple(q))
    return out


def figure(src, dst, copyright=COPYRIGHT):
    doc, blob = read(src)
    w = Writer()
    for mesh in doc["meshes"]:
        for prim in mesh["primitives"]:
            attrs = {}
            for key, index in prim["attributes"].items():
                a = doc["accessors"][index]
                vals = values(doc, blob, index)
                if key == "POSITION":
                    attrs[key] = w.accessor(vals, "VEC3", 5126, target=34962, bounds=True)
                elif key == "TEXCOORD_0" and all(0.0 <= x <= 1.0 for v in vals for x in v):
                    q = [tuple(round(x * 65535) for x in v) for v in vals]
                    attrs[key] = w.accessor(q, "VEC2", 5123, normalized=True, target=34962)
                elif key in ("NORMAL", "TEXCOORD_0"):
                    attrs[key] = w.accessor(vals, a["type"], 5126, target=34962)
                elif key == "JOINTS_0":
                    ctype = 5121 if max(max(v) for v in vals) < 256 else 5123
                    attrs[key] = w.accessor(vals, "VEC4", ctype, target=34962)
                elif key == "WEIGHTS_0":
                    attrs[key] = w.accessor(bytes_weights(vals), "VEC4", 5121, normalized=True, target=34962)
            prim["attributes"] = attrs
            idx = values(doc, blob, prim["indices"])
            prim["indices"] = w.accessor(idx, "SCALAR", 5123 if max(idx) < 65536 else 5125, target=34963)
    for skin in doc.get("skins", []):
        skin["inverseBindMatrices"] = w.accessor(values(doc, blob, skin["inverseBindMatrices"]), "MAT4", 5126)
    for image in doc.get("images", []):
        v = doc["bufferViews"][image["bufferView"]]
        start = v.get("byteOffset", 0)
        image["bufferView"] = w.view(blob[start:start + v["byteLength"]])
        image.pop("name", None)
    doc.pop("animations", None)
    doc.pop("extras", None)
    for node in doc["nodes"]:
        node.pop("extras", None)
    return write(dst, doc, w, copyright)


def slerp(a, b, f):
    d = sum(x * y for x, y in zip(a, b))
    if d < 0:
        b, d = tuple(-x for x in b), -d
    if d > 0.9995:
        q = tuple(x + (y - x) * f for x, y in zip(a, b))
    else:
        th = math.acos(d)
        s = math.sin(th)
        q = tuple((math.sin((1 - f) * th) * x + math.sin(f * th) * y) / s for x, y in zip(a, b))
    n = math.sqrt(sum(x * x for x in q))
    return tuple(x / n for x in q)


def resample(times, vals, rate, mix):
    end = times[-1]
    count = max(1, round(end * rate)) + 1
    out_t, out_v = [], []
    i = 0
    for k in range(count):
        t = min(end, k / rate)
        while i + 1 < len(times) and times[i + 1] < t:
            i += 1
        j = min(i + 1, len(times) - 1)
        f = 0.0 if j == i else max(0.0, min(1.0, (t - times[i]) / (times[j] - times[i])))
        out_t.append(t)
        out_v.append(mix(vals[i], vals[j], f))
    return out_t, out_v


def clips(src, dst):
    doc, blob = read(src)
    names = [n.get("name", "") for n in doc["nodes"]]
    children = {i: n.get("children", []) for i, n in enumerate(doc["nodes"])}
    face = set()
    for i, name in enumerate(names):
        if name in FACE:
            stack = list(children[i])
            while stack:
                k = stack.pop()
                face.add(k)
                stack.extend(children[k])
    w = Writer()
    animations = []
    for anim in doc["animations"]:
        rate = WALK_RATE if anim["name"].startswith(("walk", "run")) else RATE
        times_index, one_index = None, None
        samplers, channels = [], []
        for ch in anim["channels"]:
            node, path = ch["target"]["node"], ch["target"]["path"]
            if node in face or path == "scale" or (path == "translation" and names[node] != "Bip01 Pelvis"):
                continue
            s = anim["samplers"][ch["sampler"]]
            t = values(doc, blob, s["input"])
            v = values(doc, blob, s["output"])
            if path == "rotation":
                t, v = resample(t, v, rate, slerp)
                v = [q if q[3] >= 0 else tuple(-x for x in q) for q in v]
            else:
                t, v = resample(t, v, rate, lambda a, b, f: tuple(x + (y - x) * f for x, y in zip(a, b)))
            still = all(max(abs(x - y) for x, y in zip(q, v[0])) < 2e-4 for q in v)
            if still:
                if one_index is None:
                    one_index = w.accessor([0.0], "SCALAR", 5126, bounds=True)
                inp, v = one_index, v[:1]
            else:
                if times_index is None:
                    times_index = w.accessor(t, "SCALAR", 5126, bounds=True)
                inp = times_index
            if path == "rotation":
                out = w.accessor([tuple(round(x * 32767) for x in q) for q in v], "VEC4", 5122, normalized=True)
            else:
                out = w.accessor(v, "VEC3", 5126)
            samplers.append({"input": inp, "output": out, "interpolation": "LINEAR"})
            channels.append({"sampler": len(samplers) - 1, "target": {"node": node, "path": path}})
        animations.append({"name": anim["name"], "samplers": samplers, "channels": channels})
    for node in doc["nodes"]:
        node.pop("mesh", None)
        node.pop("skin", None)
        node.pop("extras", None)
    for key in ("meshes", "skins", "materials", "textures", "images", "samplers", "extras"):
        doc.pop(key, None)
    doc["animations"] = animations
    return write(dst, doc, w)


def main():
    src, dst = sys.argv[1], sys.argv[2]
    os.makedirs(dst, exist_ok=True)
    total = 0
    for name in sorted(os.listdir(src)):
        if not name.endswith(".glb"):
            continue
        pack = clips if name.startswith("clips_") else figure
        size = pack(os.path.join(src, name), os.path.join(dst, name))
        total += size
        print(f"{name}: {size / 1e3:.0f} kB")
    print(f"total: {total / 1e6:.2f} MB")


if __name__ == "__main__":
    main()

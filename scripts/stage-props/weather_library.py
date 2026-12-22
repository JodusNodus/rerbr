"""Bake local weathered variants of imported furniture and plastic-wrapped bales.

Keep source files, UVs, credits and non-colour maps. Never bundle these in
the generated ReRBR pack. Run after selecting the desired mesh reductions.
"""
import argparse
import io
import json
from pathlib import Path
import struct

import numpy as np
from PIL import Image

from install import replace_index
from people import pack
from weather import age


def finish(name):
    for key, tokens in [
        ("rubber", ("tyre", "bags", "wrapped")),
        ("stone", ("concrete", "stone")),
        ("oak", ("wood", "picnic", "crate", "hay_bales")),
        ("zinc", ("guardrail", "pole", "lamp", "gate")),
        ("panel", ("delineator", "light")),
    ]:
        if any(token in name for token in tokens):
            return key
    return "iron"


def bake(path, name):
    if path.suffix == ".glb":
        doc, blob = pack.read(path)
    else:
        doc = json.loads(path.read_bytes())
        buf, = doc["buffers"]
        blob = (path.parent / buf["uri"]).read_bytes()

    # Collect all embedded and external images before rebuilding the views.
    images = doc.setdefault("images", [])
    views = doc["bufferViews"]
    pixels = []
    for image in images:
        if "uri" in image:
            pixels.append((path.parent / image.pop("uri")).read_bytes())
        else:
            view = views[image["bufferView"]]
            start = view.get("byteOffset", 0)
            pixels.append(blob[start:start + view["byteLength"]])

    def append_view(data):
        blob_out.extend(bytes(-len(blob_out) % 4))
        views.append(dict(buffer=0, byteLength=len(data), byteOffset=len(blob_out)))
        blob_out.extend(data)
        return len(views) - 1

    # These exports use dedicated views for embedded images. Copy the
    # other views verbatim, including tangents, joints and packed normals.
    embedded = {im["bufferView"] for im in images if "bufferView" in im}
    blob_out = bytearray()
    for i, view in enumerate(views):
        if i not in embedded:
            start = view.get("byteOffset", 0)
            blob_out.extend(bytes(-len(blob_out) % 4))
            view["byteOffset"] = len(blob_out)
            blob_out.extend(blob[start:start + view["byteLength"]])

    colour = set()
    for mat in doc["materials"]:
        pbr = mat.setdefault("pbrMetallicRoughness", {})
        if "baseColorTexture" in pbr:
            colour.add(doc["textures"][pbr["baseColorTexture"]["index"]]["source"])
        elif name.startswith("rerbr/bale_wrapped"):
            # Flat wrap materials have neither photos nor UVs. Give each
            # one a small diffuse tile and project the mesh along a diagonal.
            rgb = np.asarray(pbr.pop("baseColorFactor")[:3])
            photo = Image.new("RGB", (256, 256), tuple((rgb ** (1/2.2)*255).astype(int)))
            buf = io.BytesIO()
            photo.save(buf, "PNG")
            colour.add(len(images))
            pbr["baseColorTexture"] = dict(index=len(doc.setdefault("textures", [])))
            doc["textures"].append(dict(source=len(images)))
            images.append(dict(mimeType="image/png"))
            pixels.append(buf.getvalue())
    if not colour:
        raise ValueError(f"No diffuse texture in {name}")
    if name.startswith("rerbr/bale_wrapped"):
        for mesh in doc["meshes"]:
            for primitive in mesh["primitives"]:
                attr = primitive["attributes"]
                points = np.array(pack.values(doc, blob_out, attr["POSITION"]))
                uv = points @ np.array([[1, 0], [0, -1], [0.52, -0.31]])
                uv = (uv - uv.min(0)) / np.ptp(uv, 0)
                attr["TEXCOORD_0"] = len(doc["accessors"])
                doc["accessors"].append(dict(
                    bufferView=append_view(uv.astype("<f4").tobytes()),
                    componentType=5126, count=len(uv), type="VEC2",
                ))
    for i, (image, data) in enumerate(zip(images, pixels)):
        if i in colour:
            source = Image.open(io.BytesIO(data))
            rgb = source.convert("RGB")
            # Modulate the scan gently. Calculate the stain at up to 1K
            # without blurring the original high-frequency detail.
            small = rgb.copy()
            small.thumbnail((1024, 1024))
            worn = age(small, finish(name), name + str(i))
            strength = 0.9 if "wrapped" in name else 0.46
            delta = np.asarray(worn, float) - np.asarray(small, float)
            bands = []
            for ch, band in enumerate(rgb.split()):
                change = Image.fromarray(delta[:, :, ch].astype("f")).resize(rgb.size)
                bands.append(Image.fromarray(np.clip(np.asarray(band) + strength*np.asarray(change), 0, 255).astype("uint8")))
            result = Image.merge("RGB", bands)
            if "A" in source.getbands():
                result.putalpha(source.getchannel("A"))
            buf = io.BytesIO()
            result.save(buf, "JPEG" if source.format == "JPEG" else "PNG", quality=94)
            data = buf.getvalue()
        if "mimeType" not in image:
            image["mimeType"] = Image.MIME[Image.open(io.BytesIO(data)).format]
        if "bufferView" in image:
            view = views[image["bufferView"]]
            blob_out.extend(bytes(-len(blob_out) % 4))
            view.update(byteOffset=len(blob_out), byteLength=len(data))
            blob_out.extend(data)
        else:
            image["bufferView"] = append_view(data)
    doc["buffers"] = [dict(byteLength=len(blob_out))]
    meta = json.dumps(doc, separators=(",", ":")).encode()
    meta += b" " * (-len(meta) % 4)
    blob_out.extend(bytes(-len(blob_out) % 4))
    return (struct.pack("<4sIIII", b"glTF", 2, 28+len(meta)+len(blob_out), len(meta), 0x4E4F534A)
            + meta + struct.pack("<II", len(blob_out), 0x004E4942) + blob_out)


def select(root, restore):
    index = root / "props-index.json"
    before = index.read_bytes()
    data = json.loads(before)
    for record in data["models"]:
        key = record["id"]
        if not (key.startswith(("polyhaven/", "sketchfab/", "rerbr/bale_wrapped"))
                and record["category"] in ("farm", "furniture", "roadworks")):
            continue
        if record["licence"] not in ("CC0 1.0", "CC-BY-4.0"):
            raise ValueError(f"Check licence of {key}")
        folder = root / "weathered" / key
        original = folder / "original.json"
        if record["path"].startswith("weathered/"):
            record.update(json.loads(original.read_bytes()))
        if restore:
            continue
        folder.mkdir(parents=True, exist_ok=True)
        model = bake(root / record["path"], key)
        original.write_text(json.dumps(record, indent=2))
        dest = folder / "model.glb"
        dest.write_bytes(model)
        record.update(path=dest.relative_to(root).as_posix(), credit=record["credit"] + " · weathering by ReRBR")
        (folder / "SOURCE.json").write_text(json.dumps(record, indent=2))
    replace_index(index, before, data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=Path)
    parser.add_argument("--restore", action="store_true")
    args = parser.parse_args()
    select(args.library, args.restore)

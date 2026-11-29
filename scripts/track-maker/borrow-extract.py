#!/usr/bin/env python3 -I
"""Extract the borrowed assets (LOCAL ONLY, never in git) from the player's installs into
~/rerbr-tracks/assets/borrowed/ and write the set file `set-a.json` (see crates/rbr-track-maker/src/borrowed.rs).

  borrow-extract.py [OUT_DIR]          needs RBR_RSF (the RSF install, Comb I) and the Assetto Corsa install's Crequy folder
                                       (CREQUY env, default the Steam library path of notes/assetto.md); the KN5 textures
                                       come from `cargo build --release --example borrow_kn5` (BORROW_KN5 env or target/).

Every folder written holds a SOURCE.json {"borrowed": true, "source_stage", "source_file", "author", "note"}.
Nothing here is needed to build or test the repository.
"""
import io, json, os, subprocess, sys, zipfile
import numpy as np
from PIL import Image
from scipy import ndimage as ndi

HOME = os.path.expanduser("~")
OUT = sys.argv[1] if len(sys.argv) > 1 else f"{HOME}/rerbr-tracks/assets/borrowed"
RSF = os.environ["RBR_RSF"]
COMB_RBZ = f"{RSF}/Maps/621-Comb-I/track-621_E_textures.rbz"
CREQUY = os.environ.get("CREQUY", "/mnt/data/SteamLibrary/steamapps/common/assettocorsa/content/tracks/crequy")
KN5 = os.environ.get("BORROW_KN5", os.path.join(os.path.dirname(__file__), "../../target/release/examples/borrow_kn5"))
NOTE = "replace before publishing"
assets = []


def source(folder, stage, file, author, use):
    os.makedirs(folder, exist_ok=True)
    json.dump({"borrowed": True, "source_stage": stage, "source_file": file, "author": author, "note": NOTE},
              open(f"{folder}/SOURCE.json", "w"), indent=1)
    if use:
        assets.append({"use": use, "path": os.path.relpath(folder, OUT), "source_stage": stage, "source_file": file,
                       "author": author})


def comb(name):
    z = zipfile.ZipFile(COMB_RBZ)
    return Image.open(io.BytesIO(z.read(f"track-621_E_textures/damp/{name}.dds"))).convert("RGBA")


def crequy(kn5, names):
    tmp = f"{OUT}/.crequy-tex"
    subprocess.run([KN5, "tex", f"{CREQUY}/{kn5}", tmp, *names], check=True, stdout=subprocess.DEVNULL)
    return tmp


def fit(im, side):
    im.thumbnail((side, side), Image.LANCZOS)
    return im


def ground():
    """Slot folders the detail pack reads (`*diff*.png`): luminance gains tiled over 1.25-2.5 m."""
    base = f"{OUT}/ground"
    tmp = crequy("terrain.kn5", ["grass01.dds", "grass02.dds", "grass03.dds"])
    for slot, img, stage, file, author in [
        ("mud_grass", Image.open(f"{tmp}/grass02.dds"), "Crequy 2025", "terrain.kn5 grass02.dds", "JCRR"),
        ("rock_schist", comb("Rock-Outcrop-02_T"), "Comb I", "track-621_E_textures.rbz Rock-Outcrop-02_T.dds",
         "Edd Hartley"),
    ]:
        d = f"{base}/{slot}"
        source(d, stage, file, author, None)
        fit(img.convert("RGB"), 2048).save(f"{d}/{slot}_diff.png")
    json.dump({"borrowed": True}, open(f"{base}/SOURCE.json", "w"))
    assets.append({"use": "ground", "path": "ground", "source_stage": "Crequy 2025 (mud_grass), Comb I (rock_schist)", "source_file": "see ground/*/SOURCE.json", "author": "JCRR, Edd Hartley"})


def crop(im, rect, scale=1.0):
    """The sprite whose pixels centre inside `rect` (x0, y0, x1, y1 in 4096 px), the others in the window cleared."""
    x0, y0, x1, y1 = [int(v) for v in rect]
    a = np.asarray(im)[y0:y1, x0:x1].copy()
    alpha = a[:, :, 3] > 40
    lab, k = ndi.label(ndi.binary_dilation(alpha, iterations=6))
    cy, cx = np.array(ndi.center_of_mass(lab > 0, lab, range(1, k + 1))).T if k else ([], [])
    keep = [i + 1 for i in range(k) if x1 - x0 > 0 and 0.08 * (x1 - x0) < cx[i] < 0.92 * (x1 - x0)
            and 0.05 * (y1 - y0) < cy[i] < 0.97 * (y1 - y0)]
    mask = np.isin(lab, keep) & alpha
    a[~mask, 3] = 0
    return tight(Image.fromarray(a))


def tight(im, pad=2):
    box = Image.fromarray(np.asarray(im)[:, :, 3]).point(lambda v: 255 if v > 40 else 0).getbbox()
    im = im.crop((max(box[0] - pad, 0), max(box[1] - pad, 0), box[2] + pad, box[3] + pad))
    return bleed(im)


def bleed(im):
    """Transparent texels take the colour of the nearest opaque one (no dark halo under the filter)."""
    a = np.asarray(im).copy()
    op = a[:, :, 3] > 40
    idx = ndi.distance_transform_edt(~op, return_distances=False, return_indices=True)
    a[:, :, :3] = a[idx[0], idx[1], :3]
    return Image.fromarray(a)


def component(im, number):
    """Sprite number `number` of a labelled sheet (alpha > 40, dilation 10: the numbering of the study)."""
    a = np.asarray(im)
    lab, _ = ndi.label(ndi.binary_dilation(a[:, :, 3] > 40, iterations=10))
    ys, xs = np.where(lab == number)
    box = (xs.min(), ys.min(), xs.max() + 1, ys.max() + 1)
    sub = a[box[1]:box[3], box[0]:box[2]].copy()
    sub[lab[box[1]:box[3], box[0]:box[2]] != number, 3] = 0
    return tight(Image.fromarray(sub))


def cell(sprite, side=256):
    """One atlas cell: the sprite fitted, bottom centred, transparent texels bled."""
    w, h = sprite.size
    s = min(side / w, side / h)
    sp = sprite.resize((max(1, round(w * s)), max(1, round(h * s))), Image.LANCZOS)
    out = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    out.paste(sp, ((side - sp.width) // 2, side - sp.height))
    return out


def grass_atlas(gain=0.34):
    """8 x 2 cells like `meadow::atlas`: row 0 tall meadow tufts, row 1 fine short grass (Comb I's GRASS-01 sheet)."""
    sheet = comb("GRASS-01_T")
    k = 4096 / 1400
    w = lambda *r: [v * k for v in r]
    tall = [w(222, 873, 385, 1008), w(380, 868, 560, 1008), w(0, 858, 220, 1012), w(568, 907, 696, 1008),
            w(712, 890, 850, 1008)]
    # The pale straw sheets of the same atlas read white in November light: mirrored copies of the green tufts instead.
    fine = [w(0, 410, 140, 490), w(140, 415, 242, 488), w(248, 412, 380, 487), w(385, 410, 590, 487),
            w(600, 410, 770, 487), w(210, 1148, 370, 1222), w(97, 1148, 206, 1222), w(672, 312, 776, 416)]
    atlas = Image.new("RGBA", (2048, 512), (0, 0, 0, 0))
    for r, row in enumerate([tall, fine]):
        for c, rect in enumerate(row):
            atlas.paste(cell(crop(sheet, rect)), (c * 256, r * 256))
    for c in range(5, 8):
        atlas.paste(atlas.crop(((c - 5) * 256, 0, (c - 4) * 256, 256)).transpose(Image.FLIP_LEFT_RIGHT), (c * 256, 0))
    a = np.asarray(atlas).astype(float)
    a[:, :, :3] = np.clip(a[:, :, :3] * gain, 0, 255)
    d = f"{OUT}/comb/grass"
    source(d, "Comb I", "track-621_E_textures.rbz GRASS-01_T.dds (16 sprites repacked to 8 x 2 cells)", "Edd Hartley",
           None)
    Image.fromarray(a.astype(np.uint8)).save(f"{d}/atlas.png")
    assets.append({"use": "grass_atlas", "path": "comb/grass", "source_stage": "Comb I", "source_file":
                   "GRASS-01_T.dds", "author": "Edd Hartley"})


def card_model(folder, sprite, height, name):
    """A glTF of three quads fanned 60 degrees about the vertical (alpha-masked), `height` metres tall, bottom at y 0."""
    os.makedirs(f"{folder}/textures", exist_ok=True)
    sprite = fit(sprite.copy(), 768)
    sprite.save(f"{folder}/textures/{name}_diff_1k.png")
    w = height * sprite.width / sprite.height
    pos, nor, uv, idx = [], [], [], []
    for k in range(3):
        t = np.pi * k / 3
        dx, dz = np.cos(t) * w / 2, np.sin(t) * w / 2
        base = len(pos)
        pos += [(-dx, 0, -dz), (dx, 0, dz), (dx, height, dz), (-dx, height, -dz)]
        nor += [(-np.sin(t), 0, np.cos(t))] * 4
        uv += [(0, 1), (1, 1), (1, 0), (0, 0)]
        idx += [base, base + 1, base + 2, base, base + 2, base + 3]
    P, N, U = (np.array(v, dtype="<f4") for v in (pos, nor, uv))
    I = np.array(idx, dtype="<u4")
    blob = P.tobytes() + N.tobytes() + U.tobytes() + I.tobytes()
    open(f"{folder}/{name}.bin", "wb").write(blob)
    lo, hi = P.min(0).tolist(), P.max(0).tolist()
    g = {
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"name": name, "mesh": 0}],
        "meshes": [{"name": name, "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2},
                                                   "indices": 3, "material": 0}]}],
        "materials": [{"name": name, "alphaMode": "MASK", "alphaCutoff": 0.4, "doubleSided": True,
                       "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0,
                                                "roughnessFactor": 1}}],
        "textures": [{"source": 0}], "images": [{"uri": f"textures/{name}_diff_1k.png"}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": len(pos), "type": "VEC3", "min": lo, "max": hi},
            {"bufferView": 1, "componentType": 5126, "count": len(pos), "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": len(pos), "type": "VEC2"},
            {"bufferView": 3, "componentType": 5125, "count": len(idx), "type": "SCALAR"}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": P.nbytes},
                        {"buffer": 0, "byteOffset": P.nbytes, "byteLength": N.nbytes},
                        {"buffer": 0, "byteOffset": P.nbytes + N.nbytes, "byteLength": U.nbytes},
                        {"buffer": 0, "byteOffset": P.nbytes + N.nbytes + U.nbytes, "byteLength": I.nbytes}],
        "buffers": [{"uri": f"{name}.bin", "byteLength": len(blob)}],
    }
    json.dump(g, open(f"{folder}/{name}_1k.gltf", "w"))


# role -> (sprite sheet, component numbers or windows, model height in m, grade, saturation)
SHRUBS = {
    "shrub": ("Tree_Bush_4096_T", [7, 10, 13, 3, 5, 6, 17, 18], 2.0, [0.24, 0.28, 0.15]),
    "hedge": ("Tree_Bush_4096_T", [19, 31, 29, 30], 1.8, [0.24, 0.28, 0.15]),
    "neat": ("Tree_Bush_4096_T", [40, 38, 39], 1.6, [0.24, 0.28, 0.15]),
    "bramble": ("Tree_Bush_4096_T", [50, 59, 63], 1.0, [0.26, 0.26, 0.15]),
    "scrub": ("Tree_Bush_4096_T", [3, 5, 6], 1.2, [0.26, 0.26, 0.15]),
}
FERNS = [(0, 0, 0, 0)]


def shrubs():
    roles = {}
    sheets = {}
    for role, (sheet, nums, height, grade) in SHRUBS.items():
        sheets.setdefault(sheet, comb(sheet))
        entries = []
        for n in nums:
            name = f"comb_{role}_{n}"
            folder = f"{OUT}/comb/shrubs/{name}"
            source(folder, "Comb I", f"track-621_E_textures.rbz {sheet}.dds sprite {n}", "Edd Hartley", None)
            card_model(folder, component(sheets[sheet], n), height, name)
            entries.append({"path": f"comb/shrubs/{name}", "grade": grade, "sat": 0.8})
        roles[role] = entries
    # ferns from GRASS-01_T by window (1400 px study coordinates)
    sheet = comb("GRASS-01_T")
    k = 4096 / 1400
    entries = []
    for i, r in enumerate([(900, 655, 1090, 745), (1095, 652, 1250, 745), (905, 745, 1050, 850), (1050, 745, 1225, 855)]):
        name = f"comb_fern_{i}"
        folder = f"{OUT}/comb/shrubs/{name}"
        source(folder, "Comb I", "track-621_E_textures.rbz GRASS-01_T.dds fern window", "Edd Hartley", None)
        card_model(folder, crop(sheet, [v * k for v in r]), 0.8, name)
        entries.append({"path": f"comb/shrubs/{name}", "grade": [0.24, 0.28, 0.15]})
    roles["fern"] = entries
    source(f"{OUT}/comb/shrubs", "Comb I", "Tree_Bush_4096_T.dds, GRASS-01_T.dds sprites", "Edd Hartley", None)
    assets.append({"use": "trees", "path": "comb/shrubs", "source_stage": "Comb I",
                   "source_file": "Tree_Bush_4096_T.dds, GRASS-01_T.dds (sprites as crossed-card models)",
                   "author": "Edd Hartley"})
    return roles


def hedges_for_later():
    """Crequy's hedge strips (photo ribbons, alpha-cut tops): kept for a hedge-picture swap, not used by the set."""
    tmp = crequy("walls.kn5", ["haie1.dds", "haie_tuyas.dds", "haie_tuyas_dessus2.dds", "buisson_printemps.dds",
                               "buisson_printemps_dessus.dds", "haieaeree.dds"])
    d = f"{OUT}/crequy/hedges"
    source(d, "Crequy 2025", "walls.kn5 haie*.dds, buisson_printemps*.dds", "JCRR", None)
    for f in os.listdir(tmp):
        Image.open(f"{tmp}/{f}").convert("RGBA").save(f"{d}/{f.rsplit('.', 1)[0]}.png")


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    ground()
    grass_atlas()
    roles = shrubs()
    hedges_for_later()
    json.dump({"borrowed": True, "note": NOTE, "ground": "ground", "grass_atlas": "comb/grass/atlas.png",
               "tree_roles": roles, "assets": assets}, open(f"{OUT}/set-a.json", "w"), indent=1)
    print("wrote", f"{OUT}/set-a.json")

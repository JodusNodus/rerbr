"""The in-car crew's figures (ours) from Microsoft Rocketbox (MIT), in Blender 5.2 (`scripts/crew/build.sh` runs it).

    blender -b --factory-startup --python crew.py -- ROLE OUT.glb [--preview DIR]

ROLE: driver or codriver. Environment: ROCKETBOX, a Rocketbox clone's `Assets` folder (the avatars' FBX and colour TGA,
the clips' FBX); CREW_WORK, a scratch folder (the painted textures).

Both are the body of Construction_Male_05 (a work jacket and trousers) repainted as a race suit with gloves and
boots, a balaclava painted over the head (the face left); the co-driver has the head of Male_Adult_05. Built on it:
the suit's closed collar (the jacket's flaps go), the gloves' cuffs, our open-face helmet with its intercom boom and
chin strap, a HANS with tethers, a six-point harness, and in the co-driver's hands a ring-bound pacenote book. The
small parts share one texture (`Kit`), so a figure has four materials: `ROLE_suit` and `ROLE_helmet` (the renderer
turns their navy and orange into the team's colours), `ROLE_face` and `ROLE_kit`; three meshes: body, helmet, book.

Sat from Rocketbox's `m_sit_chair_breathe_01`, the legs and arms placed by IK on a nominal car (the driver's hands on
the rim, the co-driver's holding the book), the fingers curled for the rim; the seated pose is the rest pose of the
exported skin (no clip): the renderer turns the head, the spine and the arms from there (`characters::incar`). The
book is on the co-driver's left hand, its loose top page on the bone `Page`, which turns about the rings.

Space (Blender, metres): the seat point (the car's `D_driver_use`/`D_codriver_use`) at the origin, the figure
facing -y, +x its left, +z up. glTF writes (x, z, -y) and the renderer mirrors z: the car's model axes.
"""
import bpy, bmesh, sys, os, math
import numpy as np
from mathutils import Matrix, Vector, Quaternion
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree

argv = sys.argv[sys.argv.index("--") + 1:]
RB = os.environ["ROCKETBOX"]
WORK = os.environ["CREW_WORK"]
os.makedirs(WORK, exist_ok=True)

BODY = "Professions/Construction_Male_05"
HEADS = {"driver": None, "codriver": "Adults/Male_Adult_05"}
SIT = "m_sit_chair_breathe_01"
# The hip joints' middle from the seat point: 4.5 cm back (the 1.02 figures'), 18.5 cm up (theirs 26 cm, but our
# trunk is longer: the helmet comes to about their head's height).
HIP = Vector((0.0, 0.045, 0.185))
# The nominal wheel the driver is posed on (the 1.02 COROLLA's, from its seat point): centre, radius, the rim's
# grip angle above the horizontal, and its plane leant back from vertical (top away from the driver).
WHEEL = Vector((0.0, -0.40, 0.70))
RIM = 0.18
GRIP = math.radians(15)
WHEEL_LEAN = math.radians(20)
# Feet on the floor ahead (pedals).
FEET = 0.64
# The co-driver's book's lower middle, ahead of the chest.
BOOK = Vector((0.0, -0.22, 0.43))
# Colours (sRGB 0..1).
NAVY = np.array([0.075, 0.105, 0.22])
WHITE = np.array([0.86, 0.87, 0.88])
ORANGE = np.array([0.93, 0.40, 0.07])
KNIT = np.array([0.15, 0.15, 0.17])
GLOVE = np.array([0.085, 0.085, 0.09])
GLOVE_PANEL = np.array([0.24, 0.245, 0.255])
BOOT = np.array([0.05, 0.05, 0.055])
SOLE = np.array([0.22, 0.22, 0.22])
BALACLAVA = np.array([0.80, 0.80, 0.78])
SIZE = {"body": 2048, "head": 1024}
SLEEVE_BULK = 0.012
GLOVE_SCALE = 1.12


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def import_fbx(path):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.fbx(filepath=path, use_anim=True)
    return [o for o in bpy.data.objects if o not in before]


def avatar(src):
    """The avatar's rig and mesh in metres facing -y, transforms applied, no clip."""
    key = src.split("/")[-1]
    objs = import_fbx(f"{RB}/Avatars/{src}/Export/{key}.fbx")
    rig = next(o for o in objs if o.type == "ARMATURE")
    body = next(o for o in objs if o.type == "MESH")
    for o in objs:
        if o.type == "EMPTY":
            bpy.data.objects.remove(o)
    if rig.animation_data:
        rig.animation_data.action = None
    for a in list(bpy.data.actions):
        bpy.data.actions.remove(a)
    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    body.data.uv_layers.active.name = "UVMap"
    return rig, body, key


def tex_path(src, part, kind="color"):
    key = src.split("/")[-1]
    folder = f"{RB}/Avatars/{src}/Textures"
    name = next(f for f in os.listdir(folder) if f.endswith(f"_{part}_{kind}.tga"))
    return f"{folder}/{name}"


def part_of(mat):
    return mat.name.split("_")[-1].split(".")[0]


def delete_faces(obj, parts):
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    idx = {i for i, m in enumerate(obj.data.materials) if m and part_of(m) in parts}
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index in idx], context="FACES")
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.to_mesh(obj.data)
    bm.free()


def swap_head(rig, body, src):
    """The body with the head (and its texture) of avatar `src`: Rocketbox men share one skeleton, so its head
    faces and weights go on as they are."""
    other_rig, other, _ = avatar(src)
    delta = max((other_rig.data.bones[b.name].head_local - b.head_local).length for b in rig.data.bones
                if b.name in other_rig.data.bones)
    print(f"HEAD {src}: bones differ by {delta * 1000:.2f} mm at most")
    delete_faces(other, {"body", "opacity"})
    other.data.uv_layers.active.name = body.data.uv_layers.active.name
    delete_faces(body, {"head"})
    for m in other.modifiers:
        if m.type == "ARMATURE":
            m.object = rig
    bpy.data.objects.remove(other_rig)
    bpy.ops.object.select_all(action="DESELECT")
    other.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = body
    bpy.ops.object.join()


# ---------------------------------------------------------------- painting in the avatar's UV space

def image_array(path, size):
    img = bpy.data.images.load(path)
    w, h = img.size
    a = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(a)
    a = a.reshape(h, w, 4)[:, :, :3]
    f = w // size
    if f > 1:
        a = a.reshape(size, f, size, f, 3).mean(axis=(1, 3))
    bpy.data.images.remove(img)
    return a  # rows from the bottom, as UV v


def box_blur(a, r):
    out = a.astype(np.float64)
    for axis in (0, 1):
        c = np.cumsum(np.pad(out, [(r + 1, r) if k == axis else (0, 0) for k in range(out.ndim)], mode="edge"),
                      axis=axis)
        n = out.shape[axis]
        hi = np.take(c, np.arange(2 * r + 1, 2 * r + 1 + n), axis=axis)
        lo = np.take(c, np.arange(0, n), axis=axis)
        out = (hi - lo) / (2 * r + 1)
    return out


def group_weights(obj, names):
    gi = {g.index for g in obj.vertex_groups if g.name in names}
    return np.array([sum(g.weight for g in v.groups if g.group in gi) for v in obj.data.vertices])


def raster(obj, mat_index, size, attrs):
    """Per texel of material `mat_index`'s UV islands at `size`: `attrs` (vertex rows) interpolated, and the mask."""
    me = obj.data
    me.calc_loop_triangles()
    uv = me.uv_layers.active.data
    k = attrs.shape[1]
    out = np.zeros((size, size, k), np.float32)
    mask = np.zeros((size, size), bool)
    for t in me.loop_triangles:
        if t.material_index != mat_index:
            continue
        p = np.array([uv[l].uv for l in t.loops]) * size
        a = attrs[list(t.vertices)]
        x0, y0 = np.floor(p.min(axis=0)).astype(int) - 1
        x1, y1 = np.ceil(p.max(axis=0)).astype(int) + 1
        x0, y0 = max(x0, 0), max(y0, 0)
        x1, y1 = min(x1, size), min(y1, size)
        if x1 <= x0 or y1 <= y0:
            continue
        xs, ys = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
        d = (p[1, 1] - p[2, 1]) * (p[0, 0] - p[2, 0]) + (p[2, 0] - p[1, 0]) * (p[0, 1] - p[2, 1])
        if abs(d) < 1e-12:
            continue
        b0 = ((p[1, 1] - p[2, 1]) * (xs - p[2, 0]) + (p[2, 0] - p[1, 0]) * (ys - p[2, 1])) / d
        b1 = ((p[2, 1] - p[0, 1]) * (xs - p[2, 0]) + (p[0, 0] - p[2, 0]) * (ys - p[2, 1])) / d
        b2 = 1 - b0 - b1
        inside = (b0 >= -0.02) & (b1 >= -0.02) & (b2 >= -0.02)
        if not inside.any():
            continue
        b = np.stack([b0, b1, b2], axis=-1)[inside]
        yy, xx = (ys[inside] - 0.5).astype(int), (xs[inside] - 0.5).astype(int)
        out[yy, xx] = b @ a
        mask[yy, xx] = True
    return out, mask


def dilate(img, mask, n=8):
    img, mask = img.copy(), mask.copy()
    for _ in range(n):
        acc = np.zeros_like(img)
        cnt = np.zeros(mask.shape)
        for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            m = np.roll(mask, (dy, dx), axis=(0, 1))
            acc += np.roll(img, (dy, dx), axis=(0, 1)) * m[..., None]
            cnt += m
        grow = (~mask) & (cnt > 0)
        img[grow] = acc[grow] / cnt[grow][:, None]
        mask |= grow
    return img


def save_jpeg(name, rgb, quality=88):
    h, w, _ = rgb.shape
    img = bpy.data.images.new(name, w, h, alpha=False)
    px = np.concatenate([np.clip(rgb, 0, 1), np.ones((h, w, 1))], axis=-1).astype(np.float32)
    img.pixels.foreach_set(px.ravel())
    path = f"{WORK}/{name}.jpg"
    img.filepath_raw = path
    img.file_format = "JPEG"
    bpy.context.scene.render.image_settings.quality = quality
    img.save(filepath=path, quality=quality)
    bpy.data.images.remove(img)
    return path


def detail(orig, strength=1.0):
    """The source map's light and shade without its colour: its luminance over its local mean (folds, seams), and
    a little of its broad shading."""
    k = orig.shape[0] / 1024
    lum = orig @ np.array([0.2126, 0.7152, 0.0722])
    fine = np.clip(lum / np.maximum(box_blur(lum, round(12 * k)), 1e-3), 0.55, 1.5) ** strength
    broad = box_blur(lum, round(40 * k))
    broad = np.clip((broad / max(np.median(broad[broad > 0.02]), 1e-3)) ** 0.35, 0.7, 1.1)
    return fine * broad


def smooth(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def lay(img, colour, distance, texel):
    """Lays `colour` on `img` where `distance` (signed, positive inside) says, its edge a texel wide: no stairs."""
    cover = np.clip(distance / texel + 0.5, 0, 1)[..., None]
    img += (np.asarray(colour) - img) * cover


def grid(w, h):
    """The texel centres' u and v (0 to 1) of an image `w` by `h`."""
    return np.meshgrid((np.arange(w) + 0.5) / w, (np.arange(h) + 0.5) / h)


# Letters and figures as strokes on a 2 by 3 grid (y up), ours.
STROKES = {"R": [[(0, 0), (0, 3), (1.6, 3), (2, 2.6), (2, 1.9), (1.6, 1.5), (0, 1.5)], [(1, 1.5), (2, 0)]],
           "E": [[(2, 3), (0, 3), (0, 0), (2, 0)], [(0, 1.5), (1.6, 1.5)]],
           "B": [[(0, 0), (0, 3), (1.5, 3), (1.9, 2.6), (1.9, 1.9), (1.5, 1.5), (0, 1.5)],
                 [(1.5, 1.5), (2, 1.1), (2, 0.4), (1.6, 0), (0, 0)]],
           "L": [[(0, 3), (0, 0), (1.8, 0)]], "K": [[(0, 0), (0, 3)], [(1.8, 3), (0, 1.4), (1.8, 0)]],
           "0": [[(0, 0.6), (0, 2.4), (0.6, 3), (1.4, 3), (2, 2.4), (2, 0.6), (1.4, 0), (0.6, 0), (0, 0.6)]],
           "1": [[(0.4, 2.3), (1.1, 3), (1.1, 0)]], "2": [[(0, 2.5), (0.6, 3), (1.6, 3), (1.9, 2.3), (0, 0), (2, 0)]],
           "3": [[(0, 3), (1.8, 3), (0.9, 1.8), (1.9, 1.2), (1.7, 0.2), (0.9, 0), (0, 0.4)]],
           "4": [[(1.5, 0), (1.5, 3), (0, 1), (2, 1)]],
           "5": [[(1.8, 3), (0.2, 3), (0.1, 1.8), (1.4, 1.8), (1.9, 1), (1.4, 0), (0, 0.2)]],
           "6": [[(1.7, 3), (0.4, 1.8), (0, 0.7), (0.7, 0), (1.6, 0.2), (1.8, 1.1), (1, 1.6), (0.2, 1.1)]],
           "8": [[(1, 1.6), (0.2, 2.3), (1, 3), (1.8, 2.3), (1, 1.6), (0, 0.7), (1, 0), (2, 0.7), (1, 1.6)]],
           "+": [[(1, 0.8), (1, 2.2)], [(0.3, 1.5), (1.7, 1.5)]], "-": [[(0.3, 1.5), (1.7, 1.5)]],
           "/": [[(0.2, 0), (1.6, 3)]], ">": [[(0.2, 2.4), (1.8, 1.5), (0.2, 0.6)]], " ": []}


def write(img, x, y, text, at, height, colour, texel, weight=0.42, jitter=None):
    """Writes `text` centred at `at` in the plane of the coordinates `x` (along) and `y` (up), its strokes `weight`
    of a third of its height wide; `jitter` (a random generator) for a hand's."""
    unit = height / 3
    x, y = (x - at[0]) / unit, (y - at[1]) / unit
    near = (np.abs(x) < 1.6 * len(text) + 1) & (np.abs(y) < 2.6)
    px, py = x[near], y[near]
    best = np.full(px.shape, 9.0)
    for k, letter in enumerate(text):
        ox, oy = (k - (len(text) - 1) / 2) * 2.9 - 1, -1.5
        for line in STROKES[letter]:
            off = lambda: jitter.normal(0, 0.1) if jitter else 0
            pts = [(a + ox + off(), b + oy + off()) for a, b in line]
            for (ax, ay), (bx, by) in zip(pts, pts[1:]):
                dx, dy = bx - ax, by - ay
                t = np.clip(((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy), 0, 1)
                best = np.minimum(best, np.hypot(px - ax - t * dx, py - ay - t * dy))
    part = img[near]
    lay(part, colour, weight - best, texel / unit)
    img[near] = part


def relief(src, size):
    """The source normal map's folds as light from above in its own UV (the islands stand upright)."""
    n = image_array(tex_path(src, "body", "normal"), size)
    fold = n[..., 1] - box_blur(n[..., 1], size // 40)
    return 1 + np.clip(fold, -0.35, 0.35) * 0.6


# The suit's UV islands (`Construction_Male_05`'s, u from the left, v from the bottom): the legs' and the sleeves'
# outsides run up the middle of theirs, the back is one, the front two halves; the collar's place is ours to use.
LEG, SLEEVE = 0.139, 0.143
COLLAR_UV = (0.335, 0.665, 0.915, 0.992)
COLLAR_FOOT = 0.52  # how far up it the yoke ends and the stand collar begins
GAUNTLET_UV = (0.40, 0.60, 0.02, 0.14)


def paint_body(rig, body, src, mat_index, role):
    """The race suit, gloves and boots, painted over the jacket's own light and shade: stripes straight in the
    islands, the hands by where they are on the hand."""
    size = SIZE["body"]
    texel = 1 / size
    bones = rig.data.bones
    hands = {b.name for b in bones if " Hand" in b.name or "Finger" in b.name}
    feet = {b.name for b in bones if "Foot" in b.name or "Toe" in b.name}
    me = body.data
    co = np.array([v.co for v in me.vertices])
    w = np.stack([group_weights(body, s) for s in (hands, feet)], axis=1)
    # In the hand's own frame: along the fingers from the wrist, towards the thumb, out of the back.
    local = np.zeros((len(co), 3))
    for side in "LR":
        at = lambda n: np.array(bones[f"Bip01 {side} {n}"].head_local)
        wrist, knuckle = at("Hand"), at("Finger2")
        along = (knuckle - wrist) / np.linalg.norm(knuckle - wrist)
        thumb = at("Finger1") - at("Finger4")
        thumb -= along * (thumb @ along)
        thumb /= np.linalg.norm(thumb)
        back = np.cross(thumb, along) * (1 if side == "L" else -1)
        mine = np.sign(co[:, 0]) == (1 if side == "L" else -1)
        d = co[mine] - wrist
        local[mine] = np.stack([d @ along, d @ thumb, d @ back], axis=1)
    attrs, mask = raster(body, mat_index, size, np.concatenate([co, w, local], axis=1).astype(np.float32))
    orig = image_array(tex_path(src, "body"), size)
    P, hand, foot, L = attrs[..., :3], attrs[..., 3], attrs[..., 4], attrs[..., 5:]
    x, z = P[..., 0], P[..., 2]
    u, v = grid(size, size)
    out = np.zeros((size, size, 3)) + NAVY
    s = np.abs(u - 0.5)  # from the sheet's middle: the front and back halves, and the limbs, are mirrored about it
    outer = np.minimum(np.abs(u - LEG), np.abs(1 - u - LEG))
    line = 0.0035
    # The legs: a white panel down the outside, wide at the hip, tapering to the boot, piped in orange.
    leg = (s > 0.225) & (v > 0.57)
    half = 0.022 + 0.022 * smooth(0.62, 0.93, v)
    region = np.where(leg, 0.0, -1.0)
    lay(out, ORANGE, np.minimum(half + line * 1.6 - outer, region + 1e-3), texel)
    lay(out, WHITE, np.minimum(half - outer, region + 1e-3), texel)
    # The sleeves: white over the shoulder to a point above the elbow, the piping on to the cuff (the cockpit sees
    # the forearms against the dark dash: a white band there was the brightest thing in the cabin).
    outer = np.minimum(np.abs(u - SLEEVE), np.abs(1 - u - SLEEVE))
    sleeve = np.where((s > 0.21) & (v > 0.145) & (v < 0.565), 0.0, -1.0) + 1e-3
    half = 0.046 * smooth(0.36, 0.44, v) ** 0.7
    lay(out, ORANGE, np.minimum(np.maximum(half + line * 1.8, line * 0.9) - outer, sleeve), texel)
    lay(out, WHITE, np.minimum(half - outer, sleeve - np.where(v > 0.362, 0, 1)), texel)
    # Piped along the shoulder's seam, the island's top.
    seam = np.where(mask & (v < 0.565) & (v > 0.36), v, 0).max(axis=0, keepdims=True)
    lay(out, ORANGE, np.minimum(v - seam + line * 1.5, sleeve - np.where(v > 0.40, 0, 1)), texel)
    # The trunk's sides, front and back, in white behind a curved piping.
    front = np.where((s < 0.19) & (s > 0.045) & (v > 0.27) & (v < 0.56), 0.0, -1.0) + 1e-3
    edge = 0.150 + 0.018 * np.cos((v - 0.36) * 17)
    lay(out, ORANGE, np.minimum(s - edge, front), texel)
    lay(out, WHITE, np.minimum(s - edge - line * 1.6, front), texel)
    back = np.where((s < 0.145) & (v > 0.6) & (v < 0.915), 0.0, -1.0) + 1e-3
    edge = 0.104 + 0.014 * np.cos((v - 0.74) * 15)
    lay(out, ORANGE, np.minimum(s - edge, back), texel)
    lay(out, WHITE, np.minimum(s - edge - line * 1.6, back), texel)
    # The team's name: across the shoulders, on the sleeves and down the thighs, a small one on the chest.
    write(out, u, v, "RERBR", (0.5, 0.84), 0.028, WHITE, texel)
    write(out, -v, u, "RERBR", (-0.775, LEG), 0.024, NAVY, texel)
    write(out, v, -u, "RERBR", (0.775, LEG - 1), 0.024, NAVY, texel)
    for c in (SLEEVE, 1 - SLEEVE):
        write(out, u, v, "RERBR", (c, 0.475), 0.018, NAVY, texel)
    # The waist's elastic at the back, ribbed.
    ribs = 0.62 + 0.16 * np.sin(u * size * 0.8)
    lay(out, NAVY * 0.8, np.minimum(0.016 - np.abs(v - 0.655), back), texel)
    out *= np.where((np.abs(v - 0.655) < 0.016) & (back > 0), 0.75 + ribs * 0.35, 1)[..., None]
    # The zip under its placket, stitched either side (metres, from where the texel is).
    trunk = np.where((s < 0.19) & (v > 0.27) & (v < 0.6), 0.0, -1.0) + 1e-3
    ax = np.abs(x)
    lay(out, NAVY * 0.72, np.minimum(0.016 - ax, trunk), 0.001)
    lay(out, KNIT * 1.6, np.minimum(0.0022 - ax, trunk), 0.001)
    lay(out, NAVY * 1.5, np.minimum(0.0006 - np.abs(ax - 0.013), trunk), 0.0008)
    # The knit cuffs.
    lay(out, KNIT, np.minimum(0.222 - v, sleeve), texel)
    # Gloves (metres): dark, on the back a lighter panel piped in a team colour.
    al, th, bk = (L[..., k] for k in range(3))
    glove = np.where(hand >= 0.5, 0.0, -1.0) + 1e-3
    m = 0.0012
    lay(out, GLOVE, glove, 1e-3)
    on_back = np.minimum(glove, bk - 0.006)
    panel = np.minimum(0.034 - np.abs(th + 0.004), np.minimum(al - 0.022, 0.082 - al))
    lay(out, ORANGE * 0.9, np.minimum(on_back, panel), m)
    lay(out, GLOVE_PANEL, np.minimum(on_back, panel - 0.003), m)
    boot = np.maximum(foot - 0.5, np.where(leg | (v > 0.27), -1.0, 0.13 - z)) + 1e-3
    lay(out, BOOT, boot, 1e-3)
    lay(out, SOLE, np.minimum(boot, 0.022 - z), 0.002)
    # The jacket's folds and seams; the hands' skin only faintly (its creases and nails read as chips on a glove).
    d = detail(orig) * relief(src, size)
    d = np.where(hand >= 0.5, 1 + (detail(orig, 0.5) - 1) * 0.35, d)
    rgb = out * d[..., None]
    collar_paint(rgb, u, v)
    gauntlet_paint(rgb, u, v)
    for u0, u1, v0, v1 in (COLLAR_UV, GAUNTLET_UV):
        mask |= (np.abs(u - (u0 + u1) / 2) < (u1 - u0) / 2 + 0.004) & (v > v0 - 0.004) & (v < v1 + 0.004)
    return save_jpeg(f"{role}_suit", dilate(rgb, mask), 88)


def bulk(rig, body):
    """A race suit's sleeves are fuller than a work jacket's and gloves bigger than hands: the sleeves out by up to
    SLEEVE_BULK along their normals (the cockpit sees the forearms from the shoulder: slim, they read as tubes), the
    gloves scaled by GLOVE_SCALE about each wrist."""
    bones = rig.data.bones
    sleeves = group_weights(body, {b.name for b in bones if "UpperArm" in b.name or "Forearm" in b.name})
    for side in "LR":
        names = {b.name for b in bones if b.name.startswith(f"Bip01 {side} ") and (" Hand" in b.name or "Finger" in b.name)}
        glove = group_weights(body, names)
        wrist = bones[f"Bip01 {side} Hand"].head_local
        for v, w in zip(body.data.vertices, glove):
            if w > 0:
                v.co = v.co.lerp(wrist + (v.co - wrist) * GLOVE_SCALE, min(w, 1.0))
    for v, w in zip(body.data.vertices, sleeves):
        if w > 0:
            v.co += v.normal * SLEEVE_BULK * min(w, 1.0)


def paint_head(rig, body, src, mat_index, role):
    """The balaclava: the head and neck in knit but for an oval round the eyes, nose and mouth, its edge hemmed."""
    size = SIZE["head"]
    bones = rig.data.bones
    co = np.array([v.co for v in body.data.vertices])
    P, mask = raster(body, mat_index, size, co)
    orig = image_array(tex_path(src, "head"), size)
    nose = bones["Bip01 MNose"].head_local
    cz = nose.z + 0.004
    # Metres inside the oval's edge; behind the cheeks all is knit.
    e = np.hypot(P[..., 0] / 0.050, (P[..., 2] - cz) / 0.066)
    inside = np.minimum((1 - e) * 0.056, nose.y + 0.07 - P[..., 1])
    weave = 1 + 0.035 * np.sin(P[..., 0] * 2600) * np.sin(P[..., 2] * 2600)
    knit = BALACLAVA * (detail(orig, 0.25) * weave)[..., None]
    out = knit.copy()
    lay(out, BALACLAVA * 0.86, inside + 0.0085, 0.0008)
    lay(out, BALACLAVA * 0.52, 0.0006 - np.abs(inside + 0.0075), 0.0006)
    lay(out, BALACLAVA * 0.60, inside + 0.0012, 0.0008)
    face = np.clip(inside / 0.0008 + 0.5, 0, 1)[..., None]
    out += (orig - out) * face
    return save_jpeg(f"{role}_head", dilate(out, mask), 88)


# ---------------------------------------------------------------- building on the figure

def material(name, path):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Roughness"].default_value = 0.8
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = bpy.data.images.load(path)
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    return mat


def bind(obj, rig, weights):
    """Skins `obj` to `rig`: `weights` a list (per vertex) of {bone: weight}, or one {bone: weight} for all."""
    for v_index in range(len(obj.data.vertices)):
        ws = weights if isinstance(weights, dict) else weights[v_index]
        for bone, wt in ws.items():
            g = obj.vertex_groups.get(bone) or obj.vertex_groups.new(name=bone)
            g.add([v_index], wt, "REPLACE")
    mod = obj.modifiers.new("Armature", "ARMATURE")
    mod.object = rig
    obj.parent = rig


def new_object(name, bm, mat, flip=False):
    """`bm` as an object of the one material `mat`, its faces turned outward (`flip`: the other way)."""
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    if flip:
        bmesh.ops.reverse_faces(bm, faces=bm.faces[:])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    me.materials.append(mat)
    for p in me.polygons:
        p.use_smooth = True
    obj = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(obj)
    return obj


def mesh():
    bm = bmesh.new()
    return bm, bm.loops.layers.uv.new("UVMap")


def sheet(bm, layer, rows, uvs, closed=False):
    """A surface through `rows` of points (`closed`: each row a ring), with their `uvs`; the rows' vertices."""
    verts = [[bm.verts.new(p) for p in row] for row in rows]
    n = len(rows[0])
    for j in range(len(rows) - 1):
        for i in range(n if closed else n - 1):
            k = (i + 1) % n
            f = bm.faces.new([verts[j][i], verts[j][k], verts[j + 1][k], verts[j + 1][i]])
            for loop, (a, b) in zip(f.loops, ((j, i), (j, i + 1), (j + 1, i + 1), (j + 1, i))):
                loop[layer].uv = uvs[a][b]
    return verts


def tube(bm, layer, points, radius, uv, sides=8):
    """A round tube through `points` (with capped ends), all at the texel `uv`."""
    rings = []
    a = None
    for k, p in enumerate(points):
        t = (points[min(k + 1, len(points) - 1)] - points[max(k - 1, 0)]).normalized()
        a = (a - t * a.dot(t)).normalized() if a else t.orthogonal().normalized()
        b = t.cross(a)
        r = radius(k) if callable(radius) else radius
        turn = [2 * math.pi * s / sides for s in range(sides)]
        rings.append([bm.verts.new(p + (a * math.cos(c) + b * math.sin(c)) * r) for c in turn])
    faces = [bm.faces.new([p[s], p[(s + 1) % sides], q[(s + 1) % sides], q[s]])
             for p, q in zip(rings, rings[1:]) for s in range(sides)]
    faces += [bm.faces.new(rings[0][::-1]), bm.faces.new(rings[-1])]
    for f in faces:
        for loop in f.loops:
            loop[layer].uv = uv


def surface(objs, wanted=lambda obj, polygon: True):
    """The faces of `objs` that are `wanted`, to cast rays at."""
    points, faces = [], []
    for o in objs:
        base = len(points)
        points += [v.co.copy() for v in o.data.vertices]
        faces += [[base + i for i in p.vertices] for p in o.data.polygons if wanted(o, p)]
    return BVHTree.FromPolygons(points, faces)


def outermost(tree, inside, direction, reach=0.45):
    """How far from the point `inside` along `direction` the outermost surface of `tree` is; `None` without one."""
    hit = tree.ray_cast(inside + direction * reach, -direction, reach)
    return None if hit[0] is None else reach - hit[3]


def filled(r):
    """The grid `r` (rows by columns, a ring of columns) with its gaps bridged along the ring."""
    r = np.array([[np.nan if x is None else x for x in row] for row in r], float)
    n = r.shape[1]
    for row in r:
        good = np.flatnonzero(~np.isnan(row))
        if len(good):
            row[:] = np.interp(np.arange(n), np.r_[good - n, good, good + n], np.tile(row[good], 3))
    return r


def blurred(r, times, ring=True):
    for _ in range(times):
        if ring:
            r = (np.roll(r, 1, 1) + 2 * r + np.roll(r, -1, 1)) / 4
        p = np.pad(r, ((1, 1), (0, 0)), mode="edge")
        r = (p[:-2] + 2 * r + p[2:]) / 4
    return r


def skin_as(body, points, bones):
    """Per point the weights of the nearest vertex of `body` on `bones`, as shares of one."""
    names = {g.index: g.name for g in body.vertex_groups if g.name in bones}
    rows = [{names[g.group]: g.weight for g in v.groups if g.group in names} for v in body.data.vertices]
    kept = [i for i, row in enumerate(rows) if sum(row.values()) > 0.5]
    tree = KDTree(len(kept))
    for i in kept:
        tree.insert(body.data.vertices[i].co, i)
    tree.balance()
    out = []
    for p in points:
        row = rows[tree.find(p)[1]]
        total = sum(row.values())
        out.append({b: w / total for b, w in row.items()})
    return out


TRUNK = ("Bip01 Pelvis", "Bip01 Spine", "Bip01 Spine1", "Bip01 Spine2", "Bip01 Neck")


# ---------------------------------------------------------------- the small parts' one texture

# Beside each other in it (texels): the webbing, the shoulder pad, plain swatches and the buckle's face; the
# co-driver's has the book's page and cover too.
KIT = {"web": (4, 124, 0, 1024), "pad": (132, 252, 0, 1024), "buckle": (260, 380, 640, 760),
       "page": (516, 1020, 300, 1020), "cover": (516, 1020, 4, 292)}
PLAIN = {"hans": (0.075, 0.077, 0.082), "foam": (0.045, 0.045, 0.048), "rim": (0.055, 0.055, 0.06),
         "liner": (0.10, 0.10, 0.11), "tether": (0.13, 0.13, 0.14), "metal": (0.52, 0.53, 0.55),
         "steel": (0.30, 0.31, 0.33), "paper": (0.88, 0.87, 0.82), "back": (0.10, 0.16, 0.34)}


class Kit:
    def __init__(self, role):
        self.role = role
        self.size = (1024 if role == "codriver" else 512, 1024)
        self.material = material(f"{role}_kit", self.paint())

    def uv(self, part, s=0.5, t=0.5):
        """The texture's place `s` across and `t` up `part` (0 to 1)."""
        x0, x1, y0, y1 = self.box(part)
        return ((x0 + (x1 - x0) * s) / self.size[0], (y0 + (y1 - y0) * t) / self.size[1])

    def box(self, part):
        if part in KIT:
            return KIT[part]
        k = list(PLAIN).index(part)
        return (392, 504, 8 + k * 64, 56 + k * 64)

    def paint(self):
        w, h = self.size
        img = np.zeros((h, w, 3)) + 0.06
        for part in PLAIN:
            x0, x1, y0, y1 = self.box(part)
            img[y0 - 8:y1 + 8, x0 - 8:x1 + 8] = PLAIN[part]
        # The webbing: a fine twill, its edges bound; the pad: the same black under a stitched edge and the name.
        for part, base in (("web", 0.075), ("pad", 0.095)):
            x0, x1, y0, y1 = KIT[part]
            x, y = np.meshgrid(np.arange(x1 - x0 + 8) - 4, np.arange(y1 - y0))
            twill = 1 + 0.22 * np.sin((x + y) * 1.05) * np.sin((x - y) * 0.52) if part == "web" else 1 + 0 * x
            edge = np.minimum(x, x1 - x0 - x)
            tone = base * twill * (0.8 + 0.2 * smooth(0, 14, edge))
            block = np.repeat(tone[..., None], 3, axis=2) * [1.0, 1.0, 1.05]
            if part == "web":
                block *= np.where(np.abs(edge - 12) < 3, 1.35, 1)[..., None]
            else:
                stitch = (np.abs(edge - 9) < 1.3) & (y % 14 < 9)
                block[stitch] = [0.42, 0.42, 0.44]
                write(block, y.astype(float), -x.astype(float), "RERBR", (560, -60), 46, (0.80, 0.80, 0.82), 1.2)
            img[y0:y1, x0 - 4:x1 + 4] = block
        # The buckle: a dark ring, the red release and its slots.
        x0, x1, y0, y1 = KIT["buckle"]
        x, y = np.meshgrid(np.linspace(-1, 1, x1 - x0 + 8) * 1.07, np.linspace(-1, 1, y1 - y0 + 8) * 1.07)
        r, a = np.hypot(x, y), np.arctan2(y, x)
        face = np.zeros((*r.shape, 3)) + PLAIN["steel"]
        lay(face, (0.07, 0.07, 0.075), 0.86 - r, 0.03)
        lay(face, (0.60, 0.05, 0.05), np.minimum(0.62 - r, 0.30 - np.abs(np.sin(a * 1.5)) * r), 0.03)
        lay(face, PLAIN["metal"], 0.16 - r, 0.03)
        img[y0 - 4:y1 + 4, x0 - 4:x1 + 4] = face
        if self.role == "codriver":
            self.notes(img)
        return save_jpeg(f"{self.role}_kit", img, 90)

    def notes(self, img):
        """The open page, ruled, with a hand's pace notes, and the cover."""
        x0, x1, y0, y1 = KIT["page"]
        w, h = x1 - x0, y1 - y0
        page = np.zeros((h, w, 3)) + [0.90, 0.89, 0.84]
        x, y = np.meshgrid(np.arange(w) + 0.5, np.arange(h) + 0.5)
        for k in range(1, 13):
            lay(page, (0.60, 0.68, 0.83), 0.8 - np.abs(y - k * 52), 1.0)
        lay(page, (0.80, 0.45, 0.45), 0.8 - np.abs(x - 58), 1.0)
        rng = np.random.default_rng(7)
        calls = ["R4 60", "L3 / R5", "80 L6 K", "R2 > 40", "L5 L4", "120 R6", "L3- 50", "R4 + L4", "30 R3", "L6 150",
                 "R5 / L2", "K 60"]
        for k, call in enumerate(calls):
            at = (70 + len(call) * 14.5 + rng.integers(0, 60), 640 - k * 52)
            write(page, x, y, call, at, 30, (0.07, 0.08, 0.20), 1.2, 0.34, rng)
        img[y0:y1, x0:x1] = page
        x0, x1, y0, y1 = KIT["cover"]
        img[y0:y1, x0:x1] = PLAIN["back"]


# ---------------------------------------------------------------- the suit's collar and the gloves' gauntlets

def drop_faces(body, boxes):
    """Deletes the suit's faces whose UV islands are in `boxes` (u0, u1, v0, v1)."""
    bm = bmesh.new()
    bm.from_mesh(body.data)
    layer = bm.loops.layers.uv.active
    suit = {i for i, m in enumerate(body.data.materials) if part_of(m) in ("body", "suit")}

    def inside(f):
        u = sum(l[layer].uv.x for l in f.loops) / len(f.loops)
        v = sum(l[layer].uv.y for l in f.loops) / len(f.loops)
        return any(u0 < u < u1 and v0 < v < v1 for u0, u1, v0, v1 in boxes)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index in suit and inside(f)], context="FACES")
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.to_mesh(body.data)
    bm.free()


def collar_paint(rgb, u, v):
    """The collar's place in the suit's texture: the yoke in the suit's colour, the ribbed stand collar, its tab."""
    u0, u1, v0, v1 = COLLAR_UV
    x0, x1, y0, y1 = (round(t * len(rgb)) for t in (u0 - 0.004, u1 + 0.004, v0 - 0.004, v1 + 0.008))
    s, t = (u[y0:y1, x0:x1] - u0) / (u1 - u0), (v[y0:y1, x0:x1] - v0) / (v1 - v0)
    out = np.zeros((*s.shape, 3)) + NAVY * (1 + 0.05 * np.sin(s * 1900))[..., None]
    up = COLLAR_FOOT
    lay(out, KNIT * 1.05, t - up, 0.012)
    out[t > up] *= (1 + 0.16 * np.sin(s * 900))[t > up][:, None]
    lay(out, ORANGE, 0.022 - np.abs(t - up), 0.012)
    lay(out, NAVY * 1.5, 0.007 - np.abs(t - 0.07), 0.008)  # the yoke's stitching
    # The zip up to the collar, and the tab that closes it.
    c = np.abs(s - 0.5)
    lay(out, NAVY * 0.72, np.minimum(0.020 - c, up - 0.02 - t), 0.003)
    lay(out, KNIT * 1.6, np.minimum(0.003 - c, up - 0.02 - t), 0.002)
    tab = np.minimum(np.minimum(s - 0.455, 0.575 - s) * 5, np.minimum(t - up - 0.07, 0.93 - t))
    lay(out, NAVY, tab, 0.02)
    lay(out, NAVY * 2.2, 0.012 - np.abs(tab - 0.05), 0.02)
    rgb[y0:y1, x0:x1] = out


def gauntlet_paint(rgb, u, v):
    """The gauntlets' place: the glove's black, the wrist strap's stitching, a team colour's hem."""
    u0, u1, v0, v1 = GAUNTLET_UV
    x0, x1, y0, y1 = (round(t * len(rgb)) for t in (u0 - 0.004, u1 + 0.004, v0 - 0.004, v1 + 0.004))
    s, t = (u[y0:y1, x0:x1] - u0) / (u1 - u0), (v[y0:y1, x0:x1] - v0) / (v1 - v0)
    out = np.zeros((*s.shape, 3)) + GLOVE
    lay(out, GLOVE * 1.7, 0.008 - np.abs(np.abs(t - 0.60) - 0.12), 0.010)
    lay(out, ORANGE * 0.9, 0.040 - np.abs(t - 0.13), 0.02)
    rgb[y0:y1, x0:x1] = out


def collar(rig, body, suit):
    """A race suit's closed collar over the jacket's open neck: a yoke lying on the chest and shoulders, bridging the
    opening, and a stand collar round the neck, both the suit's texture (COLLAR_UV)."""
    neck = rig.data.bones["Bip01 Neck"].head_local
    heads = {i for i, m in enumerate(body.data.materials) if part_of(m) in ("head", "face")}
    jacket = surface([body], lambda o, p: p.material_index not in heads)
    skin = surface([body], lambda o, p: p.material_index in heads)
    cols, low = 56, 9
    phis = [math.radians(-180 + 360 * i / cols) for i in range(cols)]
    heart = Vector((0, neck.y + 0.004, neck.z - 0.115))
    flat = lambda phi: Vector((math.sin(phi), -math.cos(phi), 0))
    # The neck where the collar stands round it, and its foot: lower in front.
    middle = Vector((0, neck.y - 0.012, 0))
    around = filled([[outermost(skin, middle + Vector((0, 0, neck.z + dz)), flat(p), 0.2) for p in phis]
                     for dz in (0.0, 0.03, 0.05)])
    ring = blurred(around, 4).max(axis=0) + 0.009
    foot = [neck.z - 0.022 + 0.020 * (1 - math.cos(p)) / 2 for p in phis]
    base = [middle + flat(p) * (r + 0.006) + Vector((0, 0, z)) for p, r, z in zip(phis, ring, foot)]
    # The yoke by rays from the chest's middle, from its lower edge up to the collar's foot.
    turned = [abs(math.degrees(p)) for p in phis]
    edge = [math.radians(4 + 40 * smooth(20, 95, a) - 10 * smooth(110, 170, a)) for a in turned]
    aims = []
    for j in range(low):
        row = []
        for p, b, e0 in zip(phis, base, edge):
            d = (b - heart).normalized()
            e = e0 + (math.asin(d.z) - e0) * j / (low - 1)
            row.append(flat(math.atan2(d.x, -d.y) if j == low - 1 else p) * math.cos(e) + Vector((0, 0, math.sin(e))))
        aims.append(row)
    r = filled([[outermost(jacket, heart, d, 0.35) for d in row] for row in aims])
    r = np.maximum(blurred(r, 3), r - 0.004)
    rows = [[heart + d * (r[j][i] + 0.0015 + 0.004 * min(j / 3, 1)) for i, d in enumerate(row)]
            for j, row in enumerate(aims)]
    for i, b in enumerate(base):  # into the collar's foot
        rows[-1][i] = b
        rows[-2][i] = rows[-2][i].lerp(b, 0.35)
    height = [0.050 + 0.012 * (1 - math.cos(p)) / 2 for p in phis]
    for out, up in ((0.000, 0.10), (-0.002, 0.55), (-0.004, 0.92), (-0.0065, 1.0), (-0.009, 0.92), (-0.009, 0.4)):
        rows.append([middle + flat(p) * (q + 0.006 + out) + Vector((0, 0, z + h * up))
                     for p, q, z, h in zip(phis, ring, foot, height)])
    u0, u1, v0, v1 = COLLAR_UV
    ts = [COLLAR_FOOT * j / (low - 1) for j in range(low)]
    ts += [COLLAR_FOOT + (1 - COLLAR_FOOT) * t for t in (0.06, 0.5, 0.9, 1.0, 1.0, 1.0)]
    uvs = [[(u0 + (u1 - u0) * i / cols, v0 + (v1 - v0) * t) for i in range(cols + 1)] for t in ts]
    bm, layer = mesh()
    sheet(bm, layer, rows, uvs, closed=True)
    obj = new_object("collar", bm, suit)
    points = [v.co for v in obj.data.vertices]
    weights = skin_as(body, points, TRUNK + ("Bip01 L Clavicle", "Bip01 R Clavicle"))
    for k in range(cols * low, len(points)):
        up = min(max((points[k].z - neck.z + 0.02) / 0.06, 0), 1)
        weights[k] = {"Bip01 Spine2": 1 - 0.5 * up, "Bip01 Neck": 0.5 * up}
    outward(obj, middle + Vector((0, 0, neck.z - 0.1)))
    bind(obj, rig, weights)
    return obj


def outward(obj, inside):
    """Turns an open surface's faces so that most look away from `inside`."""
    votes = sum((p.normal.dot(p.center - inside) > 0) * p.area - (p.normal.dot(p.center - inside) <= 0) * p.area
                for p in obj.data.polygons)
    if votes < 0:
        obj.data.flip_normals()


def gauntlets(rig, body, suit):
    """The gloves' cuffs over the sleeves' ends: a sleeve round each wrist, on the forearm and into the hand."""
    out = []
    cols = 28
    stations = (-0.066, -0.060, -0.048, -0.036, -0.024, -0.012, 0.0, 0.009, 0.0095)
    lift = (0.0035, 0.0060, 0.0052, 0.0045, 0.0040, 0.0035, 0.0030, 0.0025, -0.004)   # the last row turns in: the rim
    share = (0, 0, 0, 0, 0.05, 0.2, 0.5, 0.7, 0.7)   # the hand's part of each row, the rest the forearm's
    for side in "LR":
        # Its own arm alone: the co-driver's hands rest against his thighs.
        on_arm = group_weights(body, set(subtree(rig, f"Bip01 {side} Forearm"))) > 0.5
        tree = surface([body], lambda o, p: all(on_arm[v] for v in p.vertices))
        wrist = rig.data.bones[f"Bip01 {side} Hand"].head_local
        elbow = rig.data.bones[f"Bip01 {side} Forearm"].head_local
        knuckle = rig.data.bones[f"Bip01 {side} Finger2"].head_local
        axis = (wrist - elbow).normalized()
        a = axis.orthogonal().normalized()
        b = axis.cross(a)
        spokes = [a * math.cos(2 * math.pi * i / cols) + b * math.sin(2 * math.pi * i / cols) for i in range(cols)]
        # Past the wrist it follows the hand's own line.
        middle = [wrist + (axis * t if t < 0 else (knuckle - wrist).normalized() * t) for t in stations]
        r = filled([[outermost(tree, m, d, 0.10) for d in spokes] for m in middle])
        r = np.minimum(r, np.median(r, axis=1, keepdims=True) * 1.6)
        # Over the widest of each point's neighbours, so no fold between two of them comes through.
        wide = np.max([np.roll(r, k, 1) for k in (-1, 0, 1)], axis=0)
        r = np.maximum(blurred(wide, 3), r)
        rows = [[m + d * (q + l) for d, q in zip(spokes, row)] for m, row, l in zip(middle, r, lift)]
        u0, u1, v0, v1 = GAUNTLET_UV
        uvs = [[(u0 + (u1 - u0) * i / cols, v0 + (v1 - v0) * (t - stations[0]) / (stations[-1] - stations[0]))
                for i in range(cols + 1)] for t in stations]
        bm, layer = mesh()
        sheet(bm, layer, rows, uvs, closed=True)
        obj = new_object(f"gauntlet_{side}", bm, suit)
        outward(obj, wrist)
        bind(obj, rig, [{f"Bip01 {side} Forearm": 1 - h, f"Bip01 {side} Hand": h} for h in share for _ in range(cols)])
        out.append(obj)
    return out


def round_hands(body):
    """The hands subdivided once, curled as they are: the avatar's fingers are four-sided and fold at sharp corners, and
    the cockpit sees them from close by."""
    bpy.ops.object.select_all(action="DESELECT")
    body.select_set(True)
    bpy.context.view_layer.objects.active = body
    bpy.context.tool_settings.mesh_select_mode = (False, False, True)
    layer = body.data.uv_layers.active.data
    suit = {i for i, m in enumerate(body.data.materials) if part_of(m) == "suit"}
    for p in body.data.polygons:  # by the hands' islands
        mid = sum((layer[l].uv for l in p.loop_indices), Vector((0, 0))) / len(p.loop_indices)
        p.select = p.material_index in suit and mid.y < 0.145 and abs(mid.x - 0.5) > 0.275
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.separate(type="SELECTED")
    bpy.ops.object.mode_set(mode="OBJECT")
    hands = next(o for o in bpy.context.selected_objects if o is not body)
    bpy.context.view_layer.objects.active = hands
    while hands.modifiers:
        hands.modifiers.remove(hands.modifiers[0])
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.tris_convert_to_quads(face_threshold=math.radians(60), shape_threshold=math.radians(60), uvs=True)
    bpy.ops.object.mode_set(mode="OBJECT")
    # The avatar's own normals would keep the facets.
    bpy.ops.mesh.customdata_custom_splitnormals_clear()
    for name in ("sharp_edge", "sharp_face"):
        if name in hands.data.attributes:
            hands.data.attributes.remove(hands.data.attributes[name])
    mod = hands.modifiers.new("round", "SUBSURF")
    mod.levels = 1
    bpy.ops.object.modifier_apply(modifier=mod.name)
    for p in hands.data.polygons:
        p.use_smooth = True
    body.select_set(True)
    bpy.context.view_layer.objects.active = body
    bpy.ops.object.join()


# ---------------------------------------------------------------- the helmet

def head_points(rig, body):
    gi = {g.index for g in body.vertex_groups if g.name == "Bip01 Head" or g.name.startswith("Bip01 ") and
          rig.data.bones.get(g.name) and rig.data.bones[g.name].parent and
          rig.data.bones[g.name].parent.name in ("Bip01 Head", "Bip01 MJaw")}
    pts = [v.co.copy() for v in body.data.vertices if sum(g.weight for g in v.groups if g.group in gi) > 0.5]
    return pts


PEAK_V = (0.02, 0.10)


def helmet_paint(role, cut):
    """The livery on the shell's azimuth and elevation (degrees): a swoosh from the cheek up round the back in the
    second colour, piped in orange; two stripes over the crown; the name on the sides; a dark trim at the opening."""
    w, h = 2048, 1024
    u, v = grid(w, h)
    phi, el = u * 360 - 180, v * 180 - 90
    a = np.abs(phi)
    shell, band = (WHITE, NAVY) if role == "driver" else (NAVY, WHITE)
    out = np.zeros((h, w, 3), np.float32) + shell
    px = 0.35
    across = np.degrees(np.arcsin(np.clip(np.cos(np.radians(el)) * np.sin(np.radians(phi)), -1, 1)))
    crown = np.where((el > 25) | (a < 60), 90.0, -90.0)
    stripe = 8.5 - 2.5 * smooth(-0.2, 1, -np.cos(np.radians(phi)) * np.cos(np.radians(el)))
    lay(out, band, np.minimum(stripe + 1.6 - np.abs(across), crown), px)
    lay(out, ORANGE, np.minimum(stripe - np.abs(across), crown), px)
    lay(out, shell, np.minimum(2.2 - np.abs(across), crown), px)
    swoosh = -16 + 52 * smooth(62, 178, a)
    lay(out, ORANGE, swoosh + 5.5 - el, px)
    lay(out, shell, swoosh + 2.0 - el, px)
    lay(out, band, swoosh + 0.4 - el, px)
    for c in (-86, 86):
        write(out, phi * 0.98, el, "RERBR", (c, 19), 10, band, px)
    lay(out, KNIT * 0.7, np.interp(phi, *cut) + 2.4 - el, px)
    # The peak's place, under the shell's: its top in the band's colour, an orange edge.
    t = (v - PEAK_V[0]) / (PEAK_V[1] - PEAK_V[0])
    peak = v < PEAK_V[1] + 0.02
    out[peak] = np.where((t > 0.78)[..., None], ORANGE, band)[peak]
    out = out.reshape(h // 2, 2, w // 2, 2, 3).mean(axis=(1, 3))
    return material(f"{role}_helmet", save_jpeg(f"{role}_helmet", out, 91))


def helmet(rig, body, role, kit):
    """Our open-face rally helmet: an egg-shaped shell 26 mm thick, bulged over the ears, the face open from the brow
    to the jaw in one smooth line, the back down to the nape; a liner, a rounded rim and a short peak. The shell's UVs
    are its azimuth and elevation. Returns its objects and its surface's point at an azimuth and elevation."""
    bones = rig.data.bones
    pts = head_points(rig, body)
    xs = [p.x for p in pts]
    zs = [p.z for p in pts]
    nose = bones["Bip01 MNose"].head_local
    brow = bones["Bip01 MMiddleEyebrow"].head_local
    top = max(zs)
    # The cranium: above the nose.
    cran = [p for p in pts if p.z > nose.z]
    C = Vector(((max(xs) + min(xs)) / 2, (max(p.y for p in cran) + min(p.y for p in cran)) / 2 + 0.005,
                nose.z + 0.035))
    hw = max(abs(p.x - C.x) for p in cran)
    front = max(C.y - p.y for p in cran)
    back = max(p.y - C.y for p in cran)
    up = top - C.z
    T = 0.026  # shell and liner
    gap = 0.008
    ax, ayf, ayb, azt = hw + T + gap + 0.006, front + T + gap, back + T + gap + 0.01, up + T + gap + 0.004
    azb = ax * 1.15

    def egg(d):
        ay = ayf if d.y < 0 else ayb
        az = azt if d.z > 0 else azb
        return 1.0 / math.sqrt((d.x / ax) ** 2 + (d.y / ay) ** 2 + (d.z / az) ** 2)

    def angle_of(p):
        d = (p - C).normalized()
        return math.degrees(math.asin(max(-1, min(1, d.z))))
    brow_el = angle_of(Vector((brow.x, brow.y, brow.z + 0.020)))
    jaw = bones["Bip01 MJaw"].head_local
    jaw_el = angle_of(Vector((C.x + hw, C.y, jaw.z - 0.03)))
    # The opening's line (azimuth, elevation): across the brow, down before the cheeks, back along the jaw, round to the
    # nape; its corners rounded, its points evenly along it.
    key = [(0, brow_el), (30, brow_el - 0.5), (52, brow_el - 5), (63, brow_el - 22), (67, jaw_el + 14), (76, jaw_el - 1),
           (100, jaw_el - 7), (130, jaw_el - 13), (155, -58), (180, -61)]
    key = np.array([(-p, e) for p, e in key[:0:-1]] + key, float)
    along = np.r_[0, np.cumsum(np.hypot(*np.diff(key, axis=0).T))]
    fine = np.linspace(0, along[-1], 720)
    line = np.stack([np.interp(fine, along, key[:, k]) for k in (0, 1)], axis=1)
    span = np.array([360, 0])
    for _ in range(260):
        ring = np.concatenate([line[-2:-1] - span, line, line[1:2] + span])
        line = (ring[:-2] + 2 * ring[1:-1] + ring[2:]) / 4
    cut = lambda phi: float(np.interp(phi, line[:, 0], line[:, 1]))

    # Make room: every head point under the shell is inside the liner with `gap` to spare.
    scale = 1.0
    for p in pts:
        d = p - C
        r = d.length
        if r < 1e-6:
            continue
        phi = math.degrees(math.atan2(d.x, -d.y))
        if math.degrees(math.asin(max(-1, min(1, d.z / r)))) < cut(phi) + 2:
            continue
        scale = max(scale, (r + gap + T) / egg(d / r))
    print(f"HELMET {role}: C {tuple(round(c, 3) for c in C)} radii {ax:.3f} {ayf:.3f} {ayb:.3f} {azt:.3f} "
          f"grown {scale:.3f}")

    def direction(phi, el):
        p, e = math.radians(phi), math.radians(el)
        return Vector((math.sin(p) * math.cos(e), -math.cos(p) * math.cos(e), math.sin(e)))
    ear = [direction(s * 96, -14) for s in (1, -1)]

    def radius(d):
        off = min(math.degrees(d.angle(e)) for e in ear)
        return egg(d) * scale + 0.011 * float(smooth(30, 17, off))

    cols, rows = 80, 20
    at = np.linspace(0, len(line) - 1, cols + 1)[:-1]
    edge = [tuple(float(np.interp(k, np.arange(len(line)), line[:, i])) for i in (0, 1)) for k in at]
    uv_of = lambda phi, el: ((phi + 180) / 360, (el + 90) / 180)

    def shell(rows, thick):
        els = [[c + (89.0 - c) * (1 - (1 - j / (rows - 1)) ** 1.25) for _, c in edge] for j in range(rows)]
        points = [[C + direction(p, e) * (radius(direction(p, e)) - thick) for (p, _), e in zip(edge, row)] for row in els]
        return points, [[uv_of(p, e) for (p, _), e in zip(edge, row)] + [uv_of(edge[0][0] + 360, row[0])]
                        for row in els]
    bm, layer = mesh()
    points, uvs = shell(rows, 0)
    outer = sheet(bm, layer, points, uvs, closed=True)
    cap = bm.faces.new(outer[-1])
    for loop, uv in zip(cap.loops, uvs[-1]):
        loop[layer].uv = uv
    # The peak: a short lip over the brow, sloping out, thin.
    span_, n = 58, 24
    lip = []
    for k in range(n + 1):
        phi = -span_ + 2 * span_ * k / n
        reach_ = 0.024 * max(1 - (phi / span_) ** 2, 0) ** 0.6
        root = C + direction(phi, cut(phi) + 5.5) * (radius(direction(phi, cut(phi) + 5.5)) - 0.002)
        out_ = (direction(phi * 0.55, 0) + Vector((0, 0, 0.02))).normalized()
        lip.append((root, root + out_ * reach_ * 0.55 + Vector((0, 0, 0.0025)), root + out_ * (reach_ + 0.003), phi))
    v0, v1 = PEAK_V
    for low in (False, True):
        drop = Vector((0, 0, -0.0035 if low else 0))
        rows_ = [[l[0] + drop * 1.6 for l in lip], [l[1] + drop for l in lip], [l[2] for l in lip]]
        s = [(l[3] + span_) / (2 * span_) * 0.3 + 0.35 for l in lip]
        ts = (0.2, 0.2, 0.2) if low else (0.1, 0.55, 1.0)
        sheet(bm, layer, rows_, [[(x, v0 + (v1 - v0) * t) for x in s] for t in ts])
    hel = new_object(f"{role}_helmet", bm, helmet_paint(role, (line[:, 0], line[:, 1])))
    # Inside: the liner; the rim, a half round bulging past the edge.
    bm, layer = mesh()
    inside, _ = shell(6, T)
    sheet(bm, layer, inside, [[kit.uv("liner")] * (cols + 1)] * 6, closed=True)
    bmesh.ops.reverse_faces(bm, faces=bm.faces[:])
    bands = []
    for i, (p, e) in enumerate(edge):
        o0, o1, n0 = points[0][i], points[1][i], inside[0][i]
        out_dir = (o0 - o1).normalized()
        proud = (o0 - n0).normalized() * 0.0012
        bands.append([o0.lerp(n0, t) + out_dir * math.sin(math.pi * t) * 0.007 + proud * (1 - t)
                      for t in (0, 0.2, 0.5, 0.8, 1)])
    sheet(bm, layer, [list(row) for row in zip(*bands)], [[kit.uv("rim")] * (cols + 1)] * 5, closed=True)
    trim = bpy.data.meshes.new("trim")
    bm.to_mesh(trim)
    bm.free()
    trim.materials.append(kit.material)
    for p in trim.polygons:
        p.use_smooth = True
    inner = bpy.data.objects.new(f"{role}_liner", trim)
    bpy.context.collection.objects.link(inner)
    bind(hel, rig, {"Bip01 Head": 1.0})
    bind(inner, rig, {"Bip01 Head": 1.0})
    return [hel, inner], (lambda phi, el: C + direction(phi, el) * radius(direction(phi, el)))


def boom(rig, body, role, on_shell, kit):
    """The intercom's boom from the left cup round to a foam ball before the mouth, and the chin strap: a webbing band
    from cheek to cheek under the chin."""
    bones = rig.data.bones
    lip = bones["Bip01 MUpperLip"].head_local
    start = on_shell(84, -30)
    end = Vector((lip.x + 0.014, lip.y - 0.030, lip.z - 0.008))
    mid = Vector((start.x + 0.004, (start.y + end.y) / 2 - 0.045, (start.z + end.z) / 2 - 0.012))
    arm = [start * (1 - t) ** 2 + mid * 2 * t * (1 - t) + end * t * t for t in np.linspace(0, 1, 15)]
    bm, layer = mesh()
    tube(bm, layer, arm, 0.0032, kit.uv("foam"))
    way = (arm[-1] - arm[-3]).normalized()
    foam = np.linspace(-1, 1, 9)
    tube(bm, layer, [end + way * 0.013 * t for t in foam],
         lambda k: 0.0015 + 0.0095 * math.sqrt(max(1 - foam[k] ** 2, 0)), kit.uv("foam"), 12)
    disc = (start - on_shell(-84, -30)).normalized()
    tube(bm, layer, [start + disc * t for t in (-0.006, 0.004, 0.0055)], lambda k: (0.013, 0.013, 0.009)[k],
         kit.uv("rim"), 16)
    face = surface([body], lambda o, p: part_of(body.data.materials[p.material_index]) in ("head", "face"))
    jaw = bones["Bip01 MJaw"].head_local
    pivot = Vector((lip.x, jaw.y - 0.036, lip.z - 0.005))
    down = Vector((0, -0.18, -1)).normalized()
    angles = np.radians(np.linspace(-28, 208, 34))
    aims = [Vector((math.cos(a), 0, 0)) + down * math.sin(a) for a in angles]
    middle = [pivot + Vector((0, dy, 0)) for dy in (-0.009, 0, 0.009)]
    r = blurred(filled([[outermost(face, m, d, 0.16) for d in aims] for m in middle]), 2, ring=False)
    r = np.maximum(r, np.convolve(np.pad(r.mean(0), 2, mode="edge"), np.ones(5) / 5, "valid"))
    rows = [[m + d * (q + 0.0045) for d, q in zip(aims, row)] for m, row in zip(middle, r)]
    sheet(bm, layer, rows, [[kit.uv("web", s, 0.1 + 0.3 * k / 33) for k in range(34)] for s in (0, 0.5, 1)])
    obj = new_object(f"{role}_boom", bm, kit.material)
    bind(obj, rig, {"Bip01 Head": 1.0})
    return obj


def hans(rig, objs, role, on_shell, kit):
    """The HANS: a carbon yoke over the shoulders and the collar behind the neck, tethered to the helmet."""
    bones = rig.data.bones
    neck = bones["Bip01 Neck"].head_local
    tree = surface(objs)

    def on_body(p, lift):
        hit, normal, _, _ = tree.find_nearest(p)
        return hit + normal * lift, normal

    bm, layer = mesh()
    # The yoke: one band from the left chest over the back to the right chest.
    key = [(0.085, -0.105, -0.115), (0.10, -0.06, -0.06), (0.105, 0.0, -0.035), (0.085, 0.06, -0.035),
           (0.0, 0.085, -0.03)]
    path = [Vector(k) + Vector((0, 0, neck.z)) for k in key]
    path = path + [Vector((-p.x, p.y, p.z)) for p in reversed(path[:-1])]
    samples = []
    for i in range(len(path) - 1):
        p0, p1 = path[max(i - 1, 0)], path[i]
        p2, p3 = path[i + 1], path[min(i + 2, len(path) - 1)]
        for s in range(6):
            t = s / 6
            samples.append(0.5 * ((2 * p1) + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t +
                                  (-p0 + 3 * p1 - 3 * p2 + p3) * t * t * t))
    samples.append(path[-1])
    width, thick = 0.050, 0.013
    laid = [on_body(p, thick / 2 + 0.004) for p in samples]
    for _ in range(3):  # the shell is stiff: it does not follow every fold
        laid = [laid[0]] + [((a[0] + b[0] * 2 + c[0]) / 4, (a[1] + b[1] * 2 + c[1]).normalized())
                            for a, b, c in zip(laid, laid[1:], laid[2:])] + [laid[-1]]
    rings = []
    for k, (q, n) in enumerate(laid):
        t = (laid[min(k + 1, len(laid) - 1)][0] - laid[max(k - 1, 0)][0]).normalized()
        b = t.cross(n).normalized()
        n = b.cross(t).normalized()
        taper = 0.75 + 0.25 * min(k, len(laid) - 1 - k, 3) / 3
        rings.append([q + b * (u * width * taper / 2) + n * (v * thick / 2)
                      for u, v in ((-0.9, -1), (0.9, -1), (1.05, -0.2), (0.85, 0.8), (0, 1), (-0.85, 0.8), (-1.05, -0.2))])
    verts = sheet(bm, layer, rings, [[kit.uv("hans")] * 8] * len(rings), closed=True)
    for cap in (verts[0][::-1], verts[-1]):
        for loop in bm.faces.new(cap).loops:
            loop[layer].uv = kit.uv("hans")
    yoke = new_object(f"{role}_yoke", bm, kit.material)
    # The collar: a curved plate up the back of the neck, its top corners rounded.
    bm, layer = mesh()
    outside, inside = [], []
    n = 13
    for h in range(6):
        t = h / 5
        out_, in_ = [], []
        for s in range(n):
            a = s / (n - 1) * 2 - 1
            q = Vector((math.sin(a * 1.15) * 0.076, 0.056 + math.cos(a * 1.15) * 0.022 + neck.y - 0.012, neck.z - 0.040))
            hz = t * (0.108 - 0.030 * abs(a) ** 3)
            outw = Vector((q.x * 0.6, 0.08, 0)).normalized()
            base = q + Vector((0, -0.012 * t, hz))
            out_.append(base + outw * (0.012 - 0.005 * t))
            in_.append(base + outw * 0.002)
        outside.append(out_)
        inside.append(in_)
    loop_rows = outside + inside[::-1]
    plate = sheet(bm, layer, loop_rows, [[kit.uv("hans")] * n] * len(loop_rows))
    for s in (0, -1):
        for h in range(5):
            f = bm.faces.new([plate[h][s], plate[h + 1][s], plate[10 - h][s], plate[11 - h][s]])
            for loop in f.loops:
                loop[layer].uv = kit.uv("hans")
    anchors = {1: outside[4][n - 2].copy(), -1: outside[4][1].copy()}
    collar_plate = new_object(f"{role}_plate", bm, kit.material)
    for obj in (yoke, collar_plate):
        ups = [max(0.0, min(1.0, (v.co.z - (neck.z - 0.04)) / 0.09)) for v in obj.data.vertices]
        bind(obj, rig, [{"Bip01 Spine2": 1.0 - 0.4 * up, "Bip01 Neck": 0.4 * up} for up in ups])
    # The tethers: a strap each side from the collar's top to the helmet's anchor.
    bm, layer = mesh()
    weights = []
    for sx in (1, -1):
        lo = anchors[sx]
        hi = on_shell(sx * 128, -24)
        across = Vector((0, 0, 1)).cross(hi - lo).normalized() * 0.008
        n_steps = 5
        line = [(lo.lerp(hi, k / n_steps) + Vector((sx * 0.004, 0.004, 0)) * math.sin(math.pi * k / n_steps), k / n_steps)
                for k in range(n_steps + 1)]
        for off in (Vector((0, 0, 0)), Vector((0, 0.0015, 0))):
            sheet(bm, layer, [[p - across + off, p + across + off] for p, _ in line],
                  [[kit.uv("tether")] * 2] * len(line))
            weights += [t for _, t in line for _ in range(2)]
        # The anchor post on the helmet.
        way = (hi - lo).normalized()
        tube(bm, layer, [hi + way * t for t in (-0.004, 0.006, 0.008)], lambda k: (0.010, 0.010, 0.007)[k],
             kit.uv("steel"), 12)
        weights += [1.0] * 36
    tether = new_object(f"{role}_tethers", bm, kit.material)
    bind(tether, rig, [{"Bip01 Head": t, "Bip01 Neck": 1.0 - t} if t < 1.0 else {"Bip01 Head": 1.0} for t in weights])
    return [yoke, collar_plate, tether]


# ---------------------------------------------------------------- the harness

def harness(rig, body, over, role, kit):
    """A six-point harness on the seated figure: the shoulder straps from behind the shoulders over the HANS to the
    buckle on the belly, padded over the chest, the lap straps from the hips, the crotch straps; each lies taut on what
    is under it (rays from the spine outward) and moves with the trunk as the suit there does."""
    limbs = {b.name for b in rig.data.bones if any(n in b.name for n in ("Arm", "arm", "Hand", "Finger"))}
    thighs = {b.name for b in rig.data.bones if any(n in b.name for n in ("Thigh", "Calf", "Foot", "Toe"))}
    share = lambda names: group_weights(body, names)
    arm, leg = share(limbs), share(thighs)
    face = {i for i, m in enumerate(body.data.materials) if part_of(m) == "face"}
    trunk = lambda o, p: o is not body or (p.material_index not in face and max(arm[i] for i in p.vertices) < 0.35
                                           and max(leg[i] for i in p.vertices) < 0.75)
    chest, belly = surface([body] + over, trunk), surface([body], trunk)
    at = lambda n: world(rig, f"Bip01 {n}")
    spine = [at("Pelvis"), at("Spine"), at("Spine1"), at("Spine2"), at("Neck")]
    middle = lambda z: Vector((0, float(np.interp(z, [p.z for p in spine], [p.y for p in spine])), z))
    zb = at("Spine").z + 0.030
    shoulder = at("L UpperArm").z - 0.075
    bm, layer = mesh()

    def lay_strap(tree, line, width, lift, part, thick=0.0035):
        """A strap through `line`: (a point inside, the direction outward, its reach, across) each."""
        ts = np.linspace(-1, 1, 5)
        r = np.array([[outermost(tree, p + a * (t * width / 2), d, far) or np.nan for t in ts]
                      for p, d, far, a in line])
        r = filled(r.T).T if np.isnan(r).any() else r
        # Taut: over each hollow along it, straight across.
        inner = np.array([[p + a * (t * width / 2) for t in ts] for p, d, _, a in line])
        out_ = np.array([d for _, d, _, _ in line])[:, None, :]
        for _ in range(120):
            q = inner + out_ * r[..., None]
            r[1:-1] = np.maximum(r[1:-1], (((q[:-2] + q[2:]) / 2 - inner[1:-1]) * out_[1:-1]).sum(axis=-1))
        slope = np.clip((r * ts).sum(axis=1) / (ts * ts).sum(), -0.008, 0.008)
        flat = slope[:, None] * ts
        r = flat + (r - flat).max(axis=1, keepdims=True) * 0.7 + (r - flat).mean(axis=1, keepdims=True) * 0.3
        r[1:-1] = (r[:-2] + 2 * r[1:-1] + r[2:]) / 4
        rows = []
        for (p, d, _, a), row in zip(line, r):
            top = [p + a * (t * width / 2) + d * (q + lift) for t, q in zip(ts, row)]
            rows.append([top[0] - d * (thick + lift)] + top + [top[-1] - d * (thick + lift)])
        way = np.r_[0, np.cumsum([(b[3] - a[3]).length for a, b in zip(rows, rows[1:])])]
        cross = [0, 0.03, 0.25, 0.5, 0.75, 0.97, 1]
        along = way / (0.42 if part == "pad" else 0.95)
        sheet(bm, layer, rows, [[kit.uv(part, s, min(0.02 + t, 0.98)) for s in cross] for t in along])

    for sx in (1, -1):
        # Up the chest, then round over the shoulder and down behind it.
        line = []
        for z in np.linspace(zb + 0.012, shoulder, 22):
            t = (z - zb) / (shoulder - zb)
            x = sx * float(np.interp(t, (0, 0.25, 0.6, 1), (0.024, 0.052, 0.084, 0.096)))
            line.append((middle(z) + Vector((x, 0, 0)), Vector((0, -1, 0)), 0.40, Vector((1, 0, 0))))
        pivot = middle(shoulder) + Vector((sx * 0.096, 0, 0))
        for a in np.radians(np.linspace(8, 138, 17)):
            line.append((pivot + Vector((sx * -0.004 * a, 0, 0)), Vector((0, -math.cos(a), math.sin(a))), 0.40,
                         Vector((1, 0, 0))))
        lay_strap(chest, line, 0.046, 0.0035, "web")
        lay_strap(chest, line[9:32], 0.062, 0.0095, "pad", thick=0.008)
        # The lap strap: from the buckle across the pelvis to the hip, down behind it.
        line = []
        for t in np.linspace(0, 1, 18):
            a = math.radians(6 + 104 * t)
            z = zb - 0.004 - 0.105 * t ** 0.8
            d = Vector((sx * math.sin(a), -math.cos(a), 0))
            line.append((middle(z) + Vector((0, 0.01, 0)), d, 0.30, Vector((0, 0, 1))))
        lay_strap(belly, line, 0.046, 0.004, "web")
        # The crotch strap: down from the buckle between the thighs.
        line = [(middle(z) + Vector((sx * x, 0, 0)), Vector((0, -1, 0)), 0.30, Vector((1, 0, 0)))
                for z, x in zip(np.linspace(zb - 0.012, zb - 0.150, 8), np.linspace(0.012, 0.030, 8))]
        lay_strap(belly, line, 0.034, 0.003, "web")
    # The buckle where they meet, facing out of the belly.
    p, d = middle(zb), Vector((0, -1, 0))
    r = lambda z: outermost(chest, middle(z), d, 0.40) or 0.12
    lean = math.atan2(r(zb - 0.03) - r(zb + 0.03), 0.06)
    n = Vector((0, -math.cos(lean), math.sin(lean)))
    a, b = Vector((1, 0, 0)), n.cross(Vector((1, 0, 0))) * -1
    c = p + d * (r(zb) + 0.006)
    ringed = [(0.031, 0.0), (0.033, 0.006), (0.032, 0.013), (0.028, 0.0155), (0.012, 0.0165), (0.0001, 0.0165)]
    sides = 24
    spoke = [a * math.cos(2 * math.pi * k / sides) + b * math.sin(2 * math.pi * k / sides) for k in range(sides + 1)]
    sheet(bm, layer, [[c + s * q + n * h for s in spoke[:-1]] for q, h in ringed],
          [[kit.uv("buckle", 0.5 + s.dot(a) * q * 15, 0.5 + s.dot(b) * q * 15) for s in spoke] for q, _ in ringed],
          closed=True)
    obj = new_object(f"{role}_harness", bm, kit.material)
    outward_parts(obj, middle, spine)
    bind(obj, rig, skin_as(body, [v.co for v in obj.data.vertices], TRUNK))
    return obj


def outward_parts(obj, middle, spine):
    """Turns each separate piece of `obj` outward from the spine's line `middle`."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    left = set(bm.faces)
    while left:
        piece, todo = [], [left.pop()]
        while todo:
            f = todo.pop()
            piece.append(f)
            for e in f.edges:
                for g in e.link_faces:
                    if g in left:
                        left.discard(g)
                        todo.append(g)
        votes = 0.0
        for f in piece:
            c = f.calc_center_median()
            votes += f.normal.dot(c - middle(min(max(c.z, spine[0].z), spine[-1].z - 0.12))) * f.calc_area()
        if votes < 0:
            bmesh.ops.reverse_faces(bm, faces=piece)
    bm.to_mesh(obj.data)
    bm.free()


# ---------------------------------------------------------------- the seated pose

def bone_order(rig):
    out = []

    def walk(b):
        out.append(b.name)
        for c in b.children:
            walk(c)
    for b in rig.data.bones:
        if b.parent is None:
            walk(b)
    return out


def clip_targets(rig, name, frame=1):
    """Rocketbox clip `name`'s armature-space bone turns (and the hips' place) at `frame`."""
    path = f"{RB}/Animations/all_animations_max_motextr_static/{name}.max.fbx"
    before = set(bpy.data.actions)
    objs = import_fbx(path)
    imported = [a for a in bpy.data.actions if a not in before]
    src = next(o for o in objs if o.type == "ARMATURE")
    act = src.animation_data.action
    bpy.context.scene.frame_set(int(act.frame_range[0]) + frame - 1)
    loc, rot, _ = src.matrix_world.decompose()
    W = Matrix.Translation(loc) @ rot.to_matrix().to_4x4() @ Matrix.Diagonal(Vector((0.01, 0.01, 0.01, 1.0)))
    out = {b.name: (W @ b.matrix) for b in src.pose.bones}
    rots = {n: m.to_3x3().normalized().to_quaternion() for n, m in out.items()}
    hips = out["Bip01 Pelvis"].translation.copy()
    for o in objs:
        bpy.data.objects.remove(o)
    for a in imported:
        bpy.data.actions.remove(a)
    return rots, hips


def pose_to(rig, targets, hips):
    """Sets the pose: armature-space turns `targets` by bone, the hips at `hips`."""
    for n in bone_order(rig):
        if n not in targets:
            continue
        pb = rig.pose.bones[n]
        bone = rig.data.bones[n]
        if bone.parent is None:
            arm_m = Matrix.Translation(hips) @ targets[n].to_matrix().to_4x4()
            pb.matrix_basis = bone.matrix_local.inverted() @ arm_m
        else:
            par = bone.parent.name
            parent_rot = targets.get(par, rig.data.bones[par].matrix_local.to_quaternion())
            local_rest = bone.parent.matrix_local.inverted() @ bone.matrix_local
            pb.matrix_basis = (local_rest.to_quaternion().inverted() @ parent_rot.inverted() @ targets[n]).to_matrix().to_4x4()
    bpy.context.view_layer.update()


def subtree(rig, name):
    b = rig.data.bones[name]
    return [name] + [c.name for c in b.children_recursive]


def world(rig, name, tail=False):
    pb = rig.pose.bones[name]
    return rig.matrix_world @ (pb.tail if tail else pb.head)


def turn_bone(rig, name, axis, degrees):
    """Turns bone `name` about armature axis `axis` (through its head), its children with it."""
    pb = rig.pose.bones[name]
    m = pb.matrix.copy()
    q = Quaternion(axis, math.radians(degrees))
    pb.matrix = Matrix.Translation(m.translation) @ q.to_matrix().to_4x4() @ Matrix.Translation(-m.translation) @ m
    bpy.context.view_layer.update()


def reach(rig, upper, lower, end, target, pole):
    """Two-bone IK on the joints (Biped bones' tails point anywhere): the elbow (knee) put where the chain of the
    two bones' lengths puts `end`'s joint at `target`, bending towards `pole`; each bone turned the least way."""
    a, b, c = world(rig, upper), world(rig, lower), world(rig, end)
    l1, l2 = (b - a).length, (c - b).length
    to = target - a
    d = min(to.length, (l1 + l2) * 0.999)
    x = to.normalized()
    y = (pole - a) - x * (pole - a).dot(x)
    y = y.normalized()
    along = (l1 * l1 - l2 * l2 + d * d) / (2 * d)
    elbow = a + x * along + y * math.sqrt(max(l1 * l1 - along * along, 0.0))
    for bone, joint, aim in ((upper, b, elbow), (lower, c, a + x * d)):
        head = world(rig, bone)
        joint = world(rig, {upper: lower, lower: end}[bone])
        q = (joint - head).rotation_difference(aim - head)
        axis, angle = q.to_axis_angle()
        if angle > 1e-6:
            turn_bone(rig, bone, axis, math.degrees(angle))
    return (world(rig, end) - target).length


def hand_frame(rig, side):
    """The hand's fingers' and palm's directions now (armature space), the palm towards where the fingers curl."""
    h = world(rig, f"Bip01 {side} Hand")
    f = (world(rig, f"Bip01 {side} Finger2") - h).normalized()
    thumb = (world(rig, f"Bip01 {side} Finger0") - h)
    pinky = (world(rig, f"Bip01 {side} Finger4") - h)
    across = (thumb - pinky).normalized()  # pinky to thumb
    palm = f.cross(across) if side == "L" else across.cross(f)
    palm = (palm - f * palm.dot(f)).normalized()
    return f, palm


def aim_hand(rig, side, fingers, palm):
    """Turns the hand so its fingers point along `fingers` and its palm faces `palm`."""
    f0, p0 = hand_frame(rig, side)
    a = Matrix((f0, p0, f0.cross(p0))).transposed()
    fingers = fingers.normalized()
    palm = (palm - fingers * palm.dot(fingers)).normalized()
    b = Matrix((fingers, palm, fingers.cross(palm))).transposed()
    q = (b @ a.inverted()).to_quaternion()
    axis, angle = q.to_axis_angle()
    turn_bone(rig, f"Bip01 {side} Hand", axis, math.degrees(angle))


def curl(rig, side, amount, thumb=0.6):
    """Closes the fingers by `amount` degrees a joint (the thumb by `thumb` of it), each about the hand's
    across axis, towards the palm."""
    f, palm = hand_frame(rig, side)
    across = f.cross(palm).normalized()
    for k in range(1, 5):
        for seg in ("", "1", "2"):
            name = f"Bip01 {side} Finger{k}{seg}"
            if name in rig.pose.bones:
                turn_bone(rig, name, across, amount * (0.8 if seg == "" else 1.0))
    for seg in ("", "1", "2"):
        name = f"Bip01 {side} Finger0{seg}"
        if name in rig.pose.bones:
            turn_bone(rig, name, across, amount * thumb * 0.6)
    # Check the sign: the tip must come nearer the palm side.
    tip = world(rig, f"Bip01 {side} Finger22") - world(rig, f"Bip01 {side} Hand")
    return tip.dot(palm)


def sit(rig, role):
    """The seated pose: the chair clip's trunk and legs, reclined into a bucket seat with the hips at HIP, the feet
    on the floor ahead; the driver's hands on the nominal wheel, the co-driver's holding the book."""
    base, hips = clip_targets(rig, SIT)
    pose_to(rig, base, hips)
    # The hips to the seat.
    mid = (world(rig, "Bip01 L Thigh") + world(rig, "Bip01 R Thigh")) / 2
    pose_to(rig, base, hips + (HIP - mid))
    X = Vector((1, 0, 0))
    # Recline the trunk (a bucket seat) without the legs.
    keep = {n: rig.pose.bones[n].matrix.copy() for n in subtree(rig, "Bip01 L Thigh") + subtree(rig, "Bip01 R Thigh")}
    turn_bone(rig, "Bip01 Spine", X, -5 if role == "driver" else -10)
    for n in bone_order(rig):
        if n in keep:
            rig.pose.bones[n].matrix = keep[n]
            bpy.context.view_layer.update()
    # Feet ahead on the floor, knees up and out a little.
    for side, sx in (("L", 1), ("R", -1)):
        ahead = FEET if role == "driver" else FEET - 0.08
        miss = reach(rig, f"Bip01 {side} Thigh", f"Bip01 {side} Calf", f"Bip01 {side} Foot",
                     Vector((sx * 0.13, -ahead, 0.11)), Vector((sx * 0.25, -0.5, 1.2)))
        print(f"FOOT {side}: {miss * 1000:.0f} mm short")
    if role == "driver":
        # Each hand round the rim at its grip, as a driver holds it at quarter to three: the palm on the rim's back and
        # outer side, the back of the hand towards the eye, the fingers closing round its front; the wrist behind.
        lean = Matrix.Rotation(WHEEL_LEAN, 3, X)
        up = lean @ Vector((0, 0, 1))
        fwd = lean @ Vector((0, -1, 0))
        for side, sx in (("L", 1), ("R", -1)):
            out = Vector((sx, 0, 0))
            radial = out * math.cos(GRIP) + up * math.sin(GRIP)
            tangent = up * math.cos(GRIP) - out * math.sin(GRIP)
            g = WHEEL + radial * RIM
            fingers = (radial * 0.7 + fwd * 0.7 + tangent * 0.15).normalized()
            palm = (fwd * 0.7 - radial * 0.7).normalized()
            palm = (palm - fingers * palm.dot(fingers)).normalized()
            # The rim under the middle of the palm (at the knuckles the fingers curled into the ring).
            wrist = g - palm * 0.025 - fingers * 0.045
            miss = reach(rig, f"Bip01 {side} UpperArm", f"Bip01 {side} Forearm", f"Bip01 {side} Hand", wrist,
                         wrist + Vector((sx * 0.8, 0.25, -0.45)))
            print(f"HAND {side}: {miss * 1000:.0f} mm short")
            aim_hand(rig, side, fingers, palm)
            k = curl(rig, side, 78, 0.8)
            print(f"CURL {side}: tip to palm {k:+.3f}")
        # Eyes down the road a little.
        turn_bone(rig, "Bip01 Head", X, 6)
    else:
        turn_bone(rig, "Bip01 Neck", X, 10)
        turn_bone(rig, "Bip01 Head", X, 14)
        # The book's sides at the bottom, before the chest, tipped towards the eyes.
        for side, sx in (("L", 1), ("R", -1)):
            wrist = BOOK + Vector((sx * 0.115, 0.04, -0.07))
            miss = reach(rig, f"Bip01 {side} UpperArm", f"Bip01 {side} Forearm", f"Bip01 {side} Hand", wrist,
                         wrist + Vector((sx * 0.4, 0.4, -0.5)))
            print(f"HAND {side}: {miss * 1000:.0f} mm short")
            out = Vector((sx, 0, 0))
            aim_hand(rig, side, Vector((0, -0.55, 0.8)) - out * 0.35, -out + Vector((0, -0.3, 0.2)))
            print(f"CURL {side}: tip to palm {curl(rig, side, 30, 0.5):+.3f}")


def apply_rest(rig, meshes):
    """The pose now as the rest pose: the meshes deformed into it and skinned again from there."""
    for o in meshes:
        bpy.context.view_layer.objects.active = o
        mod = next(m for m in o.modifiers if m.type == "ARMATURE")
        bpy.ops.object.modifier_apply(modifier=mod.name)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="POSE")
    bpy.ops.pose.select_all(action="SELECT")
    bpy.ops.pose.armature_apply(selected=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    for o in meshes:
        mod = o.modifiers.new("Armature", "ARMATURE")
        mod.object = rig


# ---------------------------------------------------------------- the pacenote book

def book(rig, role, kit):
    """A ring-bound pacenote book held at the bottom by both hands and tipped towards the eyes: the cover, a stack of
    pages and the rings along the top. It goes with the left hand, so the right can leave it; its top page is loose, on
    the bone `Page` at the rings' middle, which turns about them."""
    hl = world(rig, "Bip01 L Finger2")
    hr = world(rig, "Bip01 R Finger2")
    eye = (world(rig, "Bip01 LEye") + world(rig, "Bip01 REye")) / 2
    bottom = (hl + hr) / 2 + Vector((0, 0, 0.01))
    across = (hl - hr)
    across.z = 0
    across = across.normalized()
    to_eye = (eye - bottom).normalized()
    up = (to_eye.cross(across)).normalized() * -1
    if up.z < 0:
        up = -up
    normal = across.cross(up).normalized()
    if normal.dot(to_eye) < 0:
        normal = -normal
    W, H, stack = 0.15, 0.21, 0.009
    centre = bottom + up * (H / 2 - 0.035)
    # Across as the reader sees it: his right is -x.
    right = across * -1
    at = lambda x, y, h: centre + right * x + up * y + normal * h
    bm, layer = mesh()

    def slab(w, h, low, high, top, side):
        corner = [(-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2)]
        lo, hi = ([bm.verts.new(at(x, y, z)) for x, y in corner] for z in (low, high))
        faces = [(hi, [kit.uv(top, s, t) for s, t in ((0, 0), (1, 0), (1, 1), (0, 1))]), (lo[::-1], [kit.uv(side)] * 4)]
        faces += [([lo[k], lo[(k + 1) % 4], hi[(k + 1) % 4], hi[k]], [kit.uv(side)] * 4) for k in range(4)]
        for vs, uvs in faces:
            f = bm.faces.new(vs)
            for loop, uv in zip(f.loops, uvs):
                loop[layer].uv = uv
    slab(W + 0.006, H + 0.006, -stack / 2 - 0.0022, -stack / 2, "cover", "back")
    slab(W, H, -stack / 2, stack / 2, "page", "paper")
    hinge = H / 2 + 0.004
    for k in range(13):
        x = -W / 2 + 0.012 + k * (W - 0.024) / 12
        tube(bm, layer, [at(x, hinge + math.sin(a) * 0.0085, math.cos(a) * 0.0085) for a in np.linspace(-1.9, 1.9, 9)],
             0.0011, kit.uv("metal"), 5)
    obj = new_object(f"{role}_book", bm, kit.material)
    bind(obj, rig, {"Bip01 L Hand": 1.0})
    # The loose page: thin, both sides drawn, curling up a little towards its foot.
    bm, layer = mesh()
    ts = np.linspace(0, 1, 9)
    lift = lambda t: stack / 2 + 0.0006 + 0.005 * t ** 3
    for side in (1, 0):
        sheet(bm, layer, [[at(x, hinge - 0.004 - t * (H - 0.001), lift(t) + 0.0004 * side) for x in (-W / 2, 0, W / 2)]
                          for t in ts],
              [[kit.uv("page", s, 1 - t) if side else kit.uv("paper") for s in (0, 0.5, 1)] for t in ts])
    bm.normal_update()
    n = len(bm.faces) // 2
    bm.faces.ensure_lookup_table()
    for k, f in enumerate(bm.faces):
        if (f.normal.dot(normal) > 0) != (k < n):
            f.normal_flip()
    me = bpy.data.meshes.new(f"{role}_loose")
    bm.to_mesh(me)
    bm.free()
    me.materials.append(kit.material)
    page = bpy.data.objects.new(f"{role}_loose", me)
    bpy.context.collection.objects.link(page)
    head = at(0, hinge, 0)
    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    bone = rig.data.edit_bones.new("Page")
    bone.head, bone.tail = head, head - up * 0.08
    bone.align_roll(normal)
    bone.parent = rig.data.edit_bones["Bip01 L Hand"]
    bpy.ops.object.mode_set(mode="OBJECT")
    bind(page, rig, {"Page": 1.0})
    said = lambda p: tuple(round(c, 4) for c in (p.x, p.z, p.y))  # the renderer's axes: x left, y up, z back
    print(f"PAGE head {said(head)} hinge {said(across)} normal {said(normal)} up {said(up)} (figure space)")
    return [obj, page]


# ---------------------------------------------------------------- build, export, preview

def build(role, out, preview_dir):
    clear()
    rig, body, _ = avatar(BODY)
    rig.name = role
    delete_faces(body, {"helmet"})
    head_src = HEADS[role] or BODY
    # The jacket's collar flaps and the shirt under it: our collar closes the neck.
    drop_faces(body, [(0.33, 0.67, 0.912, 1.0), (0.34, 0.65, 0.18, 0.272), (0.45, 0.545, 0.51, 0.60)])
    slot = next(i for i, m in enumerate(body.data.materials) if part_of(m) == "body")
    suit = material(f"{role}_suit", paint_body(rig, body, BODY, slot, role))
    body.data.materials[slot] = suit
    if HEADS[role]:
        swap_head(rig, body, HEADS[role])
    body.name = f"{role}_body"
    for i, m in enumerate(body.data.materials):
        if part_of(m) == "head" and any(p.material_index == i for p in body.data.polygons):
            body.data.materials[i] = material(f"{role}_face", paint_head(rig, body, head_src, i, role))
    bulk(rig, body)
    kit = Kit(role)
    neck = collar(rig, body, suit)
    shell, on_shell = helmet(rig, body, role, kit)
    yoke, plate, tethers = hans(rig, [body, neck], role, on_shell, kit)
    parts = [neck, yoke, plate, tethers, boom(rig, body, role, on_shell, kit)] + shell
    sit(rig, role)
    apply_rest(rig, [body] + parts)
    # On the figure as it sits: the fingers' folds rounded, the cuffs over the bent wrists, the belts.
    round_hands(body)
    parts += gauntlets(rig, body, suit)
    parts.append(harness(rig, body, [neck, yoke], role, kit))
    if role == "codriver":
        parts += book(rig, role, kit)
    for n in ("Bip01 L Hand", "Bip01 R Hand", "Bip01 Head", "Bip01 L UpperArm", "Bip01 L Foot"):
        print("REST", n, tuple(round(c, 3) for c in rig.data.bones[n].head_local))
    for o in [body] + parts:
        o.data.calc_loop_triangles()
        print("TRIS", o.name, len(o.data.loop_triangles))
    # Few meshes, a draw for each material of each: the helmet, the book with its page, and all the rest on the body.
    apart = [o for o in parts if o.name.endswith(("_helmet", "_book", "_loose"))]
    groups = [[body] + [o for o in parts if o not in apart], apart[:1], apart[1:]]
    for group in filter(None, groups):
        bpy.ops.object.select_all(action="DESELECT")
        for o in group:
            o.select_set(True)
        bpy.context.view_layer.objects.active = group[0]
        bpy.ops.object.join()
        bpy.ops.object.material_slot_remove_unused()
    done = [group[0] for group in groups if group]
    for o in done:
        o.data.calc_loop_triangles()
    print("TOTAL", sum(len(o.data.loop_triangles) for o in done), "triangles,",
          {o.name: [m.name for m in o.data.materials] for o in done})
    bpy.ops.export_scene.gltf(
        filepath=out, export_format="GLB", use_selection=False, export_animations=False, export_skins=True,
        export_morph=False, export_apply=False, export_image_format="AUTO", export_yup=True,
        export_def_bones=False, export_extras=False)
    if preview_dir:
        preview(preview_dir, role, rig)


def preview(out_dir, role, rig):
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 700, 700
    world_ = bpy.data.worlds.new("w")
    scene.world = world_
    world_.use_nodes = True
    world_.node_tree.nodes["Background"].inputs["Color"].default_value = (0.5, 0.55, 0.6, 1)
    world_.node_tree.nodes["Background"].inputs["Strength"].default_value = 1.1
    bpy.ops.object.light_add(type="SUN", rotation=(0.7, 0.3, 0.6))
    bpy.context.object.data.energy = 4.0
    # Context: a seat and, for the driver, the nominal wheel.
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0.12, 0.22))
    bpy.context.object.scale = (0.45, 0.25, 0.08)
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0.25, 0.6))
    bpy.context.object.scale = (0.45, 0.08, 0.7)
    bpy.context.object.rotation_euler = (math.radians(-12), 0, 0)
    if role == "driver":
        bpy.ops.mesh.primitive_torus_add(major_radius=RIM, minor_radius=0.014, location=WHEEL,
                                         rotation=(math.radians(90) - WHEEL_LEAN, 0, 0))
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    bpy.context.collection.objects.link(cam)
    scene.camera = cam
    head = world(rig, "Bip01 Head")
    views = {"front34": (Vector((-1.0, -1.45, 1.05)), Vector((0, -0.12, 0.55)), 45),
             "front": (Vector((0.15, -1.6, 1.0)), Vector((0, 0, 0.62)), 60),
             "left": (Vector((2.2, -0.3, 0.75)), Vector((0, -0.25, 0.5)), 50),
             "right": (Vector((-2.2, -0.3, 0.75)), Vector((0, -0.25, 0.5)), 50),
             "back": (Vector((0.7, 1.2, 1.2)), Vector((0, -0.05, 0.65)), 50),
             "head": (head + Vector((-0.30, -0.55, 0.08)), head + Vector((0, 0, 0.02)), 55),
             "headside": (head + Vector((0.75, 0.05, 0.05)), head + Vector((0, 0, 0.0)), 60),
             "lap": (Vector((0.10, -0.45, 1.05)), Vector((0, -0.10, 0.32)), 40),
             "cockpit": (head + Vector((0, -0.10, 0.09)), Vector((0, -0.55, 0.62)), 20),
             "hand": (Vector((0.42, 0.0, 0.95)), Vector((0.17, -0.40, 0.70)), 55)}
    for name, (eye, at, lens) in views.items():
        cam.location = eye
        cam.rotation_euler = (at - eye).to_track_quat("-Z", "Y").to_euler()
        cam_data.lens = lens
        scene.render.filepath = os.path.join(out_dir, f"{role}_{name}.png")
        bpy.ops.render.render(write_still=True)


role, out = argv[0], argv[1]
prev = next((argv[i + 1] for i, a in enumerate(argv) if a == "--preview"), None)
build(role, out, prev)

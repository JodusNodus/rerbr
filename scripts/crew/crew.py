"""The in-car crew's figures (ours) from Microsoft Rocketbox (MIT), in Blender 5.2 (`scripts/crew/build.sh` runs it).

    blender -b --factory-startup --python crew.py -- ROLE OUT.glb [--preview DIR]

ROLE: driver or codriver. Environment: ROCKETBOX, a Rocketbox clone's `Assets` folder (the avatars' FBX and colour TGA,
the clips' FBX); CREW_WORK, a scratch folder (the painted textures).

Both are the body of Construction_Male_05 (a work jacket and trousers) repainted as a race suit with gloves and
boots, a balaclava painted over the head (the face left), and our open-face helmet with its intercom boom, a HANS
collar with tethers; the co-driver has the head of Male_Adult_05 and a spiral pacenote book in his hands. Sat from
Rocketbox's `m_sit_chair_breathe_01`, the legs and arms placed by IK on a nominal car (the driver's hands on the
rim, the co-driver's holding the book), the fingers curled for the rim; the seated pose is the rest pose of
the exported skin (no clip): the renderer turns the head, the spine and the arms from there (`characters::incar`).

Space (Blender, metres): the seat point (the car's `D_driver_use`/`D_codriver_use`) at the origin, the figure
facing -y, +x its left, +z up. glTF writes (x, z, -y) and the renderer mirrors z: the car's model axes.
"""
import bpy, bmesh, sys, os, math
import numpy as np
from mathutils import Matrix, Vector, Quaternion
from mathutils.bvhtree import BVHTree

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
BOOK = Vector((0.0, -0.19, 0.32))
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
SIZE = {"body": 1024, "head": 512}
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
    return rig, body, key


def tex_path(src, part):
    key = src.split("/")[-1]
    folder = f"{RB}/Avatars/{src}/Textures"
    name = next(f for f in os.listdir(folder) if f.endswith(f"_{part}_color.tga"))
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
    """Per texel of material `mat_index`'s UV island at `size`: `attrs` (vertex rows) interpolated, and the mask."""
    me = obj.data
    me.calc_loop_triangles()
    uv = me.uv_layers.active.data
    k = attrs.shape[1]
    out = np.zeros((size, size, k))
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


def dilate(img, mask, n=6):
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
    lum = orig @ np.array([0.2126, 0.7152, 0.0722])
    fine = np.clip(lum / np.maximum(box_blur(lum, 12), 1e-3), 0.55, 1.5) ** strength
    broad = box_blur(lum, 40)
    broad = np.clip((broad / max(np.median(broad[broad > 0.02]), 1e-3)) ** 0.35, 0.7, 1.1)
    return fine * broad


def smooth(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def paint_body(rig, body, src, mat_index):
    """The race suit, gloves and boots, painted over the jacket's own light and shade."""
    size = SIZE["body"]
    bones = rig.data.bones
    hands = {b.name for b in bones if " Hand" in b.name or "Finger" in b.name}
    feet = {b.name for b in bones if "Foot" in b.name or "Toe" in b.name}
    arms = {b.name for b in bones if "UpperArm" in b.name or "Forearm" in b.name or "Clavicle" in b.name}
    legs = {b.name for b in bones if "Thigh" in b.name or "Calf" in b.name}
    forearms = {b.name for b in bones if "Forearm" in b.name}
    me = body.data
    co = np.array([v.co for v in me.vertices])
    nr = np.array([v.normal for v in me.vertices])
    w = np.stack([group_weights(body, s) for s in (hands, feet, arms, legs, forearms)], axis=1)
    attrs, mask = raster(body, mat_index, size, np.concatenate([co, nr, w], axis=1))
    orig = image_array(tex_path(src, "body"), size)
    P, N, W = attrs[..., :3], attrs[..., 3:6], attrs[..., 6:]
    n = N / np.maximum(np.linalg.norm(N, axis=-1, keepdims=True), 1e-6)
    hand, foot, arm, leg, fore = (W[..., k] for k in range(5))
    x, y, z = P[..., 0], P[..., 1], P[..., 2]
    side = np.sign(x) + (x == 0)
    neck = bones["Bip01 Neck"].head_local.z
    pelvis = bones["Bip01 Pelvis"].head_local.z
    chest = bones["Bip01 Spine2"].head_local.z + 0.06
    out = np.zeros_like(orig) + NAVY
    out_side = n[..., 0] * side
    torso = (arm < 0.5) & (leg < 0.5) & (hand < 0.5) & (foot < 0.5)
    # Side panels down the trunk and the legs' outsides, an orange line at their front edge.
    lat = np.abs(n[..., 0])
    panel = (torso & (lat > 0.80)) | ((leg >= 0.5) & (out_side > 0.80))
    line = (torso & (lat > 0.70) & (lat <= 0.80)) | ((leg >= 0.5) & (out_side > 0.70) & (out_side <= 0.80))
    # Sleeves: a band along their top from the collar to the elbow, the orange line on to the cuff (the cockpit
    # sees the forearms against the dark dash: a white band there was the brightest thing in the cabin).
    sleeve_dir = np.stack([side * 0.6, np.zeros_like(x), np.full_like(x, 0.8)], axis=-1)
    top = (n * sleeve_dir).sum(-1)
    panel |= (arm >= 0.5) & (fore < 0.5) & (top > 0.82)
    line |= (arm >= 0.5) & (top > 0.72) & (top <= 0.82)
    out[panel] = WHITE
    out[line] = ORANGE
    # The zip, a placket either side; a name tag on the left chest, a badge on the right.
    front = n[..., 1] < -0.5
    out[torso & front & (np.abs(x) < 0.018) & (z > pelvis - 0.1)] = NAVY * 0.8
    out[torso & front & (np.abs(x) < 0.004) & (z > pelvis - 0.1)] = KNIT * 2.6
    tag = torso & front & (x > 0.06) & (x < 0.145) & (np.abs(z - chest) < 0.016)
    out[tag] = WHITE
    out[tag & (np.abs(z - chest) < 0.005) & (x > 0.07) & (x < 0.13)] = KNIT
    badge = torso & front & (x < -0.06) & (x > -0.125) & (np.abs(z - chest) < 0.032)
    out[badge] = ORANGE
    out[badge & (x < -0.07) & (x > -0.115) & (np.abs(z - chest) < 0.02)] = WHITE
    out[badge & (x < -0.08) & (x > -0.105) & (np.abs(z - chest) < 0.008)] = NAVY
    # The waist's elastic at the back, the knit collar and cuffs.
    out[torso & (n[..., 1] > 0.2) & (np.abs(z - (pelvis + 0.07)) < 0.03)] = NAVY * 0.7
    out[torso & (z > neck - 0.035)] = KNIT
    wrist = np.stack([np.array(bones[f"Bip01 {s} Hand"].head_local) for s in "LR"])
    near_wrist = np.minimum(*(np.linalg.norm(P - wrist[k], axis=-1) for k in range(2))) < 0.065
    out[(arm >= 0.5) & near_wrist] = KNIT
    # Gloves: black, a grey back, an orange band at the cuff.
    glove = hand >= 0.5
    out[glove] = GLOVE
    out[glove & (out_side > 0.45)] = GLOVE_PANEL
    out[glove & (np.minimum(*(np.linalg.norm(P - wrist[k], axis=-1) for k in range(2))) < 0.02)] = ORANGE * 0.8
    # Boots up over the ankle, a grey sole.
    boot = (foot >= 0.5) | ((leg >= 0.5) & (z < 0.13))
    out[boot] = BOOT
    out[boot & (z < 0.022)] = SOLE
    # The jacket's folds and seams; the skin's knuckles and creases on the gloves, so the fingers read.
    d = detail(orig)
    d = np.where(glove, detail(orig, 1.4), d)
    rgb = dilate(out * d[..., None], mask)
    return save_jpeg(f"{rig.name}_suit", rgb)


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


def paint_head(rig, body, src, mat_index):
    """The balaclava: the head and neck in knit but for an oval round the eyes, nose and mouth."""
    size = SIZE["head"]
    bones = rig.data.bones
    me = body.data
    co = np.array([v.co for v in me.vertices])
    nr = np.array([v.normal for v in me.vertices])
    attrs, mask = raster(body, mat_index, size, np.concatenate([co, nr], axis=1))
    orig = image_array(tex_path(src, "head"), size)
    P, N = attrs[..., :3], attrs[..., 3:6]
    nose = bones["Bip01 MNose"].head_local
    cx, cz = 0.0, nose.z + 0.004
    e = np.sqrt(((P[..., 0] - cx) / 0.050) ** 2 + ((P[..., 2] - cz) / 0.066) ** 2)
    face = (e < 1.0) & (P[..., 1] < nose.y + 0.07)
    hem = (e >= 1.0) & (e < 1.13) & (P[..., 1] < nose.y + 0.07)
    knit = BALACLAVA * detail(orig, 0.25)[..., None]
    out = np.where(face[..., None], orig, knit)
    out[hem] = BALACLAVA * 0.72
    rgb = dilate(out, mask)
    return save_jpeg(f"{rig.name}_head", rgb, 90)


def material(name, path=None, colour=None):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Roughness"].default_value = 0.8
    if path:
        tex = nt.nodes.new("ShaderNodeTexImage")
        tex.image = bpy.data.images.load(path)
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    else:
        lin = [c ** 2.2 for c in colour]
        bsdf.inputs["Base Color"].default_value = (*lin, 1.0)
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


def new_object(name, bm, mats):
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    for m in mats:
        me.materials.append(m)
    for p in me.polygons:
        p.use_smooth = True
    obj = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(obj)
    return obj


# ---------------------------------------------------------------- the helmet

def head_points(rig, body):
    gi = {g.index for g in body.vertex_groups if g.name == "Bip01 Head" or g.name.startswith("Bip01 ") and
          rig.data.bones.get(g.name) and rig.data.bones[g.name].parent and
          rig.data.bones[g.name].parent.name in ("Bip01 Head", "Bip01 MJaw")}
    pts = [v.co.copy() for v in body.data.vertices if sum(g.weight for g in v.groups if g.group in gi) > 0.5]
    return pts


def helmet(rig, body, role):
    """Our open-face rally helmet: an egg-shaped shell 26 mm thick with a rounded rim, the face open from the brow
    to the jaw, the back down to the nape; a liner inside; the intercom's boom to the mouth; HANS anchors. UVs are
    the shell's (azimuth, elevation), painted from 3D."""
    bones = rig.data.bones
    pts = head_points(rig, body)
    xs = [p.x for p in pts]
    ys = [p.y for p in pts]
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

    def radius(d):
        ay = ayf if d.y < 0 else ayb
        az = azt if d.z > 0 else azb
        return 1.0 / math.sqrt((d.x / ax) ** 2 + (d.y / ay) ** 2 + (d.z / az) ** 2)

    def angle_of(p):
        d = (p - C).normalized()
        return math.degrees(math.asin(max(-1, min(1, d.z))))
    brow_el = angle_of(Vector((brow.x, brow.y, brow.z + 0.022)))
    jaw = bones["Bip01 MJaw"].head_local
    jaw_el = angle_of(Vector((C.x + hw, C.y, jaw.z - 0.03)))

    def cut(phi):
        a = abs(phi)
        if a < 48:
            return brow_el
        if a < 80:
            t = (a - 48) / 32
            t = t * t * (3 - 2 * t)
            return brow_el + (jaw_el - brow_el) * t
        if a < 125:
            return jaw_el
        t = min((a - 125) / 45, 1)
        t = t * t * (3 - 2 * t)
        return jaw_el + (-62 - jaw_el) * t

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
        need = (r + gap + T) / radius(d / r)
        scale = max(scale, need)
    print(f"HELMET {role}: C {tuple(round(c, 3) for c in C)} radii {ax:.3f} {ayf:.3f} {ayb:.3f} {azt:.3f} grown {scale:.3f}")
    ax, ayf, ayb, azt, azb = (v * scale for v in (ax, ayf, ayb, azt, azb))

    cols, rows = 48, 14
    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")

    def direction(phi, el):
        p, e = math.radians(phi), math.radians(el)
        return Vector((math.sin(p) * math.cos(e), -math.cos(p) * math.cos(e), math.sin(e)))

    def shell(inner):
        grid = []
        for i in range(cols):
            phi = -180 + 360 * i / cols
            c = cut(phi)
            col = []
            for j in range(rows):
                el = c + (89.0 - c) * (1 - (1 - j / (rows - 1)) ** 1.3)
                d = direction(phi, el)
                r = radius(d) - (T if inner else 0)
                col.append((bm.verts.new(C + d * r), phi, el))
            grid.append(col)
        pole = bm.verts.new(C + Vector((0, 0, radius(Vector((0, 0, 1))) - (T if inner else 0))))
        return grid, pole

    outer, opole = shell(False)
    inner, ipole = shell(True)
    faces = []

    def quad(vs, uvs, mat, flip=False):
        if flip:
            vs, uvs = vs[::-1], uvs[::-1]
        f = bm.faces.new(vs)
        f.material_index = mat
        for loop, uv in zip(f.loops, uvs):
            loop[uv_layer].uv = uv
        faces.append(f)

    def uv_of(phi, el):
        return ((phi + 180) / 360, (el + 70) / 160)

    for grid, pole, mat, flip in ((outer, opole, 0, False), (inner, ipole, 1, True)):
        for i in range(cols):
            a, b = grid[i], grid[(i + 1) % cols]
            for j in range(rows - 1):
                vs = [a[j][0], b[j][0], b[j + 1][0], a[j + 1][0]]
                uvs = [uv_of(a[j][1], a[j][2]), uv_of(a[j][1] + 360 / cols, b[j][2]),
                       uv_of(a[j][1] + 360 / cols, b[j + 1][2]), uv_of(a[j][1], a[j + 1][2])]
                quad(vs, uvs, mat, not flip)
            vs = [a[-1][0], b[-1][0], pole]
            quad(vs, [uv_of(a[j][1], 89), uv_of(a[j][1] + 360 / cols, 89), (0.5, 1.0)], mat, not flip)
    # The rim: a half round from the shell to the liner, bulging past the edge.
    steps = 3
    rim = []
    for i in range(cols):
        o0, o1 = outer[i][0][0].co, outer[i][1][0].co
        n0 = inner[i][0][0].co
        out_dir = (o0 - o1).normalized()
        ring = [outer[i][0][0]]
        for s in range(1, steps):
            t = s / steps
            ring.append(bm.verts.new(o0.lerp(n0, t) + out_dir * math.sin(math.pi * t) * 0.009))
        ring.append(inner[i][0][0])
        rim.append(ring)
    for i in range(cols):
        a, b = rim[i], rim[(i + 1) % cols]
        for s in range(steps):
            quad([a[s + 1], b[s + 1], b[s], a[s]], [(0.0, 0.0)] * 4, 2)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    obj = new_object(f"{role}_helmet", bm, [])
    # The livery, painted on the shell's UVs from where each texel is.
    size = 512
    me = obj.data
    co = np.array([v.co for v in me.vertices])
    attrs, mask = raster(obj, 0, size, co)
    P = attrs - np.array(C)
    d = P / np.maximum(np.linalg.norm(P, axis=-1, keepdims=True), 1e-6)
    shell_c, band_c = (WHITE, NAVY) if role == "driver" else (NAVY, WHITE)
    out = np.zeros((size, size, 3)) + shell_c
    el = np.degrees(np.arcsin(np.clip(d[..., 2], -1, 1)))
    # A band low round the back and sides, an orange line along its top.
    low = el < -8 - 6 * smooth(0.6, 1.0, -d[..., 1])
    out[low] = band_c
    edge = (~low) & (el < -4 - 6 * smooth(0.6, 1.0, -d[..., 1]))
    out[edge] = ORANGE
    # A stripe over the crown, front to back, edged in the band's colour.
    stripe = np.abs(P[..., 0]) < 0.028
    crown = d[..., 2] > -0.1
    out[crown & stripe] = band_c
    out[crown & (np.abs(P[..., 0]) < 0.018)] = ORANGE
    # A white flash on each side.
    out[(np.abs(d[..., 0]) > 0.75) & (el > 2) & (el < 16) & (d[..., 1] > -0.2)] = ORANGE * 0.9
    rgb = dilate(out, mask, 4)
    for m in (material(f"{role}_helmet", save_jpeg(f"{role}_helmet", rgb, 92)), material(f"{role}_liner", colour=(0.07, 0.07, 0.075)),
              material(f"{role}_rim", colour=(0.03, 0.03, 0.03))):
        me.materials.append(m)
    bind(obj, rig, {"Bip01 Head": 1.0})
    return obj, C, radius, (lambda phi, el: C + direction(phi, el) * radius(direction(phi, el)))


def tube(bm, points, radius, mat, sides=8):
    """A round tube through `points` (with capped ends)."""
    rings = []
    for k, p in enumerate(points):
        t = (points[min(k + 1, len(points) - 1)] - points[max(k - 1, 0)]).normalized()
        a = t.orthogonal().normalized()
        b = t.cross(a)
        r = radius(k) if callable(radius) else radius
        rings.append([bm.verts.new(p + (a * math.cos(2 * math.pi * s / sides) + b * math.sin(2 * math.pi * s / sides)) * r)
                      for s in range(sides)])
    for k in range(len(rings) - 1):
        for s in range(sides):
            f = bm.faces.new([rings[k][s], rings[k][(s + 1) % sides], rings[k + 1][(s + 1) % sides], rings[k + 1][s]])
            f.material_index = mat
    for ring, flip in ((rings[0], True), (rings[-1], False)):
        f = bm.faces.new(ring[::-1] if flip else ring)
        f.material_index = mat


def boom(rig, role, on_shell):
    """The intercom's boom: from the helmet's left side by the jaw round to a foam ball before the mouth."""
    bones = rig.data.bones
    lip = bones["Bip01 MUpperLip"].head_local
    start = on_shell(80, -32)
    end = Vector((lip.x + 0.012, lip.y - 0.035, lip.z - 0.006))
    mid = Vector((start.x - 0.005, (start.y + end.y) / 2 - 0.035, (start.z + end.z) / 2 - 0.01))
    pts = []
    for k in range(13):
        t = k / 12
        pts.append(start * (1 - t) ** 2 + mid * 2 * t * (1 - t) + end * t * t)
    bm = bmesh.new()
    tube(bm, pts, lambda k: 0.0045 if k < 11 else 0.011 if k == 11 else 0.011, 0)
    obj = new_object(f"{role}_boom", bm, [material(f"{role}_boom", colour=(0.04, 0.04, 0.04))])
    bind(obj, rig, {"Bip01 Head": 1.0})
    return obj


def hans(rig, body, role, on_shell):
    """The HANS: a carbon yoke over the shoulders and the collar behind the neck, tethered to the helmet."""
    bones = rig.data.bones
    neck = bones["Bip01 Neck"].head_local
    deps = bpy.context.evaluated_depsgraph_get()
    tree = BVHTree.FromObject(body, deps)

    def on_body(p, lift):
        hit, normal, _, _ = tree.find_nearest(p)
        return hit + normal * lift, normal

    bm = bmesh.new()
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
    width, thick = 0.046, 0.013
    rings = []
    for k, p in enumerate(samples):
        q, n = on_body(p, thick / 2 + 0.004)
        t = (samples[min(k + 1, len(samples) - 1)] - samples[max(k - 1, 0)]).normalized()
        b = t.cross(n).normalized()
        n = b.cross(t).normalized()
        prof = [(-1, -1), (1, -1), (1.08, 0), (1, 1), (-1, 1), (-1.08, 0)]
        rings.append([bm.verts.new(q + b * (u * width / 2) + n * (v * thick / 2)) for u, v in prof])
    m = len(rings[0])
    for k in range(len(rings) - 1):
        for s in range(m):
            bm.faces.new([rings[k][s], rings[k][(s + 1) % m], rings[k + 1][(s + 1) % m], rings[k + 1][s]])
    bm.faces.new(rings[0][::-1])
    bm.faces.new(rings[-1])
    # The collar: a curved plate up the back of the neck.
    arc = []
    for s in range(9):
        a = math.radians(-60 + 120 * s / 8)
        arc.append(Vector((math.sin(a) * 0.085, 0.075 + math.cos(a) * 0.012, neck.z - 0.03)))
    plate = []
    for p in arc:
        q, n = on_body(p, 0.006)
        col = []
        for h, (lean, th) in enumerate(((0.0, 0.0), (0.004, 0.0), (0.012, 0.0), (0.016, 0.0))):
            hz = h * 0.03
            base = Vector((q.x, q.y + 0.004 - lean, q.z + hz))
            outw = Vector((q.x, q.y, 0)).normalized() if abs(q.x) > 1e-4 else Vector((0, 1, 0))
            col.append((bm.verts.new(base + outw * 0.012), bm.verts.new(base)))
        plate.append(col)
    for s in range(len(plate) - 1):
        for h in range(3):
            for side in (0, 1):
                vs = [plate[s][h][side], plate[s + 1][h][side], plate[s + 1][h + 1][side], plate[s][h + 1][side]]
                bm.faces.new(vs if side == 0 else vs[::-1])
        bm.faces.new([plate[s][3][0], plate[s + 1][3][0], plate[s + 1][3][1], plate[s][3][1]])
    for s in (0, len(plate) - 1):
        for h in range(3):
            vs = [plate[s][h][0], plate[s][h + 1][0], plate[s][h + 1][1], plate[s][h][1]]
            bm.faces.new(vs if s == 0 else vs[::-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    anchors = {1: plate[1][3][0].co.copy(), -1: plate[-2][3][0].co.copy()}
    hans_obj = new_object(f"{role}_hans", bm, [material(f"{role}_hans", colour=(0.06, 0.06, 0.065))])
    w = []
    for v in hans_obj.data.vertices:
        up = max(0.0, min(1.0, (v.co.z - (neck.z - 0.04)) / 0.09))
        w.append({"Bip01 Spine2": 1.0 - 0.4 * up, "Bip01 Neck": 0.4 * up})
    bind(hans_obj, rig, w)
    # The tethers: a strap each side from the collar's top to the helmet's anchor.
    bm = bmesh.new()
    weights = []
    for sx in (1, -1):
        lo = anchors[sx]
        hi = on_shell(sx * 112, -18)
        across = Vector((0, 0, 1)).cross(hi - lo).normalized() * 0.009
        n_steps = 4
        verts = []
        for k in range(n_steps + 1):
            t = k / n_steps
            p = lo.lerp(hi, t) + Vector((0, 0.004, 0)) * math.sin(math.pi * t)
            verts.append((bm.verts.new(p - across), bm.verts.new(p + across)))
            weights += [t, t]
        for k in range(n_steps):
            bm.faces.new([verts[k][0], verts[k][1], verts[k + 1][1], verts[k + 1][0]])
        # The anchor post on the helmet.
        tube(bm, [hi + (hi - lo).normalized() * -0.004, hi + (hi - lo).normalized() * 0.008], 0.009, 0, 10)
        weights += [1.0] * 20
    tether = new_object(f"{role}_tethers", bm, [material(f"{role}_tether", colour=(0.10, 0.10, 0.11))])
    tw = []
    for k, v in enumerate(tether.data.vertices):
        t = weights[k] if k < len(weights) else 1.0
        tw.append({"Bip01 Head": t, "Bip01 Neck": 1.0 - t} if t < 1.0 else {"Bip01 Head": 1.0})
    bind(tether, rig, tw)
    return [hans_obj, tether]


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

def book(rig, role):
    """A spiral pacenote book, open, held at the bottom by both hands and tipped towards the eyes."""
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
    W, H = 0.15, 0.21
    centre = bottom + up * (H / 2 - 0.035)
    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("UVMap")

    def box(c, w, h, t, mat, uvs=None):
        vs = [bm.verts.new(c + across * (sx * w / 2) + up * (sy * h / 2) + normal * (sz * t / 2))
              for sx in (-1, 1) for sy in (-1, 1) for sz in (-1, 1)]
        idx = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
        for k, f in enumerate(idx):
            face = bm.faces.new([vs[i] for i in f])
            face.material_index = mat
            if uvs and k == 5:  # the +normal face: the page
                for loop, v in zip(face.loops, f):
                    sx = 1 if v & 4 else 0
                    sy = 1 if v & 2 else 0
                    loop[uv].uv = (sx, sy)
    box(centre - normal * 0.006, W + 0.008, H + 0.006, 0.004, 1)
    box(centre, W, H, 0.009, 0, True)
    # The rings along the top.
    top = centre + up * (H / 2 + 0.004)
    for k in range(11):
        c = top + across * (-W / 2 + 0.012 + k * (W - 0.024) / 10)
        pts = [c + up * (math.sin(a) * 0.008) + normal * (math.cos(a) * 0.008 - 0.002)
               for a in np.linspace(-0.4, math.pi * 2 - 0.9, 9)]
        tube(bm, pts, 0.0012, 2, 5)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    # The page: faint lines and handwritten notes (strokes), ours.
    rng = np.random.default_rng(7)
    h, w = 256, 192
    page = np.ones((h, w, 3)) * np.array([0.92, 0.91, 0.86])
    for row in range(16, h - 6, 12):
        page[row, 8:-8] = [0.62, 0.70, 0.85]
        x = 12
        while x < w - 24 and rng.random() < 0.93:
            n = int(rng.integers(6, 26))
            for k in range(n):
                y = row + 2 + int(3 * math.sin(k * 0.9 + x)) + int(rng.integers(0, 2))
                page[max(0, min(h - 1, y)), min(w - 1, x + k)] = [0.08, 0.08, 0.12]
                page[max(0, min(h - 1, y + 1)), min(w - 1, x + k)] = [0.18, 0.18, 0.22]
            x += n + int(rng.integers(5, 12))
    page = page[::-1]  # rows from the bottom
    obj = new_object(f"{role}_book", bm, [material(f"{role}_page", save_jpeg(f"{role}_page", page, 85)),
                                          material(f"{role}_cover", colour=(0.10, 0.16, 0.34)),
                                          material(f"{role}_rings", colour=(0.55, 0.56, 0.58))])
    bind(obj, rig, {"Bip01 L Hand": 0.5, "Bip01 R Hand": 0.5})
    return obj


# ---------------------------------------------------------------- build, export, preview

def build(role, out, preview_dir):
    clear()
    rig, body, key = avatar(BODY)
    rig.name = role
    delete_faces(body, {"helmet"})
    head_src = HEADS[role] or BODY
    suit = next(i for i, m in enumerate(body.data.materials) if part_of(m) == "body")
    body.data.materials[suit] = material(f"{role}_suit", paint_body(rig, body, BODY, suit))
    if HEADS[role]:
        swap_head(rig, body, HEADS[role])
    body.name = f"{role}_body"
    for i, m in enumerate(body.data.materials):
        if part_of(m) == "head" and any(p.material_index == i for p in body.data.polygons):
            body.data.materials[i] = material(f"{role}_face", paint_head(rig, body, head_src, i))
    bulk(rig, body)
    hel, C, radius, on_shell = helmet(rig, body, role)
    extra = [hel, boom(rig, role, on_shell)] + hans(rig, body, role, on_shell)
    sit(rig, role)
    apply_rest(rig, [body] + extra)
    if role == "codriver":
        extra.append(book(rig, role))
    for n in ("Bip01 L Hand", "Bip01 R Hand", "Bip01 Head", "Bip01 L UpperArm", "Bip01 L Foot"):
        print("REST", n, tuple(round(c, 3) for c in rig.data.bones[n].head_local))
    for o in [body] + extra:
        o.data.calc_loop_triangles()
        print("TRIS", o.name, len(o.data.loop_triangles))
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
    world_.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.8
    bpy.ops.object.light_add(type="SUN", rotation=(0.7, 0.3, 2.4))
    bpy.context.object.data.energy = 3.0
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
    views = {"front34": (Vector((-1.4, -2.0, 1.2)), Vector((0, -0.2, 0.55)), 45),
             "side": (Vector((2.6, -0.3, 0.75)), Vector((0, -0.25, 0.55)), 45),
             "head": (head + Vector((-0.30, -0.55, 0.08)), head + Vector((0, 0, 0.02)), 60),
             "back": (Vector((0.9, 1.6, 1.4)), Vector((0, -0.1, 0.6)), 45),
             "hands": (Vector((0.25, 0.25, 1.15)), Vector((0, -0.38, 0.68)), 32),
             "hand": (Vector((0.45, -0.05, 0.85)), Vector((0.17, -0.40, 0.70)), 55),
             "handfront": (Vector((0.05, -0.85, 0.85)), Vector((0.17, -0.40, 0.70)), 55)}
    for name, (eye, at, lens) in views.items():
        cam.location = eye
        cam.rotation_euler = (at - eye).to_track_quat("-Z", "Y").to_euler()
        cam_data.lens = lens
        scene.render.filepath = os.path.join(out_dir, f"{role}_{name}.png")
        bpy.ops.render.render(write_still=True)


role, out = argv[0], argv[1]
prev = next((argv[i + 1] for i, a in enumerate(argv) if a == "--preview"), None)
build(role, out, prev)

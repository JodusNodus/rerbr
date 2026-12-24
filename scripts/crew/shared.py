"""What the crew's builders share (`crew.py`, `arms.py`): painting in a mesh's UV space and building on the figure."""
import bpy, bmesh, math, os
import numpy as np
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree

WORK = os.environ["CREW_WORK"]
os.makedirs(WORK, exist_ok=True)

# Colours (sRGB 0..1); the renderer turns the navy and the orange into the team's.
NAVY = np.array([0.075, 0.105, 0.22])
WHITE = np.array([0.86, 0.87, 0.88])
ORANGE = np.array([0.93, 0.40, 0.07])
KNIT = np.array([0.15, 0.15, 0.17])
GLOVE = np.array([0.085, 0.085, 0.09])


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
    """`img` grown `n` texels out of its `mask`, each new texel the mean of its neighbours in it."""
    h, w, k = img.shape
    flat, inside = img.reshape(-1, k).copy(), mask.copy()
    for _ in range(n):
        around = [np.roll(inside, by, axis=(0, 1)) for by in ((1, 0), (-1, 0), (0, 1), (0, -1))]
        y, x = np.nonzero(~inside & np.logical_or.reduce(around))
        total, count = np.zeros((len(y), k)), np.zeros((len(y), 1))
        for on, (dy, dx) in zip(around, ((1, 0), (-1, 0), (0, 1), (0, -1))):
            here = on[y, x][:, None]
            total += flat[(y - dy) % h * w + (x - dx) % w] * here
            count += here
        flat[y * w + x] = total / count
        inside[y, x] = True
    return flat.reshape(h, w, k)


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

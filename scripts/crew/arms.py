"""The crew's gloves and sleeves (`crew.py` builds the rest): the hands are Blender Studio's realistic hand (CC0).

The hand is worked on in its own frame, metres from the wrist: `f` along the palm to the middle finger, `p` out of the
palm, `t` towards the thumb. It is one hand for both sides: the left is its mirror.
"""
from shared import *
from mathutils import Matrix, Vector

HAND = "Hand  - Realistic"
SIDE = {"L": 1, "R": -1}
SIZE = 2048
# The mesh's wrist, and a glove's hand against it.
WRIST = np.array([0.004, 0.0, -0.004])
HAND_SCALE = 1.03
LEATHER = 0.0014
# The joints (the mesh's metres), from its edge loops: each finger's knuckle, two joints and tip; the thumb first.
JOINTS = np.array([
    [[0.024, 0.012, -0.024], [0.0555, 0.0175, -0.0600], [0.0755, 0.0237, -0.0865], [0.0925, 0.0244, -0.1115]],
    [[0.0300, -0.0040, -0.0980], [0.0452, -0.0005, -0.1425], [0.0485, 0.0048, -0.1640], [0.0587, 0.0141, -0.1856]],
    [[0.0090, -0.0050, -0.1010], [0.0141, -0.0015, -0.1495], [0.0148, 0.0068, -0.1760], [0.0235, 0.0133, -0.2033]],
    [[-0.0095, -0.0020, -0.0990], [-0.0136, 0.0024, -0.1465], [-0.0148, 0.0123, -0.1670], [-0.0071, 0.0193, -0.1923]],
    [[-0.0270, 0.0030, -0.0920], [-0.0422, 0.0100, -0.1240], [-0.0490, 0.0140, -0.1420], [-0.0470, 0.0224, -0.1638]],
])
# Half the way over which a joint bends the skin, the knuckles' first, m; the thumb's root is broad.
BEND = np.array([[0.022, 0.012, 0.009]] + [[0.013, 0.008, 0.006]] * 4)
# A gloved finger's radius along each of its bones, m.
FINGER = np.array([[0.0150, 0.0130, 0.0112]] + [[0.0128, 0.0116, 0.0106]] * 3 + [[0.0112, 0.0102, 0.0092]])


def own_frame(x):
    """The mesh's points in the hand's frame."""
    d = (x - WRIST) * HAND_SCALE
    return np.stack([-d[..., 2], d[..., 1], d[..., 0]], axis=-1)


# ---------------------------------------------------------------- bending

def turn(axis, angle):
    axis = np.asarray(axis, float) / np.linalg.norm(axis)
    x, y, z = axis
    k = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    return np.eye(3) + math.sin(angle) * k + (1 - math.cos(angle)) * k @ k


def about(centre, rotation):
    m = np.eye(4)
    m[:3, :3] = rotation
    m[:3, 3] = centre - rotation @ centre
    return m


def quaternion(r):
    return np.array(Matrix(r).to_quaternion())


def times(a, b):
    w, x, y, z = np.moveaxis(a, -1, 0)
    q, i, j, k = np.moveaxis(b, -1, 0)
    return np.stack([w * q - x * i - y * j - z * k, w * i + x * q + y * k - z * j,
                     w * j - x * k + y * q + z * i, w * k + x * j - y * i + z * q], axis=-1)


def bent(points, weights, bones):
    """The skin's `points` moved by the 4x4 `bones` as dual quaternions blend: a bent finger keeps its girth."""
    real = np.array([quaternion(m[:3, :3]) for m in bones])
    real *= np.where(real @ real[0] < 0, -1, 1)[:, None]
    dual = 0.5 * times(np.array([[0, *m[:3, 3]] for m in bones]), real)
    r, d = weights @ real, weights @ dual
    n = np.linalg.norm(r, axis=1, keepdims=True)
    r, d = r / n, d / n
    back = r * [1, -1, -1, -1]
    p = np.concatenate([np.zeros((len(points), 1)), points], axis=1)
    return times(times(r, p), back)[:, 1:] + 2 * times(d, back)[:, 1:]


class Pose:
    """The hand's bones: 0 the palm, 1 the forearm, then each finger's three from the thumb's on."""

    def __init__(self):
        self.joints = own_frame(JOINTS)
        self.bones = [np.eye(4) for _ in range(2 + 15)]
        d = np.diff(self.joints, axis=1)
        along = d / np.linalg.norm(d, axis=2, keepdims=True)
        # A finger bends about its own across; the thumb towards the palm and the fingers.
        closes = np.array([[0, 0.6, -0.8]] + [[0, 1, 0]] * 4)
        mean = along.sum(axis=1)
        self.across = np.cross(mean, closes)
        self.across /= np.linalg.norm(self.across, axis=1, keepdims=True)

    def at(self, finger, joint):
        """Joint `joint` (3: the tip) of `finger` now."""
        m = self.bones[2 + finger * 3 + max(joint - 1, 0)] if joint else self.bones[0]
        return m[:3, :3] @ self.joints[finger, joint] + m[:3, 3]

    def bend(self, finger, joint, angle, axis=None):
        """Turns `finger` from `joint` out by `angle` about its across, or about `axis` (the palm's frame)."""
        first = 2 + finger * 3
        parent = self.bones[first + joint - 1] if joint else self.bones[0]
        axis = parent[:3, :3] @ self.across[finger] if axis is None else np.asarray(axis, float)
        m = about(self.at(finger, joint), turn(axis, angle))
        for k in range(joint, 3):
            self.bones[first + k] = m @ self.bones[first + k]

    def samples(self, finger, bone, count=5):
        a, b = self.at(finger, bone), self.at(finger, bone + 1)
        return a + (b - a) * np.linspace(0.15 if bone == 0 else 0.0, 1.0 if bone < 2 else 0.8, count)[:, None]


class Rim:
    """A steering wheel's rim in the hand's frame: its circle's centre and axis, its radius and its tube's; the way
    the thumb lies on it (`along`)."""

    def __init__(self, centre, axis, radius, tube, along):
        self.centre, self.axis, self.radius, self.tube = centre, axis / np.linalg.norm(axis), radius, tube
        self.along = along

    def nearest(self, points):
        """The circle's points nearest to `points`."""
        d = points - self.centre
        flat = d - (d @ self.axis)[..., None] * self.axis
        return self.centre + flat / np.linalg.norm(flat, axis=-1, keepdims=True) * self.radius

    def off(self, points):
        """How far `points` are from the tube's surface."""
        return np.linalg.norm(points - self.nearest(points), axis=-1) - self.tube


class Plate:
    """A flat board (the book) in the hand's frame: its centre, its axes (rows: across, up, out) and half its sizes."""

    def __init__(self, centre, axes, half, along):
        self.centre, self.axes, self.half, self.along = centre, axes, np.asarray(half), along

    def off(self, points):
        q = np.abs((points - self.centre) @ self.axes.T) - self.half
        return np.linalg.norm(np.maximum(q, 0), axis=-1) + np.minimum(q.max(axis=-1), 0)


def close_on(pose, thing, most):
    """Closes the fingers on `thing` joint by joint, until each bone lies on it or is bent by its `most` degrees, and
    lays the thumb on it, pointing `thing.along`."""
    for finger in range(1, 5):
        for bone in range(3):
            for _ in range(most[bone]):
                if (thing.off(pose.samples(finger, bone)) < FINGER[finger, bone]).any():
                    break
                pose.bend(finger, bone, math.radians(1))
    up = thing.along / np.linalg.norm(thing.along)
    start = [b.copy() for b in pose.bones]

    def cost(a):
        pose.bones[:] = [b.copy() for b in start]
        for k, axis in enumerate(np.eye(3)):
            pose.bend(0, 0, a[k], axis)
        pose.bend(0, 1, a[3])
        pose.bend(0, 2, a[4])
        gap = [thing.off(pose.samples(0, bone)) - FINGER[0, bone] for bone in range(3)]
        tip = pose.at(0, 3) - pose.at(0, 1)
        tip /= np.linalg.norm(tip)
        crowd = [np.linalg.norm(pose.samples(0, b)[:, None] - pose.samples(1, k)[None], axis=2).min() - 0.024
                 for b in (1, 2) for k in range(3)]
        return (sum((np.minimum(g, 0) ** 2).sum() for g in gap) * 4e5 + (gap[2] ** 2).sum() * 1.2e5
                + (gap[1][-1] ** 2) * 6e4 + (1 - tip @ up) * 6 + (np.minimum(crowd, 0) ** 2).sum() * 4e5
                + (np.array(a) ** 2 @ [1.2, 1.2, 1.2, 0.5, 0.3])
                + sum(max(0.0, -b - 0.1) ** 2 + max(0.0, b - 1.2) ** 2 for b in a[3:]) * 200)

    a, best, step = np.zeros(5), None, 0.4
    best = cost(a)
    while step > 0.004:
        better = False
        for k in range(5):
            for way in (step, -step):
                b = a.copy()
                b[k] += way
                c = cost(b)
                if c < best:
                    a, best, better = b, c, True
        if not better:
            step /= 2
    cost(a)
    print("THUMB", [round(math.degrees(x)) for x in a], f"cost {best:.2f}")


# ---------------------------------------------------------------- the glove

def hand_mesh(source):
    """The hand once subdivided: points in its frame, faces, a UV for each face's corners."""
    with bpy.data.libraries.load(source) as (there, here):
        here.objects = [HAND]
    obj = here.objects[0]
    bpy.context.collection.objects.link(obj)
    for m in list(obj.modifiers):
        obj.modifiers.remove(m)
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    # Open at the forearm's end: the cuff's mouth.
    end = max(v.co.z for v in bm.verts)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.normal.z > 0.6 and f.calc_center_median().z > end - 0.012], context="FACES")
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.to_mesh(obj.data)
    bm.free()
    mod = obj.modifiers.new("fine", "SUBSURF")
    mod.levels = 1
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.modifier_apply(modifier=mod.name)
    me = obj.data
    points = own_frame(np.array([v.co for v in me.vertices]))
    faces = [tuple(p.vertices) for p in me.polygons]
    uv = me.uv_layers.active.data
    uvs = [[tuple(uv[l].uv) for l in p.loop_indices] for p in me.polygons]
    bpy.data.objects.remove(obj)
    return points, faces, uvs


def normals(points, faces):
    quads = np.array([f if len(f) == 4 else (*f, f[-1]) for f in faces])
    a, b, c, d = (points[quads[:, k]] for k in range(4))
    n = np.cross(c - a, d - b)
    out = np.zeros_like(points)
    for k in range(4):
        np.add.at(out, quads[:, k], n)
    return out / np.maximum(np.linalg.norm(out, axis=1, keepdims=True), 1e-12)


def spread(values, faces, times_, keep=0.5):
    """`values` (a row a vertex) smoothed over the mesh."""
    edges = np.array(sorted({tuple(sorted((f[k], f[(k + 1) % len(f)]))) for f in faces for k in range(len(f))}))
    count = np.bincount(edges.ravel(), minlength=len(values))[:, None]
    for _ in range(times_):
        around = np.zeros_like(values)
        np.add.at(around, edges[:, 0], values[edges[:, 1]])
        np.add.at(around, edges[:, 1], values[edges[:, 0]])
        values = values * keep + around / count * (1 - keep)
    return values


def hand_weights(points, faces):
    """A vertex's share of each bone of [`Pose`], which finger it is on and how far along it (joints at 0, 1, 2)."""
    joints = own_frame(JOINTS)
    n = len(points)
    off, place, bone = np.full((n, 5), 9.0), np.zeros((n, 5)), np.zeros((n, 5, 3))
    for finger in range(5):
        for k in range(3):
            a, b = joints[finger, k], joints[finger, k + 1]
            s = (points - a) @ (b - a) / ((b - a) @ (b - a))
            d = np.linalg.norm(points - a - np.clip(s, 0, 1)[:, None] * (b - a), axis=1)
            nearer = d < off[:, finger]
            off[nearer, finger] = d[nearer]
            place[nearer, finger] = (k + s)[nearer]
            # Past the joint `k`, over the way it bends.
            bone[:, finger, k] = smooth(-1, 1, s * np.linalg.norm(b - a) / BEND[finger, k])
    finger = off.argmin(axis=1)
    weights = np.zeros((n, 17))
    for i in range(n):
        reach = np.minimum.accumulate(bone[i, finger[i]])
        weights[i, 2 + finger[i] * 3:5 + finger[i] * 3] = reach - np.append(reach[1:], 0)
        weights[i, 0] = 1 - reach[0]
    arm = smooth(0.006, -0.022, points[:, 0])
    weights *= (1 - arm)[:, None]
    weights[:, 1] = arm
    return spread(weights, faces, 3), finger, place[np.arange(n), finger]


# ---------------------------------------------------------------- holding

class Hold:
    """A hand on something: the wrist, the hand's axes in the figure's space (rows `f`, `p`, `t`) and its fingers."""

    def __init__(self, side, spot, on_hand, f, p):
        """The point `on_hand` of the hand's frame at `spot`, the palm along `f` and facing `p`."""
        f, p = np.array(f.normalized()), np.array(p.normalized())
        self.side = side
        self.axes = np.array([f, p, np.cross(f, p) * -SIDE[side]])
        self.wrist = Vector(np.array(spot) - np.asarray(on_hand) @ self.axes)
        self.pose = Pose()

    def inside(self, direction):
        """A direction of the figure's space in the hand's frame."""
        return self.axes @ np.array(direction)

    def out(self, points):
        return points @ self.axes + np.array(self.wrist)


def on_wheel(side, centre, radius, tube, grip, lean):
    """The hand round a wheel's rim `grip` above level: the rim across the palm under the knuckles, the palm facing in
    and a little ahead, the thumb up the rim."""
    tilt = Matrix.Rotation(lean, 3, "X")
    up, ahead, out = tilt @ Vector((0, 0, 1)), tilt @ Vector((0, -1, 0)), Vector((SIDE[side], 0, 0))
    radial = out * math.cos(grip) + up * math.sin(grip)
    tangent = up * math.cos(grip) - out * math.sin(grip)
    turned, slant = math.radians(12), math.radians(27)
    palm = ahead * math.sin(turned) - radial * math.cos(turned)
    along = ahead * math.cos(turned) + radial * math.sin(turned)
    on_hand = np.array([0.080, 0.017 + tube, 0.002])
    hold = Hold(side, centre + radial * radius, on_hand, along * math.cos(slant) + tangent * math.sin(slant), palm)
    rim = Rim(on_hand - hold.inside(radial) * radius, hold.inside(ahead), radius, tube,
              hold.inside(tangent * 0.75 - radial * 0.60 + ahead * 0.25))
    close_on(hold.pose, rim, (88, 100, 70))
    return hold


def on_book(side, centre, up, normal, half):
    """The hand under the lower corner of a book (`half` its sizes: across, up, thick), the thumb on the page."""
    out = Vector((SIDE[side], 0, 0))
    palm = normal * 0.80 - out * 0.60
    along = up * 0.62 + (out * -0.80 - normal * 0.60) * 0.78
    spot = centre + out * half[0] - up * (half[1] - 0.050)
    on_hand = np.array([0.078, 0.022, 0.016])
    hold = Hold(side, spot, on_hand, along, palm)
    axes = np.array([hold.inside(v) for v in (out, up, normal)])
    plate = Plate(on_hand - axes[0] * half[0] + axes[1] * (half[1] - 0.050), axes, half,
                  hold.inside(up * 0.75 - out * 0.65))
    close_on(hold.pose, plate, (40, 45, 25))
    return hold


# ---------------------------------------------------------------- light and shade

def shade(points, faces, reach=0.05, rays=40):
    """A vertex's share of the open sky over it, the surface itself in the way, and how far it stands out of its
    neighbours' plane (folds' crests over 0, their floors under it), m."""
    n = normals(points, faces)
    tree = BVHTree.FromPolygons([Vector(p) for p in points], faces)
    k = np.arange(rays) + 0.5
    z, turned = np.sqrt(1 - k / rays), k * math.pi * (1 + math.sqrt(5))
    fan = np.stack([np.sqrt(1 - z * z) * np.cos(turned), np.sqrt(1 - z * z) * np.sin(turned), z], axis=1)
    open_ = np.empty(len(points))
    for i, (p, d) in enumerate(zip(points, n)):
        a = np.cross(d, [1, 0, 0] if abs(d[0]) < 0.8 else [0, 1, 0])
        a /= np.linalg.norm(a)
        ways = fan @ np.array([a, np.cross(d, a), d])
        start = Vector(p + d * 0.0008)
        open_[i] = sum(tree.ray_cast(start, Vector(w), reach)[0] is None for w in ways) / rays
    crest = ((points - spread(points, faces, 2, 0.0)) * n).sum(axis=1)
    return spread(open_[:, None], faces, 1)[:, 0], spread(crest[:, None], faces, 1)[:, 0]


# ---------------------------------------------------------------- the glove

def cuffed(points):
    """The forearm's end as a gauntlet: close at the wrist, then wide over the sleeve, with a rolled hem."""
    x = points.copy()
    back = -x[:, 0]
    flare = 1.0 + 0.10 * smooth(0.012, 0.028, back) + 0.22 * smooth(0.028, 0.080, back)
    ring = 0.0016 * np.exp(-((back - 0.020) / 0.0045) ** 2) + 0.0022 * smooth(0.071, 0.077, back)
    centre = np.array([points[(back > 0.03)][:, k].mean() for k in (1, 2)])
    side = x[:, 1:] - centre
    length = np.maximum(np.linalg.norm(side, axis=1, keepdims=True), 1e-6)
    grown = centre + side * flare[:, None] + side / length * ring[:, None]
    share = smooth(-0.004, 0.014, back)[:, None]
    x[:, 1:] += (grown - x[:, 1:]) * share
    return x


def padded(points, n):
    """The back's pad over the knuckles, m out of the glove."""
    f, t = points[:, 0], points[:, 2]
    over = np.minimum(0.018 - np.abs(f - 0.098 + 0.10 * np.abs(t)), 0.040 - np.abs(t - 0.001))
    return 0.0016 * smooth(0.0, 0.004, over) * smooth(-0.1, -0.5, n[:, 1])


def paint_glove(P, n, finger, place, light, crest, way):
    """A glove's colours by where each texel is on the flat hand (metres); `way` the letters run along the thumb's side."""
    f, p, t = P[..., 0], P[..., 1], P[..., 2]
    out = np.zeros((*f.shape, 3)) + GLOVE * 1.25
    texel = 0.0004
    on_finger = place > 0.35
    # The palm's side in grey suede, the grip's print on it.
    palm = np.where(f > -0.004, n[..., 1] - 0.25, -1.0)
    lay(out, GLOVE * 2.3, palm * 0.01, texel * 2)
    dots = np.hypot((f / 0.0075 + np.round(t / 0.0065) % 2 * 0.5) % 1 - 0.5, (t / 0.0065 + 0.5) % 1 - 0.5)
    lay(out, GLOVE * 1.1, np.minimum(palm * 0.01, (0.27 - dots) * 0.007), texel * 2)
    # Stretch ribs over the fingers' joints, on the back.
    behind = -n[..., 1] - 0.30
    for joint in (1, 2):
        near = 0.30 - np.abs(place - joint)
        ribs = 0.5 + 0.5 * np.sin((place - joint) * (75 if joint == 1 else 45))
        cover = np.clip(np.minimum(near * 20, behind * 6), 0, 1) * (finger > 0.5)
        out *= (1 - cover * (0.10 + 0.50 * ribs))[..., None]
    # The pad over the knuckles, piped in the team's colour.
    over = np.minimum(0.018 - np.abs(f - 0.098 + 0.10 * np.abs(t)), 0.040 - np.abs(t - 0.001))
    over = np.where(behind > -0.05, over, -1.0)
    lay(out, ORANGE, over + 0.0016, texel * 2)
    lay(out, GLOVE * 2.4, over, texel * 2)
    # The seams outside, along the fingers' sides, stitched.
    side = np.abs(n[..., 1] + 0.02) * 0.008
    seam = np.where(on_finger | ((f > 0.02) & (f < 0.10)), 0.0006 - side, -1.0)
    lay(out, WHITE * 0.55, np.where(np.sin((f + t) * 2600) > -0.3, seam, -1.0), texel)
    # The wrist's strap and the cuff with its hem.
    back = -f
    lay(out, GLOVE * 0.75, 0.0075 - np.abs(back - 0.020), texel * 2)
    lay(out, WHITE * 0.5, 0.0004 - np.abs(np.abs(back - 0.020) - 0.0060), texel)
    lay(out, NAVY, back - 0.030, texel * 2)
    lay(out, WHITE * 0.6, 0.0004 - np.abs(back - 0.0325), texel)
    lay(out, ORANGE, back - 0.0715, texel * 2)
    back = (n[..., 1] < 0)[:, 0]
    lettered = out[back]
    write(lettered, (t * way)[back], f[back], "RERBR", (0.0, 0.0965), 0.0085, WHITE, texel)
    write(lettered, (t * way)[back], f[back], "RERBR", (0.0, -0.052), 0.0095, WHITE, texel)
    out[back] = lettered
    weave = 1 + 0.05 * np.sin(f * 5200) * np.sin(t * 5200 + p * 5200)
    return out * (weave * (0.42 + 0.62 * light) * (1 + np.clip(crest * 260, -0.30, 0.30)))[..., None]


def bones_of(side):
    return [f"Bip01 {side} Hand", f"Bip01 {side} Forearm"] + [
        f"Bip01 {side} Finger{k}{joint}" for k in range(5) for joint in ("", "1", "2")]


def glove(hold, hand, elbow):
    """The glove in its hold: its mesh in the figure's space, weights by bone, UVs and what it is painted by."""
    points, faces, uvs = hand
    weights, finger, place = hand_weights(points, faces)
    n = normals(points, faces)
    flat = cuffed(points + n * LEATHER)
    n = normals(flat, faces)
    full = flat + n * padded(flat, n)[:, None]
    # The cuff along the forearm.
    arm = hold.inside(np.array(elbow - hold.wrist))
    r = Vector((-1, 0, 0)).rotation_difference(Vector(arm)).to_matrix()
    hold.pose.bones[1] = about(np.zeros(3), np.array(r))
    print(f"WRIST {hold.side}: bent by {math.degrees(Vector((-1, 0, 0)).angle(Vector(arm))):.0f} degrees")
    posed = bent(full, weights, hold.pose.bones)
    light, crest = shade(posed, faces)
    names = bones_of(hold.side)
    shares = [{names[k]: w for k, w in enumerate(row) if w > 0.01} for row in weights / weights.sum(axis=1, keepdims=True)]
    # The cuff's own middle, where the sleeve goes in.
    cuff = flat[-flat[:, 0] > 0.03][:, 1:].mean(axis=0)
    mouth = Vector(hold.out((hold.pose.bones[1][:3, :3] @ [0, *cuff])[None])[0])
    look = np.concatenate([flat, n, (finger[:, None] > 0) * 1.0, place[:, None], light[:, None], crest[:, None]], axis=1)
    return hold.out(posed), faces, uvs, shares, look, mouth


# ---------------------------------------------------------------- the sleeve

AROUND, ALONG = 44, 74
# Where the sleeve starts, from the shoulder's joint, and how far short of the wrist it ends (in the cuff), m.
SEAM, SHORT = 0.050, 0.036
# How much longer than the arm it is cut: the folds.
SLACK = 1.13
# How long the cloth falls, frames, and round the sleeve as it is painted, m.
FRAMES = 32
WIDE = 0.36


def line(shoulder, elbow, wrist, count):
    """The arm's middle line rounded at the elbow, from the seam to the cuff: points and how far along each is."""
    a, b, c = (np.array(v) for v in (shoulder, elbow, wrist))
    upper, lower = np.linalg.norm(b - a), np.linalg.norm(c - b)
    s = np.linspace(SEAM, upper + lower - SHORT, count)
    fine = np.linspace(-0.08, 0.08, 33)

    def at(x):
        x = x[..., None]
        return np.where(x < upper, a + (b - a) * x / upper, b + (c - b) * (x - upper) / lower)
    # The polyline's mean over a window about each point: round at the bend, itself elsewhere.
    kernel = 1 - np.abs(fine) / 0.085
    return (at(s[:, None] + fine[None]) * kernel[None, :, None]).sum(axis=1) / kernel.sum(), s, upper


def frames(points, out):
    """Two axes across a line at each of its points, the first towards `out`, not turning about the line."""
    t = np.gradient(points, axis=0)
    t /= np.linalg.norm(t, axis=1, keepdims=True)
    a = np.empty_like(t)
    last = np.asarray(out, float)
    for k in range(len(t)):
        last = last - t[k] * (last @ t[k])
        last = last / np.linalg.norm(last)
        a[k] = last
    return a, np.cross(t, a)


def drape(rows, rest, limb):
    """The sleeve's `rows` (a ring each) as cloth cut to `rest`, let go over the arm `limb`, its two ends held."""
    bm, layer = mesh()
    count = len(rows[0])
    sheet(bm, layer, [[Vector(p) for p in row] for row in rows], [[(0, 0)] * (count + 1)] * len(rows), closed=True)
    me = bpy.data.meshes.new("cloth")
    bm.to_mesh(me)
    bm.free()
    cloth = bpy.data.objects.new("cloth", me)
    bpy.context.collection.objects.link(cloth)
    cloth.shape_key_add(name="Basis")
    cut = cloth.shape_key_add(name="cut")
    cut.value = 0
    for k, p in enumerate(np.concatenate(rest)):
        cut.data[k].co = p
    pin = cloth.vertex_groups.new(name="pin")
    for j, held in ((0, 1.0), (1, 1.0), (2, 0.5), (len(rows) - 3, 0.5), (len(rows) - 2, 1.0), (len(rows) - 1, 1.0)):
        pin.add([j * count + i for i in range(count)], held, "REPLACE")
    bm, layer = mesh()
    tube(bm, layer, [Vector(p) for p in limb[0]], lambda k: limb[1][k], (0, 0), 20)
    me = bpy.data.meshes.new("limb")
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    bm.to_mesh(me)
    bm.free()
    arm = bpy.data.objects.new("limb", me)
    bpy.context.collection.objects.link(arm)
    arm.modifiers.new("solid", "COLLISION")
    arm.collision.thickness_outer = 0.003
    arm.collision.cloth_friction = 12
    mod = cloth.modifiers.new("cloth", "CLOTH")
    c, hit = mod.settings, mod.collision_settings
    c.quality, c.mass, c.air_damping = 5, 0.35, 4
    c.tension_stiffness = c.compression_stiffness = 60
    c.shear_stiffness, c.bending_stiffness = 12, 3.0
    c.tension_damping = c.compression_damping = 12
    c.vertex_group_mass = "pin"
    c.rest_shape_key = cut
    hit.collision_quality, hit.distance_min = 2, 0.003
    hit.use_self_collision, hit.self_distance_min = True, 0.003
    mod.point_cache.frame_start, mod.point_cache.frame_end = 1, FRAMES
    scene = bpy.context.scene
    for frame in range(1, FRAMES + 1):
        scene.frame_set(frame)
    done = cloth.evaluated_get(bpy.context.evaluated_depsgraph_get())
    out = np.array([v.co for v in done.data.vertices])
    scene.frame_set(1)
    bpy.data.objects.remove(cloth)
    bpy.data.objects.remove(arm)
    return out


def paint_sleeve(u, y, whole, elbow, light, crest):
    """A sleeve's colours: `u` metres round it from its outside, `y` along it from the seam, `whole` its length."""
    out = np.zeros((*u.shape, 3)) + NAVY
    texel, line_ = 0.0005, 0.0042
    a = np.abs(u)
    # White over the shoulder to a point above the elbow, the piping on to the cuff.
    half = 0.064 * smooth(elbow - 0.030, elbow - 0.115, y) ** 0.7
    lay(out, ORANGE, np.maximum(half + line_ * 1.5, line_ * 0.8) - a, texel)
    lay(out, WHITE, np.where(y < elbow - 0.030, half - a, -1.0), texel)
    write(out, u, -y, "RERBR", (0.0, -0.062), 0.022, NAVY, texel)
    # The stretch panel inside the elbow, ribbed, and the seam under the arm.
    under = np.minimum(np.abs(np.abs(u) - 0.5 * WIDE), 1.0)
    lay(out, NAVY * 0.62, 0.0007 - under, texel)
    for off in (0.004, -0.004):
        lay(out, NAVY * 1.5, np.where(np.sin(y * 2400) > -0.2, 0.0003 - np.abs(under + off), -1.0), texel)
    lay(out, NAVY * 1.55, np.where(np.sin(y * 2400) > -0.2, 0.0003 - np.abs(a - half - line_ * 2.6), -1.0), texel)
    lay(out, KNIT, y - (whole - 0.018), texel)
    weave = 1 + 0.045 * np.sin(u * 4200) * np.sin(y * 4200)
    return out * (weave * (0.50 + 0.54 * light) * (1 + np.clip(crest * 150, -0.28, 0.24)))[..., None]


def sleeve(rig, side, body, stump, cuff, wrist):
    """A race suit's sleeve from the shoulder's seam into the glove's cuff: cloth cut longer than the arm and let fall
    on it, so the folds are where the arm bends it. `cuff` is the glove's surface, `wrist` the middle of its mouth's line."""
    at = lambda name: rig.data.bones[f"Bip01 {side} {name}"].head_local
    shoulder, elbow = at("UpperArm"), at("Forearm")
    middle, s, upper = line(shoulder, elbow, wrist, ALONG)
    a, b = frames(middle, (SIDE[side], 0, 0.25))
    turned = -np.linspace(-math.pi, math.pi, AROUND, endpoint=False)
    ways = a[:, None] * np.cos(turned)[None, :, None] + b[:, None] * np.sin(turned)[None, :, None]
    # As wide as the suit is at the seam, then a sleeve's cut.
    seam = filled([[outermost(stump, Vector(middle[0]), Vector(w), 0.12) for w in ways[0]]])
    seam = blurred(np.minimum(seam, np.median(seam) * 1.25), 3)[0] + 0.004
    whole = s[-1] - s[0]
    y = s - s[0]
    cut = np.interp(s, [0, upper - 0.10, upper, upper + 0.10, s[-1] - 0.03, s[-1]], [0.062, 0.059, 0.057, 0.051, 0.037, 0.030])
    join = smooth(0.09, 0.0, y)[:, None]
    radius = seam[None] * join + cut[:, None] * (1 - join)
    ripple = np.random.default_rng(7).normal(0, 0.0012, radius.shape)
    ripple[[0, 1, -2, -1]] = 0
    rows = middle[:, None] + ways * (radius + ripple)[..., None]
    rest = np.stack([np.cos(turned)[None] * radius, np.sin(turned)[None] * radius,
                     np.repeat(y[:, None] * SLACK, AROUND, 1)], axis=-1)
    limb_at, ls, _ = line(shoulder, elbow, wrist, 40)
    limb = (limb_at, np.interp(ls, [0, upper - 0.05, upper, upper + 0.08, ls[-1]], [0.047, 0.043, 0.043, 0.041, 0.024]))
    points = drape(rows, rest, limb)
    # In the cuff it lies within it.
    for k in range((ALONG - 14) * AROUND, len(points)):
        centre = Vector(middle[k // AROUND])
        way = Vector(points[k]) - centre
        hit = cuff.ray_cast(centre, way.normalized(), 0.08)[3]
        if hit is not None and way.length > hit - 0.003:
            points[k] = centre + way.normalized() * (hit - 0.003)
    faces = [(j * AROUND + (i + 1) % AROUND, j * AROUND + i, (j + 1) * AROUND + i, (j + 1) * AROUND + (i + 1) % AROUND)
             for j in range(ALONG - 1) for i in range(AROUND)]
    # The elbow bends it over the width of the joint; by the seam it goes with the suit.
    fore = smooth(-0.055, 0.055, np.repeat(s, AROUND) - upper)
    near = smooth(0.10, 0.0, np.repeat(y, AROUND))
    names = [f"Bip01 {side} {n}" for n in ("Clavicle", "UpperArm")] + ["Bip01 Spine2"]
    suit = skin_as(body, [Vector(p) for p in points], names)
    shares = []
    for f, w, row in zip(fore, near, suit):
        share = {k: v * w for k, v in row.items() if v * w > 0.01}
        for name, v in ((names[1], (1 - w) * (1 - f)), (f"Bip01 {side} Forearm", (1 - w) * f)):
            if v > 0.01:
                share[name] = share.get(name, 0) + v
        shares.append({k: v / sum(share.values()) for k, v in share.items()})
    light, crest = shade(points, faces)
    look = np.zeros((len(points), 10))
    look[:, 8], look[:, 9] = light, crest
    return points, faces, shares, look, (whole, upper - SEAM)


# ---------------------------------------------------------------- on the figure

def cut_arms(rig, body):
    """Takes the avatar's arms off below the shoulder's seam; their surface as it was, for the sleeves to start from."""
    limbs = {b.name for side in "LR" for b in [rig.data.bones[f"Bip01 {side} UpperArm"]] +
             rig.data.bones[f"Bip01 {side} UpperArm"].children_recursive}
    on_limb = group_weights(body, limbs) > 0.4
    before = surface([body], lambda o, p: all(on_limb[v] for v in p.vertices))
    for side in "LR":
        shoulder = rig.data.bones[f"Bip01 {side} UpperArm"].head_local
        elbow = rig.data.bones[f"Bip01 {side} Forearm"].head_local
        axis = (elbow - shoulder).normalized()
        names = {f"Bip01 {side} UpperArm"} | {b.name for b in rig.data.bones[f"Bip01 {side} UpperArm"].children_recursive}
        arm = group_weights(body, names) > 0.4
        bm = bmesh.new()
        bm.from_mesh(body.data)
        bm.verts.ensure_lookup_table()
        geom = [f for f in bm.faces if any(arm[v.index] for v in f.verts)]
        geom += list({e for f in geom for e in f.edges}) + list({v for f in geom for v in f.verts})
        plane = shoulder + axis * (SEAM + 0.012)
        bmesh.ops.bisect_plane(bm, geom=geom, plane_co=plane, plane_no=axis)
        layer = bm.verts.layers.deform.active
        index = {body.vertex_groups[n].index for n in names if n in body.vertex_groups}
        on_arm = lambda f: sum(w for v in f.verts for g, w in v[layer].items() if g in index) > 0.4 * len(f.verts)
        gone = [f for f in bm.faces if on_arm(f) and (f.calc_center_median() - plane).dot(axis) > 0]
        bmesh.ops.delete(bm, geom=gone, context="FACES")
        bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
        bm.to_mesh(body.data)
        bm.free()
    return before


def move_fingers(rig, holds):
    """The skeleton's finger joints onto the gloves'."""
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = rig
    rig.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    for hold in holds:
        for k, name in enumerate(bones_of(hold.side)[2:]):
            bone = rig.data.edit_bones[name]
            bone.use_connect = False
            by = Vector(hold.out(hold.pose.at(k // 3, k % 3))) - bone.head
            bone.head, bone.tail = bone.head + by, bone.tail + by
    bpy.ops.object.mode_set(mode="OBJECT")


# The atlas (u from the left, v from the bottom): the left arm's half and the right's, in each the glove below and the
# sleeve above, the shoulder's end up; a strip of the piping's colour between.
SLEEVE_V, PIPING_V = (0.445, 0.995), (0.424, 0.441)


def dress(rig, body, role, holds, source):
    """The sleeves and the gloves of the seated figure: one object, its one texture `ROLE_arms_suit`."""
    hand = hand_mesh(source)
    suit = cut_arms(rig, body)
    move_fingers(rig, holds)
    points, faces, uvs, shares, looks, cuts = [], [], [], [], [], []

    def add(p, f, uv, share, look):
        base = len(shares)
        points.extend(p)
        faces.extend(tuple(i + base for i in face) for face in f)
        uvs.extend(uv)
        shares.extend(share)
        looks.extend(look)

    for column, hold in enumerate(holds):
        half = lambda u: (column + 0.01 + 0.98 * u) / 2
        p, f, uv, share, look, mouth = glove(hold, hand, rig.data.bones[f"Bip01 {hold.side} Forearm"].head_local)
        uv = [[(half(u), v / 2) for u, v in corners] for corners in uv]
        if hold.side == "L":  # the hand's mirror
            f, uv = [face[::-1] for face in f], [corners[::-1] for corners in uv]
        add(p, f, uv, share, look)
        cuff = BVHTree.FromPolygons([Vector(q) for q in p], f)
        p, f, share, look, cut = sleeve(rig, hold.side, body, suit, cuff, mouth)
        low, high = SLEEVE_V
        spot = lambda i, j: (half(i / AROUND), high - (high - low) * j / (ALONG - 1))
        add(p, f, [[spot(i + 1, j), spot(i, j), spot(i, j + 1), spot(i + 1, j + 1)]
                   for j in range(ALONG - 1) for i in range(AROUND)], share, look)
        cuts.append(cut)
        # The shoulder's seam, piped.
        bm, layer = mesh()
        ring = [Vector(q) for q in p[:AROUND]]
        tube(bm, layer, ring + ring[:2], 0.0022, (0.5, sum(PIPING_V) / 2), 6)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
        bm.verts.index_update()
        q = [np.array(v.co) for v in bm.verts]
        at = np.zeros((len(q), 10))
        at[:, 8] = 0.9
        add(q, [tuple(v.index for v in face.verts) for face in bm.faces],
            [[tuple(l[layer].uv) for l in face.loops] for face in bm.faces],
            [share[(k // 6) % AROUND] for k in range(len(q))], at)
        bm.free()
    me = bpy.data.meshes.new(f"{role}_arms")
    me.from_pydata([tuple(p) for p in points], [], faces)
    layer = me.uv_layers.new(name="UVMap")
    for polygon, corners in zip(me.polygons, uvs):
        polygon.use_smooth = True
        for loop, uv in zip(polygon.loop_indices, corners):
            layer.data[loop].uv = uv
    obj = bpy.data.objects.new(f"{role}_arms", me)
    bpy.context.collection.objects.link(obj)
    me.materials.append(None)
    A, mask = raster(obj, 0, SIZE, np.array(looks, np.float32))
    u, v = grid(SIZE, SIZE)
    # Behind the gloves their own black: a small mip takes some of it.
    out = np.where((v < PIPING_V[0])[..., None], GLOVE, ORANGE)
    for column, hold in enumerate(holds):
        x = (u * 2 - column - 0.01) / 0.98
        here = (u * 2 >= column) & (u * 2 < column + 1)
        part = here & (v < PIPING_V[0]) & mask
        g = A[part]
        out[part] = paint_glove(g[:, None, :3], g[:, None, 3:6], g[:, None, 6], g[:, None, 7], g[:, None, 8],
                                g[:, None, 9], SIDE[hold.side])[:, 0]
        part = here & (v > PIPING_V[1])
        rows = np.flatnonzero(v[:, 0] > PIPING_V[1])
        block = np.ix_(rows, np.flatnonzero(here[0]))
        whole, elbow = cuts[column]
        y = (SLEEVE_V[1] - v[block]) / (SLEEVE_V[1] - SLEEVE_V[0]) * whole
        lit = dilate(A[block], mask[block], 12)
        out[block] = paint_sleeve((x[block] - 0.5) * WIDE, y, whole, elbow, lit[..., 8], lit[..., 9])
    mask |= v > PIPING_V[0]
    me.materials[0] = material(f"{role}_arms_suit", save_jpeg(f"{role}_arms_suit", dilate(out, mask), 88))
    bind(obj, rig, shares)
    return obj

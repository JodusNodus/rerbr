"""The crowd's figures and clips from Microsoft Rocketbox (MIT), in Blender 5.2 (`scripts/crowd/build.sh` runs it).

    blender -b --factory-startup --python rb.py -- figure SPEC.json OUT.glb [--preview DIR]
    blender -b --factory-startup --python rb.py -- clips m|f OUT.glb
    blender -b --factory-startup --python rb.py -- sheet m|f CLIP[,CLIP...] OUT_PREFIX [FRAMES]

Environment: ROCKETBOX, the Rocketbox clone's `Assets` folder (avatars' FBX and colour TGA, the clips' FBX);
CROWD_WORK, the build's folder (`tex/<avatar>/` prepared by `build.sh`, `ours/` our textures).

- figure: the avatar's hipoly mesh and Biped skeleton in metres facing -y, its colour maps, our additions (a hi-vis
  vest fitted on the trunk's hull, a DSLR with a telephoto lens on the right hand) and a far LOD of every mesh
  (`*_lod`), at rest, no clip.
- clips: one avatar per sex with every clip as an action. All Rocketbox avatars and clips share one 3ds Max Biped,
  so a bone's armature-space turn copies across as it is: the clips are stored once per sex and played on any
  figure by bone name, the hips' height scaled by the figure's (`crowd_assets.rs`).
"""
import bpy, bmesh, sys, json, math, os
from mathutils import Matrix, Vector, Quaternion
from mathutils.bvhtree import BVHTree

argv = sys.argv[sys.argv.index("--") + 1:]
RB = os.environ["ROCKETBOX"]
WORK = os.environ["CROWD_WORK"]
TEX = f"{WORK}/tex"
OURS = f"{WORK}/ours"
FPS = 30
HIP_REF = {}

# The clips (stored once per sex): name -> Rocketbox animation (`xy:` the travelling set, its travel dropped;
# `ours:` our pose over a base clip).
CLIPS = [
    "idle_neutral_01", "idle_neutral_02", "idle_look_around_01", "idle_breathe_01",
    "wave_01", "cheer_01", "cheer_03", "claphands_01", "take_picture",
    "xy:walk_neutral_01", "xy:run_neutral_01", "ours:push",
]
# The avatar each sex's clips are retargeted on (any would do: the hips are rescaled per figure).
REFERENCE = {"m": "Adults/Male_Adult_04", "f": "Adults/Female_Adult_04"}


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = FPS


def import_fbx(path):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.fbx(filepath=path, use_anim=True)
    return [o for o in bpy.data.objects if o not in before]


def make_material(name, path, cut=False, rough=0.85):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Roughness"].default_value = rough
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = bpy.data.images.load(path)
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    if cut:
        # Alpha through a Round: the glTF exporter writes alphaMode MASK.
        rnd = nt.nodes.new("ShaderNodeMath")
        rnd.operation = "ROUND"
        nt.links.new(tex.outputs["Alpha"], rnd.inputs[0])
        nt.links.new(rnd.outputs[0], bsdf.inputs["Alpha"])
    return mat


def avatar(src, name, remove=()):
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
    # The import's 0.01 scale and turn applied: the rig in metres, facing -y, transforms identity.
    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    body.name = f"{name}_body"
    for i, m in enumerate(body.data.materials):
        part = m.name.split("_")[-1]
        path = next((f"{TEX}/{key}/{part}.{e}" for e in ("jpg", "png") if os.path.exists(f"{TEX}/{key}/{part}.{e}")), None)
        if path is None:
            print("NO TEXTURE", m.name)
            continue
        body.data.materials[i] = make_material(f"{name}_{part}", path, cut=(part == "opacity"))
    if remove:
        bm = bmesh.new()
        bm.from_mesh(body.data)
        idx = {i for i, m in enumerate(body.data.materials) if m and any(p in m.name for p in remove)}
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index in idx], context="FACES")
        bm.to_mesh(body.data)
        bm.free()
    return rig, body


# ---------------------------------------------------------------- clips

def bone_order(arm):
    out = []

    def walk(b):
        out.append(b.name)
        for c in b.children:
            walk(c)
    for b in arm.data.bones:
        if b.parent is None:
            walk(b)
    return out


def face_bones(arm):
    head = arm.data.bones.get("Bip01 Head")
    return {b.name for b in head.children_recursive} if head else set()


def turner(rig, target):
    """Turns a bone (in armature space, about a world axis, after what is there) and its descendants in `target`
    (armature-space rotations), but for the subtrees of the bones in `skip`."""
    def turn(bone, axis, degrees, skip=()):
        q = Quaternion(axis, math.radians(degrees))
        kept = {c.name for s in skip for c in [rig.data.bones[s]] + list(rig.data.bones[s].children_recursive)}
        for n in [bone] + [c.name for c in rig.data.bones[bone].children_recursive]:
            if n in target and n not in kept:
                target[n] = q @ target[n]
    return turn


PUSH_SECONDS = 4.8


def shove(t):
    """A shove every 1.6 s, 0..1: in over 0.3 s, held 0.2 s, eased out over 0.7 s, the third one harder."""
    k, p = divmod(t, 1.6)
    s = 1.0 if k % 3 == 2 else 0.8
    if p < 0.3:
        return s * math.sin(0.5 * math.pi * p / 0.3)
    if p < 0.5:
        return s
    if p < 1.2:
        return s * 0.5 * (1 + math.cos(math.pi * (p - 0.5) / 0.7))
    return 0.0


def push_pose(rig, target, t):
    """Our push (Rocketbox has none) over an idle's breathing: the trunk leant at the hips into the car, the left leg
    forward and bent, the right braced back on its toes, the arms out to the car at chest height, palms on it; each
    shove leans in, straightens the elbows and the back leg and moves the hips forward. About x, the figure's left
    to right: a positive turn tips a segment pointing up forward and swings a hanging one back."""
    turn = turner(rig, target)
    s = shove(t)
    X = Vector((1, 0, 0))
    thighs = ("Bip01 L Thigh", "Bip01 R Thigh")
    lean = 30 + 7 * s
    turn("Bip01 Spine", X, lean - 6, skip=thighs)
    turn("Bip01 Spine1", X, 6)
    turn("Bip01 Head", X, -lean + 4)
    turn("Bip01 L Thigh", X, -26 + 3 * s)
    turn("Bip01 L Calf", X, 38 - 6 * s)
    turn("Bip01 L Foot", X, -12 + 3 * s)
    turn("Bip01 R Thigh", X, 20 + 6 * s)
    turn("Bip01 R Calf", X, 14 - 8 * s)
    turn("Bip01 R Foot", X, -12)
    for side, k in (("L", 1), ("R", -1)):
        turn(f"Bip01 {side} UpperArm", X, -64 - lean - 6 * s)
        turn(f"Bip01 {side} Forearm", X, -28 + 22 * s)
        turn(f"Bip01 {side} Hand", X, -55)
    return Vector((0.0, 0.03 - 0.03 * s, -0.065))


def retarget(rig, clip, sex):
    """Rocketbox clip `clip` (CLIPS' notation) as an action on `rig`, named without its prefix."""
    kind, _, base = clip.rpartition(":")
    name = base
    source = "idle_breathe_01" if (kind, base) == ("ours", "push") else base
    folder = "all_animations_max_motextr_xy" if kind == "xy" else "all_animations_max_motextr_static"
    path = f"{RB}/Animations/{folder}/{sex}_{source}.max.fbx"
    if not os.path.exists(path):
        path = f"{RB}/Animations/{folder}/{'f' if sex == 'm' else 'm'}_{source}.max.fbx"
    before = set(bpy.data.actions)
    objs = import_fbx(path)
    imported = [a for a in bpy.data.actions if a not in before]
    src = next(o for o in objs if o.type == "ARMATURE")
    act = src.animation_data.action
    first, last = int(act.frame_range[0]), int(act.frame_range[1])
    length = last - first + 1
    if name == "push":
        # Three shoves over the idle (looped when shorter).
        last = first + int(PUSH_SECONDS * FPS)
    for o in objs:
        if o is not src:
            bpy.data.objects.remove(o)
    order = [n for n in bone_order(rig) if n in src.pose.bones and n not in face_bones(rig)]
    sp = {n: src.pose.bones[n] for n in order}
    rest_dst = {n: rig.data.bones[n].matrix_local for n in order}
    action = bpy.data.actions.new(name)
    action.use_fake_user = True
    rig.animation_data_create()
    rig.animation_data.action = action
    scene = bpy.context.scene
    frames = list(range(first, last + 1))
    poses = []
    for f in frames:
        scene.frame_set(first + (f - first) % length)
        # The source's Bip01 is its armature object: its motion (the hips' sway, and in the xy clips the travel)
        # is the object's; the travel is dropped.
        loc, rot, _ = src.matrix_world.decompose()
        if kind == "xy":
            loc.x, loc.y = 0.0, 0.0
        W = Matrix.Translation(loc) @ rot.to_matrix().to_4x4() @ Matrix.Diagonal(Vector((0.01, 0.01, 0.01, 1.0)))
        poses.append({n: W @ sp[n].matrix for n in order})
    # The source figure's standing hip from the first clip (an idle), for all: a run starts crouched.
    HIP_REF.setdefault(sex, poses[0]["Bip01 Pelvis"].translation.z)
    hip_ratio = rest_dst["Bip01 Pelvis"].translation.z / HIP_REF[sex]
    for k, f in enumerate(frames):
        target = {n: poses[k][n].to_3x3().normalized().to_quaternion() for n in order}
        lift = Vector()
        if name == "push":
            lift = push_pose(rig, target, (f - first) / FPS)
        for n in order:
            pb = rig.pose.bones[n]
            bone = rig.data.bones[n]
            if bone.parent is None:
                loc = poses[k][n].translation * hip_ratio + lift
                arm_m = Matrix.Translation(loc) @ target[n].to_matrix().to_4x4()
                basis = bone.matrix_local.inverted() @ arm_m
            else:
                par = bone.parent.name
                parent_rot = target.get(par, rig.data.bones[par].matrix_local.to_quaternion())
                local_rest = bone.parent.matrix_local.inverted() @ bone.matrix_local
                basis = (local_rest.to_quaternion().inverted() @ parent_rot.inverted() @ target[n]).to_matrix().to_4x4()
            pb.matrix_basis = basis
            pb.keyframe_insert("rotation_quaternion", frame=f - first + 1, group=n)
            if bone.parent is None:
                pb.keyframe_insert("location", frame=f - first + 1, group=n)
    rig.animation_data.action = None
    for pb in rig.pose.bones:
        pb.matrix_basis = Matrix()
    bpy.data.objects.remove(src)
    for a in imported:
        bpy.data.actions.remove(a)
    return action


# ---------------------------------------------------------------- our additions

def weights(obj, names):
    groups = {g.index: g.name for g in obj.vertex_groups}
    return [sum(g.weight for g in v.groups if groups.get(g.group, "") in names) for v in obj.data.vertices]


TRUNK = {"Bip01 Pelvis", "Bip01 Spine", "Bip01 Spine1", "Bip01 Spine2", "Bip01 Spine3", "Bip01 Neck",
         "Bip01 L Clavicle", "Bip01 R Clavicle"}
LIMBS = {"Bip01 L UpperArm", "Bip01 R UpperArm", "Bip01 L Thigh", "Bip01 R Thigh", "Bip01 L Forearm",
         "Bip01 R Forearm", "Bip01 L Hand", "Bip01 R Hand", "Bip01 Head"}


def hull_tree(points):
    hb = bmesh.new()
    for p in points:
        hb.verts.new(p)
    out = bmesh.ops.convex_hull(hb, input=list(hb.verts))
    loose = {g for g in out["geom_interior"] + out["geom_unused"] if isinstance(g, bmesh.types.BMVert)}
    bmesh.ops.delete(hb, geom=list(loose), context="VERTS")
    hb.normal_update()
    return BVHTree.FromBMesh(hb), hb


def vest(rig, body, spec):
    """A hi-vis vest (ours): the body's trunk faces laid on the convex hull of the trunk (bridging lapels, an open
    cardigan and the hollow under the bust as cloth does) 7 mm out and smoothed, with a straight hem, a V neck and
    smooth armholes; skinned as the body under it, textured with our vest image (u around the trunk)."""
    kind = spec["vest"]
    bones = rig.data.bones
    neck = bones["Bip01 Neck"].head_local.z
    pelvis = bones["Bip01 Pelvis"].head_local.z
    top = neck + 0.01
    bottom = pelvis - spec.get("vest_drop", 0.08)
    me = body.data
    keep_mats = {i for i, m in enumerate(me.materials) if m and not m.name.endswith(("opacity", "head"))}
    t = weights(body, TRUNK)
    l = weights(body, LIMBS)
    arms = weights(body, LIMBS - {"Bip01 Head"})
    # The hull: trunk vertices from below the hem to the neck.
    pts = [v.co.copy() for v in me.vertices if bottom - 0.2 < v.co.z < neck + 0.01 and t[v.index] > 0.5 and l[v.index] < 0.3]
    tree, hull = hull_tree(pts)
    cy = sum(p.y for p in pts) / len(pts)
    cx = 0.0

    def keep(co, li):
        if not (bottom < co.z < top) or li > 0.45:
            return False
        # The V neck at the front (the figure faces -y).
        if co.y < cy and co.z > top - 0.10 + abs(co.x - cx) * 1.3:
            return False
        return True

    dup = body.copy()
    dup.data = me.copy()
    dup.name = f"{spec['name']}_vest"
    bpy.context.collection.objects.link(dup)
    bm = bmesh.new()
    bm.from_mesh(dup.data)
    bm.verts.ensure_lookup_table()
    ok = [keep(v.co, arms[v.index]) for v in bm.verts]
    drop = [f for f in bm.faces if f.material_index not in keep_mats or not all(ok[v.index] for v in f.verts)]
    bmesh.ops.delete(bm, geom=drop, context="FACES")
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    # Small islands (a pocket flap, a belt loop) off.
    bm.verts.ensure_lookup_table()
    seen, islands = set(), []
    for v in bm.verts:
        if v in seen:
            continue
        stack, island = [v], []
        seen.add(v)
        while stack:
            u = stack.pop()
            island.append(u)
            for e in u.link_edges:
                w = e.other_vert(u)
                if w not in seen:
                    seen.add(w)
                    stack.append(w)
        islands.append(island)
    largest = max(len(i) for i in islands)
    bmesh.ops.delete(bm, geom=[v for i in islands if len(i) < largest * 0.2 for v in i], context="VERTS")
    # Holes (a lapel's faces left out) filled: every boundary loop but the four longest (hem, neck, armholes).
    loops, seen = [], set()
    for e in [e for e in bm.edges if e.is_boundary]:
        if e in seen:
            continue
        loop, stack = [], [e]
        seen.add(e)
        while stack:
            x = stack.pop()
            loop.append(x)
            for v in x.verts:
                for y in v.link_edges:
                    if y.is_boundary and y not in seen:
                        seen.add(y)
                        stack.append(y)
        loops.append(loop)
    loops.sort(key=lambda lp: -sum(x.calc_length() for x in lp))
    holes = [x for lp in loops[4:] for x in lp]
    if holes:
        bmesh.ops.holes_fill(bm, edges=holes, sides=0)
        bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4])
    off = spec.get("vest_offset", 0.007)

    def onto_hull():
        for v in bm.verts:
            loc, n, _, _ = tree.find_nearest(v.co)
            if loc is None:
                continue
            if (v.co - loc).dot(n) < off:
                v.co = loc + n * off

    onto_hull()
    for _ in range(4):
        bmesh.ops.smooth_vert(bm, verts=list(bm.verts), factor=0.6, use_axis_x=True, use_axis_y=True, use_axis_z=True)
        onto_hull()
    # Smooth outlines: the armholes and the neck along themselves, the hem straight.
    for _ in range(6):
        edge = [v for v in bm.verts if v.is_boundary and v.co.z > bottom + 0.05]
        bmesh.ops.smooth_vert(bm, verts=edge, factor=0.5, use_axis_x=True, use_axis_y=True, use_axis_z=True)
    for v in bm.verts:
        if v.is_boundary and v.co.z < bottom + 0.05:
            v.co.z = bottom
    onto_hull()
    hull.free()
    bm.normal_update()
    # UV: u around the trunk (front at 0.25, back at 0.75), v up the height.
    uvl = bm.loops.layers.uv.active or bm.loops.layers.uv.new()
    for f in bm.faces:
        us = []
        for loop in f.loops:
            x, y, z = loop.vert.co
            a = math.atan2(x - cx, -(y - cy))
            us.append((0.25 + a / (2 * math.pi)) % 1.0)
        if max(us) - min(us) > 0.5:
            us = [u + 1.0 if u < 0.5 else u for u in us]
        for loop, u in zip(f.loops, us):
            loop[uvl].uv = (u, (loop.vert.co.z - bottom) / (top - bottom))
    bm.to_mesh(dup.data)
    bm.free()
    dup.data.materials.clear()
    dup.data.materials.append(make_material(f"{spec['name']}_vest", f"{OURS}/vest_{kind}.jpg", rough=0.6))
    return dup


def palette_uv(bm, cell):
    """Every face of `bm` to the middle of palette cell `cell` (8 by 8 cells, 0 top left)."""
    uvl = bm.loops.layers.uv.active or bm.loops.layers.uv.new()
    u, v = (cell % 8 + 0.5) / 8, 1 - (cell // 8 + 0.5) / 8
    for f in bm.faces:
        for loop in f.loops:
            loop[uvl].uv = (u, v)


def part(make, cell, bevel=0.0):
    """A camera part: made by `make` (a bpy.ops primitive), its corners rounded by `bevel`, coloured by palette
    `cell`."""
    make()
    o = bpy.context.object
    bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
    if bevel:
        m = o.modifiers.new("b", "BEVEL")
        m.width, m.segments = bevel, 2
        bpy.ops.object.modifier_apply(modifier="b")
    bm = bmesh.new()
    bm.from_mesh(o.data)
    palette_uv(bm, cell)
    bm.to_mesh(o.data)
    bm.free()
    return o


# Palette cells of `ours/camera.png` (made by build.sh).
BLACK, RUBBER, WHITE, RED, GLASS, GREY = 0, 1, 2, 3, 4, 5


def camera_prop(rig, spec, picture_action):
    """A DSLR with a white telephoto lens (ours): body with grip and prism, the lens in four steps with a focus ring
    and a red ring, a hood, and a dark front glass; skinned to the right hand where `take_picture` holds it at the eye."""
    parts = []
    R = math.pi / 2

    def box(s, at, cell, bevel=0.006):
        parts.append(part(lambda: (bpy.ops.mesh.primitive_cube_add(size=1, location=at), setattr(bpy.context.object, "scale", s)), cell, bevel))

    def cyl(r, d, y, cell, verts=24, r2=None):
        def make():
            if r2 is None:
                bpy.ops.mesh.primitive_cylinder_add(vertices=verts, radius=r, depth=d, location=(0, y, -0.004), rotation=(R, 0, 0))
            else:
                bpy.ops.mesh.primitive_cone_add(vertices=verts, radius1=r2, radius2=r, depth=d, location=(0, y, -0.004), rotation=(R, 0, 0))
        parts.append(part(make, cell))
    # Camera frame: x right, -y forward (the lens), z up; the body's centre at the origin.
    box((0.145, 0.08, 0.10), (0, 0, 0), BLACK)
    box((0.042, 0.09, 0.105), (0.058, -0.008, -0.004), RUBBER)          # grip
    box((0.062, 0.062, 0.034), (0, 0.002, 0.064), BLACK, 0.01)          # prism
    box((0.03, 0.02, 0.012), (-0.045, 0.0, 0.056), BLACK, 0.003)        # dial
    cyl(0.034, 0.05, -0.065, BLACK)                                     # mount
    cyl(0.038, 0.09, -0.135, WHITE, r2=0.036)                           # lens, back
    cyl(0.04, 0.035, -0.195, RUBBER)                                    # focus ring
    cyl(0.041, 0.008, -0.217, RED)
    cyl(0.044, 0.09, -0.262, WHITE, r2=0.041)                           # lens, front
    cyl(0.052, 0.07, -0.34, BLACK, r2=0.046)                            # hood
    cyl(0.04, 0.004, -0.305, GLASS)                                     # front glass
    box((0.02, 0.05, 0.04), (0, -0.16, -0.05), WHITE, 0.004)            # tripod collar foot
    bpy.ops.object.select_all(action="DESELECT")
    for o in parts:
        o.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    bpy.ops.object.join()
    cam = bpy.context.object
    cam.name = f"{spec['name']}_camera"
    bpy.ops.object.transform_apply(location=True)
    bpy.ops.object.shade_smooth()
    cam.data.materials.append(make_material(f"{spec['name']}_camera", f"{OURS}/camera.png", rough=0.4))
    # Where: in front of the face at the clip's frame when the camera is up, between the hands.
    hand = rig.pose.bones["Bip01 R Hand"]
    rig.animation_data.action = picture_action
    bpy.context.scene.frame_set(spec.get("camera_frame", 60))
    hw = rig.matrix_world @ hand.matrix
    hd = rig.matrix_world @ rig.pose.bones["Bip01 Head"].matrix
    lh = rig.matrix_world @ rig.pose.bones["Bip01 L Hand"].matrix
    eye = hd.translation
    mid = (hw.translation + lh.translation) / 2
    fwd = mid - eye
    fwd.z = 0
    fwd.normalize()
    right = fwd.cross(Vector((0, 0, 1))).normalized()
    rot = Matrix((right, -fwd, Vector((0, 0, 1)))).transposed().to_4x4()
    # The body's back at the right hand, the lens out past the left.
    place = Matrix.Translation(hw.translation + fwd * 0.01 - right * 0.05 + Vector((0, 0, 0.03))) @ rot
    rest_hand = rig.matrix_world @ rig.data.bones["Bip01 R Hand"].matrix_local
    cam.matrix_world = rest_hand @ hw.inverted() @ place
    rig.animation_data.action = None
    for pb in rig.pose.bones:
        pb.matrix_basis = Matrix()
    bpy.ops.object.select_all(action="DESELECT")
    cam.select_set(True)
    bpy.context.view_layer.objects.active = cam
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    vg = cam.vertex_groups.new(name="Bip01 R Hand")
    vg.add(range(len(cam.data.vertices)), 1.0, "REPLACE")
    cam.parent = rig
    cam.modifiers.new("Armature", "ARMATURE").object = rig
    return cam


def far_lod(obj, ratio):
    """A decimated copy of `obj` named `<name>_lod`, its skin kept."""
    dup = obj.copy()
    dup.data = obj.data.copy()
    dup.name = f"{obj.name}_lod"
    bpy.context.collection.objects.link(dup)
    dup.modifiers.clear()
    m = dup.modifiers.new("d", "DECIMATE")
    m.ratio = ratio
    m.use_collapse_triangulate = True
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = dup
    dup.select_set(True)
    bpy.ops.object.modifier_apply(modifier="d")
    dup.modifiers.new("Armature", "ARMATURE").object = obj.find_armature() or obj.parent
    return dup


# ---------------------------------------------------------------- export, preview

def tris(o):
    o.data.calc_loop_triangles()
    return len(o.data.loop_triangles)


def export(path, animations):
    bpy.ops.object.select_all(action="DESELECT")
    bpy.ops.export_scene.gltf(
        filepath=path, export_format="GLB", use_selection=False, export_animations=animations,
        export_animation_mode="ACTIONS", export_skins=True, export_morph=False, export_apply=False,
        export_image_format="AUTO", export_yup=True, export_force_sampling=True,
        export_optimize_animation_size=False, export_def_bones=True, export_extras=False)


def preview(out_dir, name, rig, action, frames):
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 400, 640
    if scene.world is None:
        world = bpy.data.worlds.new("w")
        scene.world = world
        world.use_nodes = True
        world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.55, 0.6, 0.65, 1)
        bpy.ops.object.light_add(type="SUN", rotation=(0.8, 0.2, 0.6))
        bpy.context.object.data.energy = 3.5
        bpy.ops.object.camera_add(location=(1.7, -3.4, 1.15), rotation=(math.radians(87), 0, math.radians(27)))
        bpy.context.object.data.lens = 50
        scene.camera = bpy.context.object
    rig.animation_data_create()
    rig.animation_data.action = action
    end = int(action.frame_range[1]) if action else 1
    for k in range(frames):
        scene.frame_set(1 + k * (end - 1) // max(1, frames - 1))
        scene.render.filepath = os.path.join(out_dir, f"{name}_{k:02d}.png")
        bpy.ops.render.render(write_still=True)
    rig.animation_data.action = None


def figure(spec, out):
    clear()
    name = spec["name"]
    rig, body = avatar(spec["src"], name, spec.get("remove", []))
    extra = []
    if spec.get("vest"):
        extra.append(vest(rig, body, spec))
    if spec.get("camera"):
        picture = retarget(rig, "take_picture", spec["sex"])
        extra.append(camera_prop(rig, spec, picture))
        bpy.data.actions.remove(picture)
    lods = [far_lod(body, 0.2)] + [far_lod(o, 0.35) for o in extra if o.name.endswith("_vest")]
    for o in bpy.data.objects:
        if o.type == "MESH":
            print("TRIS", o.name, tris(o))
    export(out, False)
    prev = next((argv[i + 1] for i, a in enumerate(argv) if a == "--preview"), None)
    if prev:
        for o in lods:
            o.hide_render = True
        preview(prev, name, rig, None, 1)
        # A close look at the head and the trunk.
        head = (rig.matrix_world @ rig.data.bones["Bip01 Head"].head_local)
        cam = bpy.context.scene.camera
        cam.location = head + Vector((0.45, -0.95, 0.0))
        cam.data.lens = 70
        preview(prev, f"{name}_close", rig, None, 1)


def clips(sex, out):
    clear()
    rig, body = avatar(REFERENCE[sex], f"clips_{sex}")
    for clip in CLIPS:
        retarget(rig, clip, sex)
    export(out, True)


def sheet(sex, names, prefix, frames):
    clear()
    rig, body = avatar(REFERENCE[sex], f"sheet_{sex}")
    for n in names:
        clip = next((c for c in CLIPS if c.rpartition(":")[2] == n), n)
        action = retarget(rig, clip, sex)
        preview(os.path.dirname(prefix), f"{os.path.basename(prefix)}_{n}", rig, action, frames)
        cam = bpy.context.scene.camera
        keep = (cam.location.copy(), cam.rotation_euler.copy())
        cam.location, cam.rotation_euler = (3.6, -0.2, 1.0), (math.radians(87), 0, math.radians(90))
        preview(os.path.dirname(prefix), f"{os.path.basename(prefix)}_{n}_side", rig, action, frames)
        cam.location, cam.rotation_euler = keep


mode = argv[0]
if mode == "figure":
    figure(json.loads(argv[1]) if argv[1].startswith("{") else json.load(open(argv[1])), argv[2])
elif mode == "clips":
    clips(argv[1], argv[2])
elif mode == "sheet":
    sheet(argv[1], argv[2].split(","), argv[3], int(argv[4]) if len(argv) > 4 else 6)

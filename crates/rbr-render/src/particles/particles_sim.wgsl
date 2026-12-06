// The particles' motion, billboards and order on the GPU (`particles/compute.rs`; after Thomas, "Compute-Based GPU
// Particle Systems", GDC 2014: births written into slots, the slots moved, the drawn ones sorted back to front by a
// bitonic sort and drawn indirectly). The CPU makes every birth (`particles/sim.rs`); this moves them as the CPU did
// and builds the camera-facing quads.

struct Particle {
    position: vec3<f32>,
    age: f32,
    velocity: vec3<f32>,
    // 0: a dead slot.
    life: f32,
    scale: f32,
    floor: f32,
    pool: u32,
    pad: u32,
};

// `sim::Birth`: sorted by slot, then step.
struct Birth {
    position: vec3<f32>,
    life: f32,
    velocity: vec3<f32>,
    scale: f32,
    floor: f32,
    pool: u32,
    slot: u32,
    step: u32,
};

// `sim::PoolGpu`.
struct Pool {
    colors: array<vec4<f32>, 3>,
    sizes: vec4<f32>,
    sizes_end: vec4<f32>,
    motion: vec4<f32>,
    behaviour: vec4<f32>,
    draw: vec4<f32>,
    limits: vec4<f32>,
};

// `sim::Step`.
struct Step {
    wind: vec4<f32>,
    first_slot: u32,
    slot_count: u32,
    pad0: u32,
    pad1: u32,
};

// The camera the billboards face (stage space); the slots: all, and the sort's power of two; the queued steps and
// births.
struct View {
    eye: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    capacity: u32,
    padded: u32,
    steps: u32,
    births: u32,
};

// `sim::Billboard`: centre and layer, axis u and kind, axis v, colour.
struct Billboard {
    centre: vec4<f32>,
    axis_u: vec4<f32>,
    axis_v: vec4<f32>,
    color: vec4<f32>,
};

// The indirect draw's arguments: 4 vertices, the drawn quads.
struct Args {
    vertex_count: u32,
    instance_count: atomic<u32>,
    first_vertex: u32,
    first_instance: u32,
};

// One stage of the sort: its sequence length and its compare distance.
struct Sort {
    k: u32,
    j: u32,
    pad0: u32,
    pad1: u32,
};

@group(0) @binding(0) var<storage, read> steps: array<Step>;
@group(0) @binding(1) var<storage, read_write> particles: array<Particle>;
@group(0) @binding(2) var<storage, read> births: array<Birth>;
@group(0) @binding(3) var<storage, read> pools: array<Pool>;
@group(0) @binding(4) var<uniform> view: View;
@group(0) @binding(5) var<storage, read_write> billboards: array<Billboard>;
@group(0) @binding(6) var<storage, read_write> keys: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read_write> args: Args;
@group(0) @binding(8) var<uniform> stage: Sort;

const GROUP: u32 = 64u;
// A particle this far below its floor dies (`sim.rs` before, ours).
const FLOOR_MARGIN: f32 = 0.05;
// Particles closer to the eye than this fade out, over the next metre (ours).
const NEAR_FADE: f32 = 0.3;
// Sorted last: no quad.
const NONE: u32 = 0xffffffffu;

// The first birth into slot `slot` or a later one.
fn first_birth(slot: u32) -> u32 {
    var lo = 0u;
    var hi = view.births;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        if (births[mid].slot < slot) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

// Each slot through the queued steps: before each, its birth there (if any); then `dt` seconds of the step when it
// covers the slot: drag and the pool's acceleration, the wind's pull, landing or dying at the floor, dying of age.
@compute @workgroup_size(64)
fn simulate(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= view.capacity) {
        return;
    }
    var p = particles[i];
    var b = first_birth(i);
    var changed = false;
    for (var k = 0u; k < view.steps; k++) {
        if (b < view.births && births[b].slot == i && births[b].step == k) {
            let n = births[b];
            p = Particle(n.position, 0.0, n.velocity, n.life, n.scale, n.floor, n.pool, 0u);
            b++;
            changed = true;
        }
        let s = steps[k];
        if (p.life <= 0.0 || i < s.first_slot || i - s.first_slot >= s.slot_count) {
            continue;
        }
        let pool = pools[p.pool];
        let dt = s.wind.w;
        p.age += dt;
        p.velocity = (p.velocity + pool.motion.xyz * dt) * exp(-pool.motion.w * dt);
        if (pool.behaviour.x != 0.0) {
            p.velocity += (s.wind.xyz - p.velocity) * (1.0 - exp(-pool.behaviour.x * dt));
        }
        p.position += p.velocity * dt;
        if (pool.behaviour.y > 0.5 && p.position.z < p.floor) {
            p.position.z = p.floor;
            p.velocity = vec3<f32>(0.0);
        }
        if (!(p.age < p.life && p.position.z > p.floor - FLOOR_MARGIN)) {
            p.life = 0.0;
        }
        changed = true;
    }
    if (changed) {
        particles[i] = p;
    }
}

// The keys around `t` of a start, intermediate (at `at`) and end key: from, to and the fraction between them. An
// intermediate at 0 is not a key (start to end).
fn three_keys(at: f32, t_in: f32) -> vec3<f32> {
    let t = clamp(t_in, 0.0, 1.0);
    if (at <= 0.0 || at >= 1.0) {
        return vec3<f32>(0.0, 2.0, t);
    }
    if (t < at) {
        return vec3<f32>(0.0, 1.0, t / at);
    }
    return vec3<f32>(1.0, 2.0, (t - at) / (1.0 - at));
}

fn normalize_or_zero(v: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    return select(vec3<f32>(0.0), v / l, l > 0.0);
}

// Each slot's billboard and sort key: its distance from the eye, far first, then its slot; `NONE` when not drawn.
@compute @workgroup_size(64)
fn build(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= view.padded) {
        return;
    }
    keys[i] = vec2<u32>(NONE, i);
    if (i >= view.capacity) {
        return;
    }
    let p = particles[i];
    if (p.life <= 0.0) {
        return;
    }
    let pool = pools[p.pool];
    if (pool.draw.x < 0.0) {
        return;
    }
    let t = p.age / p.life;
    let c = three_keys(pool.sizes_end.z, t);
    let c_from = pools[p.pool].colors[u32(c.x)];
    var color = c_from + (pools[p.pool].colors[u32(c.y)] - c_from) * c.z;
    if (pool.draw.z != 1.0) {
        color.a = min(color.a * pool.draw.z, 1.0);
    }
    color = vec4<f32>(color.rgb * pool.draw.w, color.a);
    let centre = p.position.xzy;
    let distance = length(centre - view.eye.xyz);
    let most = select(3.4e38, distance * pool.limits.y, pool.limits.y > 0.0);
    let s = three_keys(pool.sizes_end.w, t);
    var sizes = array<vec2<f32>, 3>(pool.sizes.xy, pool.sizes.zw, pool.sizes_end.xy);
    let s_from = sizes[u32(s.x)];
    let size = max(min((s_from + (sizes[u32(s.y)] - s_from) * s.z) * p.scale, vec2<f32>(most)), vec2<f32>(pool.limits.x));
    color.a *= clamp((distance - NEAR_FADE) / 1.0, 0.0, 1.0);
    if (pool.limits.w > pool.limits.z) {
        color.a *= 1.0 - clamp((distance - pool.limits.z) / (pool.limits.w - pool.limits.z), 0.0, 1.0);
    }
    if (color.a <= 0.002 || size.x <= 0.0 || size.y <= 0.0) {
        return;
    }
    let velocity = p.velocity.xzy;
    let trail = pool.behaviour.z;
    var b: Billboard;
    if (trail > 0.0 && length(velocity) > 0.1) {
        // A streak along the motion, `trail` seconds long, facing the eye.
        let along = velocity * trail * 0.5;
        let side = normalize_or_zero(cross(along, centre - view.eye.xyz)) * size.x * 0.5;
        b.centre = vec4<f32>(centre - along, pool.draw.x);
        b.axis_u = vec4<f32>(side, pool.draw.y);
        b.axis_v = vec4<f32>(normalize_or_zero(along) * (length(along) + size.y * 0.5), 0.0);
    } else {
        let lift = view.up.xyz * size.y * (pool.behaviour.w - 0.5);
        b.centre = vec4<f32>(centre + lift, pool.draw.x);
        b.axis_u = vec4<f32>(view.right.xyz * size.x * 0.5, pool.draw.y);
        b.axis_v = vec4<f32>(view.up.xyz * size.y * 0.5, 0.0);
    }
    b.color = color;
    billboards[i] = b;
    // Far first: a larger distance's bits are a larger number, inverted to sort ascending.
    keys[i] = vec2<u32>(~bitcast<u32>(distance), i);
    atomicAdd(&args.instance_count, 1u);
}

// The bitonic sort of `keys` (ascending by key, then slot): blocks of `BLOCK` sorted in workgroup memory, then for
// each longer sequence `k` its compare distances `j` of a block or more over the buffer (`sort_far`) and the shorter
// ones in workgroup memory (`sort_near`).
const BLOCK: u32 = 512u;
var<workgroup> shared_keys: array<vec2<u32>, 512>;

fn before(a: vec2<u32>, b: vec2<u32>) -> bool {
    return a.x < b.x || (a.x == b.x && a.y < b.y);
}

// The lower index of the `t`th pair at distance `j`.
fn pair_low(t: u32, j: u32) -> u32 {
    return (t / j) * 2u * j + t % j;
}

fn order_block(base: u32, t: u32, k: u32, j: u32) {
    let low = pair_low(t, j);
    let a = shared_keys[low];
    let b = shared_keys[low + j];
    let ascending = ((base + low) & k) == 0u;
    if (before(b, a) == ascending) {
        shared_keys[low] = b;
        shared_keys[low + j] = a;
    }
}

@compute @workgroup_size(256)
fn sort_block(@builtin(local_invocation_id) local: vec3<u32>, @builtin(workgroup_id) group: vec3<u32>) {
    let base = group.x * BLOCK;
    let t = local.x;
    shared_keys[t] = keys[base + t];
    shared_keys[t + 256u] = keys[base + t + 256u];
    for (var k = 2u; k <= BLOCK; k <<= 1u) {
        for (var j = k >> 1u; j > 0u; j >>= 1u) {
            workgroupBarrier();
            order_block(base, t, k, j);
        }
    }
    workgroupBarrier();
    keys[base + t] = shared_keys[t];
    keys[base + t + 256u] = shared_keys[t + 256u];
}

@compute @workgroup_size(256)
fn sort_near(@builtin(local_invocation_id) local: vec3<u32>, @builtin(workgroup_id) group: vec3<u32>) {
    let base = group.x * BLOCK;
    let t = local.x;
    shared_keys[t] = keys[base + t];
    shared_keys[t + 256u] = keys[base + t + 256u];
    for (var j = BLOCK >> 1u; j > 0u; j >>= 1u) {
        workgroupBarrier();
        order_block(base, t, stage.k, j);
    }
    workgroupBarrier();
    keys[base + t] = shared_keys[t];
    keys[base + t + 256u] = shared_keys[t + 256u];
}

@compute @workgroup_size(256)
fn sort_far(@builtin(global_invocation_id) id: vec3<u32>) {
    let low = pair_low(id.x, stage.j);
    if (low + stage.j >= view.padded) {
        return;
    }
    let a = keys[low];
    let b = keys[low + stage.j];
    let ascending = (low & stage.k) == 0u;
    if (before(b, a) == ascending) {
        keys[low] = b;
        keys[low + stage.j] = a;
    }
}

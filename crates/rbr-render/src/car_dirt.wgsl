// The body's dirt by the car's shape (ours; `crate::dirt`), in place of a map painted for each car: what the wheels
// throw and the road's dust reach first is dirty first, and as the level rises it spreads from there. It lies about the
// wheels' places (`frame.car_wheels`), so it fits any car.

// How far aft of an axle (metres) its wheels' spray lands on the flank, from all to none.
const SPRAY_AFT: vec2<f32> = vec2<f32>(0.5, 1.7);
// The heights over the ground (metres) between which the flank's dirt, the spray's behind a wheel, and the tail's, which
// the car's wake draws up, go from all to none.
const FLANK_HIGH: vec2<f32> = vec2<f32>(0.1, 1.0);
const SPRAY_HIGH: vec2<f32> = vec2<f32>(0.3, 1.25);
const TAIL_HIGH: vec2<f32> = vec2<f32>(0.5, 1.6);
// The arch's lip, in tyre radii from the hub, all to none.
const ARCH: vec2<f32> = vec2<f32>(1.15, 1.7);
// How exposed the flank, the tail, the nose, and the faces turned up are at the most: the bonnet and roof only take
// settled dust, the boot lid more of it from the wake.
const FLANK: f32 = 0.75;
const TAIL: f32 = 0.8;
const NOSE: f32 = 0.5;
const TOP: f32 = 0.2;
const TOP_AFT: f32 = 0.4;
// How wide the dirt's edge is and how far the noise moves it, for dust, mud and snow; and the most each covers.
const SOIL_EDGE: vec3<f32> = vec3<f32>(0.9, 0.45, 0.35);
const SOIL_NOISE: vec3<f32> = vec3<f32>(0.35, 0.9, 0.7);
const SOIL_MOST: vec3<f32> = vec3<f32>(0.75, 0.92, 0.95);
// The share of it left where the coat is thin, for each.
const SOIL_THIN: vec3<f32> = vec3<f32>(0.65, 0.45, 0.3);
// The eye's distance (metres) over which the fine spots fade to their mean.
const SOIL_FINE: vec2<f32> = vec2<f32>(8.0, 22.0);

// How readily the dirt reaches the car at `p` with the normal `n` (model space, at rest), 0 to 1.
fn dirt_exposure(p: vec3<f32>, n: vec3<f32>) -> f32 {
    let wheels = frame.car_wheels;
    let radius = frame.car_soil.x;
    let height = p.y - (wheels.w - radius);
    // Which way the face looks: out of the car's side, aft, ahead, up and down.
    let side = smoothstep(0.1, 0.6, n.x * sign(p.x));
    let aft = smoothstep(0.1, 0.6, n.z) * smoothstep(wheels.y - 0.3, wheels.y + 0.3, p.z);
    let ahead = smoothstep(0.3, 0.8, -n.z) * (1.0 - smoothstep(wheels.x - 0.3, wheels.x + 0.3, p.z));
    let up = smoothstep(0.35, 0.85, n.y);
    let down = smoothstep(0.2, 0.7, -n.y) * (1.0 - smoothstep(0.35, 0.7, height));
    // Behind each axle, and about each arch.
    let behind = vec2<f32>(p.z) - wheels.xy;
    let spray = smoothstep(vec2<f32>(0.0), vec2<f32>(0.3), behind)
        * (1.0 - smoothstep(vec2<f32>(SPRAY_AFT.x), vec2<f32>(SPRAY_AFT.y), behind));
    let hub = sqrt(behind * behind + (p.y - wheels.w) * (p.y - wheels.w)) / radius;
    let outside = smoothstep(wheels.z - 0.35, wheels.z - 0.1, abs(p.x));
    let arch = (1.0 - smoothstep(ARCH.x, ARCH.y, min(hub.x, hub.y))) * outside;
    let sprayed = max(spray.x, spray.y) * (1.0 - smoothstep(SPRAY_HIGH.x, SPRAY_HIGH.y, height)) * outside;
    let flank = side * max(FLANK * (1.0 - smoothstep(FLANK_HIGH.x, FLANK_HIGH.y, height)), sprayed);
    let tail = aft * TAIL * (1.0 - smoothstep(TAIL_HIGH.x, TAIL_HIGH.y, height));
    let nose = ahead * NOSE * (1.0 - smoothstep(0.2, 1.0, height));
    let top = up * mix(TOP, TOP_AFT, smoothstep(wheels.y - 0.4, wheels.y + 0.4, p.z));
    return max(max(max(flank, tail), max(nose, top)), max(down, arch * (1.0 - 0.6 * up)));
}

// How much of the paint the dirt covers at `v`, whose `bounce_sun` and `bounce_sky` are its place and normal on the car
// (`vertex`), seen from its `front`.
fn body_dirt(v: VertexOut, front: bool) -> f32 {
    let level = frame.car_soil.z;
    if (level <= 0.0 || frame.car_soil.x <= 0.0) {
        return 0.0;
    }
    let p = v.bounce_sun;
    let n = normalize(v.bounce_sky) * select(-1.0, 1.0, front);
    let reach = dirt_exposure(p, n);
    // Dust, mud and snow: by the stage's wetness and the snow's share.
    let snow = frame.car_soil.y;
    let wet = clamp(frame.wetness.x, 0.0, 1.0);
    let kind = vec3<f32>((1.0 - wet) * (1.0 - snow), wet * (1.0 - snow), snow);
    let edge = dot(kind, SOIL_EDGE);
    let rough = dot(kind, SOIL_NOISE);
    // Clouds of a hand's width, and spots, on the flanks drawn out along the car as the wind lays them.
    let near = 1.0 - smoothstep(SOIL_FINE.x, SOIL_FINE.y, distance(v.world, frame.eye.xyz));
    let clouds = value_noise(p * 5.0);
    var spots = 0.5;
    if (near > 0.0) {
        let q = p * vec3<f32>(1.0, 1.0, mix(1.0, 0.45, abs(n.x)));
        spots = mix(0.5, 0.6 * value_noise(q * 38.0) + 0.4 * value_noise(q * 110.0 + 7.0), near);
    }
    let noise = 0.5 * clouds + 0.5 * spots - 0.5;
    // The dirt's front moves up the exposure with the level.
    let covered = smoothstep(0.0, 1.0, (reach + level - 1.0 + rough * noise * smoothstep(0.0, 0.3, reach)) / edge);
    let thick = smoothstep(0.3, 0.7, 0.4 * clouds + 0.6 * spots);
    return covered * dot(kind, SOIL_MOST) * mix(dot(kind, SOIL_THIN), 1.0, thick);
}

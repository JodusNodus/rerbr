//! The car's lamps' first bounce off the ground (ours; `lamp_ground` in `night.wgsl`): where the lit road lights what
//! stands about it, a few virtual Lambertian patches on the ground stand in for the lit area, worked out once a frame
//! on the CPU from the lamps and passed in `Frame::bounce`.
//!
//! Each patch holds the light a band of the ground takes from the lamps (`beam` and `signal` of `lamps.wgsl`, here
//! integrated over the directions that meet the ground) times the ground's albedo [`ALBEDO`]; the shader gives a face
//! `flux cosα cosβ / (π d² + area)` of it (a disc's form factor: bounded by the patch's own exitance near it).
//! Four patches stand for the headlights, in bands of distance ahead of the lamp ([`BANDS`]), one for the rear lamps.
//!
//! Energy check (the tests below): two dipped lamps (20000 cd) 0.7 m up light the road at the hot spot's middle, 35 m
//! out, with 0.66 lux; a white vertical face 2 m beside that spot, a metre up and turned to the car, takes 0.044 lux of
//! the patches (0.053 from the ground summed cell by cell), 0.09 lux on main beam (0.13), against 0.1 to 0.3 lux of
//! moonlight. The rear lamps' 100 cd give a rear bumper 0.004 lux of red (0.009 from the road behind).

use crate::renderer::LampUniform;
use glam::Vec3;
use std::cell::RefCell;
use std::sync::OnceLock;

/// The ground's albedo: the notes' surveyed road and dirt range (`notes/renderer.md` "Time of day and night").
pub(crate) const ALBEDO: f32 = 0.15;
/// What a wet road keeps of its albedo (`WET_DARKEN` in `shader.wgsl`).
const WET_DARKEN: f32 = 0.7;
/// The headlights' patches, then the rear lamps' one.
pub(crate) const HEAD: usize = 4;
pub(crate) const PATCHES: usize = HEAD + 1;
/// `Frame::bounce`: per patch its position and area (`w` 0: none), then its flux colour; last, the ground's normal and in
/// `w` 1 when any patch is lit.
pub(crate) type Uniform = [[f32; 4]; 2 * PATCHES + 1];

/// The headlights' bands, metres ahead of the lamp's foot on the ground: the road under the bumper to the hot spot's
/// near end, the hot spot's near and far halves, and what the main beam throws past it.
const BANDS: [f32; HEAD] = [10.0, 22.0, 45.0, f32::INFINITY];
/// The ground the lamps' light is worked out to, metres ahead of the lamp (the main beam's reach is about 130).
const REACH: f32 = 160.0;
/// The same for the rear lamps, whose light spreads wide (the patch would sit far out in a tail of weak light).
const REAR_REACH: f32 = 25.0;
/// The nearest ground it counts, metres.
const NEAR: f32 = 1.2;
/// The ground's steps ahead in the throw: geometric, by this ratio; and the rays across, to this tangent each side, in
/// this many steps (fine enough for the main beam's lobe, 0.07 across).
const RATIO: f32 = 1.12;
const ACROSS: f32 = 1.5;
const ACROSS_STEPS: usize = 50;
/// The least area of a patch, m2.
const LEAST_AREA: f32 = 4.0;

// The beam's constants, copies of `lamps.wgsl`'s (a test holds them to it).
const BEAM_AIM: f32 = 0.012;
const BEAM_CUT_SOFT: f32 = 0.008;
const BEAM_GLARE: f32 = 0.01;
const BEAM_SPOT: [f32; 2] = [0.02, 0.35];
const BEAM_SPILL: f32 = 1.0;
const BEAM_SPILL_SHARE: f32 = 0.015;
const BEAM_MAIN: [f32; 2] = [0.07, 0.035];
const BEAM_MAIN_PEAK: f32 = 5.0;
const BEAM_LOWER_AIM: f32 = 0.018;
const BEAM_LOWER_SHARE: f32 = 0.15;
const SIGNAL_SPREAD: [f32; 2] = [1.0, 0.21];

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether the term is on: off with `RERBR_NO_LAMP_BOUNCE` set (for before and after captures; the pipelines' `LAMP_BOUNCE`
/// override and the patches both follow it).
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RERBR_NO_LAMP_BOUNCE").is_none())
}

fn v3(a: [f32; 4]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

/// `beam` of `lamps.wgsl`: the share of a headlight's axis intensity along `from_lamp` (unit, from the lamp).
fn beam(lamp: &LampUniform, from_lamp: Vec3) -> f32 {
    let (forward, up) = (v3(lamp.forward), v3(lamp.up));
    let f = from_lamp.dot(forward);
    if f <= 0.05 {
        return 0.0;
    }
    let u = from_lamp.dot(up) / f;
    let side = (from_lamp - forward * from_lamp.dot(forward) - up * from_lamp.dot(up)).length() / f;
    let across = (-side * side / (BEAM_SPOT[1] * BEAM_SPOT[1])).exp();
    let spill = (-side * side / (BEAM_SPILL * BEAM_SPILL)).exp();
    let over = u + BEAM_AIM;
    let vertical = if over > 0.0 {
        let cut = over / BEAM_CUT_SOFT;
        let glare = BEAM_GLARE * (1.0 - smoothstep(0.1, 0.4, u));
        glare + (1.0 - glare) * (-cut * cut).exp()
    } else {
        let below = BEAM_SPOT[0] / (-over).max(BEAM_SPOT[0]);
        below * below
    };
    let lobe = side * side / (BEAM_MAIN[0] * BEAM_MAIN[0]) + u * u / (BEAM_MAIN[1] * BEAM_MAIN[1]);
    let main = if lamp.forward[3] > 1.5 {
        let lower =
            (side / (BEAM_MAIN[0] * 3.0)).powi(2) + ((u + BEAM_LOWER_AIM) / (BEAM_MAIN[1] * (2.0 / 3.0))).powi(2);
        BEAM_MAIN_PEAK * ((1.0 - BEAM_LOWER_SHARE) * (-lobe).exp() + 0.5 * BEAM_LOWER_SHARE * (-lower).exp())
    } else {
        0.0
    };
    vertical * (across + BEAM_SPILL_SHARE * spill) + main
}

/// `signal` of `lamps.wgsl`: a rear lamp's share of its axis intensity along `from_lamp`.
fn signal(lamp: &LampUniform, from_lamp: Vec3) -> f32 {
    let (forward, up) = (v3(lamp.forward), v3(lamp.up));
    let f = from_lamp.dot(forward);
    if f <= 0.05 {
        return 0.0;
    }
    let u = from_lamp.dot(up) / f;
    let side = (from_lamp - forward * f - up * from_lamp.dot(up)).length() / f;
    (-side * side / (SIGNAL_SPREAD[0] * SIGNAL_SPREAD[0]) - u * u / (SIGNAL_SPREAD[1] * SIGNAL_SPREAD[1])).exp()
}

/// What a lamp throws on the ground, per unit of its colour, in bands of distance along `ahead`: the flux
/// (`share` times solid angle, sr), and the flux-weighted mean of the hit's `(along, across)` position and of its
/// squared distance from the origin, in the ground's frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Band {
    flux: f32,
    along: f32,
    across: f32,
    square: f32,
}

/// The ground under a lamp: where its foot is, which way is ahead along it and across it, its normal, and how high
/// the lamp is over it.
#[derive(Debug, Clone, Copy)]
struct Ground {
    foot: Vec3,
    ahead: Vec3,
    right: Vec3,
    up: Vec3,
    height: f32,
}

impl Ground {
    /// The ground of normal `up` through `point` under `lamp`, `None` when the lamp points along it.
    fn under(lamp: &LampUniform, up: Vec3, point: Vec3) -> Option<Ground> {
        let position = v3(lamp.position);
        let height = (position - point).dot(up);
        let flat = v3(lamp.forward) - up * v3(lamp.forward).dot(up);
        (height > 0.05 && flat.length_squared() > 1e-6).then(|| {
            let ahead = flat.normalize();
            Ground { foot: position - up * height, ahead, right: ahead.cross(up), up, height }
        })
    }
}

/// The light `lamp` throws on `ground`, its bands (`edges` metres ahead, ascending): its pattern over the directions
/// that meet the ground, whose solid angle `da db / (1 + a² + b²)^1.5` is what a ray's tangents `a` across and `b` up
/// span from the lamp's axis. Rays that land `NEAR` to `REACH` metres out, in steps geometric in the distance.
fn throw(lamp: &LampUniform, ground: &Ground, headlight: bool, edges: &[f32]) -> [Band; HEAD] {
    let forward = v3(lamp.forward).normalize();
    let lamp_up = (v3(lamp.up) - forward * v3(lamp.up).dot(forward)).normalize();
    let right = forward.cross(lamp_up);
    let position = v3(lamp.position);
    // The vertical tangent of the ray that meets the ground `at` metres ahead of the foot.
    let tangent = |at: f32| {
        let p = ground.foot + ground.ahead * at - position;
        p.dot(lamp_up) / p.dot(forward).max(0.05)
    };
    let mut bands = [Band::default(); HEAD];
    let reach = if headlight { REACH } else { REAR_REACH };
    let mut lo = NEAR;
    while lo < reach {
        // A step of the ground ahead, geometric in its distance (`RATIO`), as a step of the vertical tangent.
        let hi = lo * RATIO;
        let (b, db) = (tangent(lo * RATIO.sqrt()), (tangent(lo) - tangent(hi)).abs());
        lo = hi;
        let mut i = 0;
        while i <= 2 * ACROSS_STEPS {
            let a = (i as f32 / ACROSS_STEPS as f32 - 1.0) * ACROSS;
            i += 1;
            let dir = (forward + right * a + lamp_up * b).normalize();
            // Where the ray meets the ground; one that climbs from it does not.
            let slope = dir.dot(ground.up);
            if slope >= -1e-4 {
                continue;
            }
            let rel = position + dir * (-ground.height / slope) - ground.foot;
            let (along, across) = (rel.dot(ground.ahead), rel.dot(ground.right));
            let share = if headlight { beam(lamp, dir) } else { signal(lamp, dir) };
            let flux = share * db * (ACROSS / ACROSS_STEPS as f32) / (1.0 + a * a + b * b).powf(1.5);
            let at = &mut bands[edges.iter().position(|edge| along < *edge).unwrap_or(edges.len() - 1)];
            at.flux += flux;
            at.along += flux * along;
            at.across += flux * across;
            at.square += flux * (along * along + across * across);
        }
    }
    for band in bands.iter_mut().filter(|b| b.flux > 0.0) {
        band.along /= band.flux;
        band.across /= band.flux;
        band.square /= band.flux;
    }
    bands
}

/// A cached [`throw`]: it depends on the kind of lamp, its tilt over the ground and its height, which hold for the car
/// (the ground follows the car's up), so a frame reuses the last one within [`HEIGHT_TOLERANCE`] of the height.
#[derive(Debug, Clone)]
struct Cached {
    kind: u32,
    main: bool,
    tilt: f32,
    height: f32,
    bands: [Band; HEAD],
    /// How many of its bands the throw's edges made.
    edges: usize,
}

const HEIGHT_TOLERANCE: f32 = 0.03;

/// The patches' working: the throws cached from frame to frame.
#[derive(Debug, Default)]
pub(crate) struct Patches {
    cache: RefCell<Vec<Cached>>,
}

impl Patches {
    fn throw(&self, lamp: &LampUniform, ground: &Ground, headlight: bool, edges: &[f32]) -> [Band; HEAD] {
        let (kind, main) = (lamp.up[3] as u32, lamp.forward[3] > 1.5);
        let tilt = v3(lamp.forward).normalize().dot(ground.up);
        let mut cache = self.cache.borrow_mut();
        let found = |c: &&Cached| {
            (c.kind, c.main, c.edges) == (kind, main, edges.len())
                && (c.tilt - tilt).abs() < 0.002
                && (c.height - ground.height).abs() < HEIGHT_TOLERANCE
        };
        if let Some(hit) = cache.iter().find(found) {
            return hit.bands;
        }
        let bands = throw(lamp, ground, headlight, edges);
        if cache.len() >= 16 {
            cache.remove(0);
        }
        cache.push(Cached { kind, main, tilt, height: ground.height, bands, edges: edges.len() });
        bands
    }

    /// The uniform for the car's `lamps` over the ground of normal `up` through `point`; `wet` how wet the road is
    /// (0 to 1). All zero when none is lit or the term is off.
    pub(crate) fn uniform(&self, lamps: &[LampUniform], up: Vec3, point: Vec3, wet: f32) -> Uniform {
        let mut out = [[0.0; 4]; 2 * PATCHES + 1];
        if !enabled() {
            return out;
        }
        let albedo = ALBEDO * (1.0 - wet.clamp(0.0, 1.0) * (1.0 - WET_DARKEN));
        // The positions are taken from the first lamp's foot, so the squares stay small in a stage's far corners.
        let Some(origin) = lamps.iter().find(|l| l.position[3] != 0.0).map(|l| v3(l.position)) else { return out };
        // Per patch: its flux colour, the weight of its mean position, and the weighted sums of the position and of
        // its square.
        let mut sums = [(Vec3::ZERO, 0.0f32, Vec3::ZERO, 0.0f32); PATCHES];
        for lamp in lamps.iter().filter(|l| l.position[3] != 0.0) {
            let headlight = lamp.forward[3] != 0.0;
            let Some(ground) = Ground::under(lamp, up, point) else { continue };
            let edges: &[f32] = if headlight { &BANDS } else { &[f32::INFINITY] };
            let colour = v3(lamp.colour);
            let luminance = colour.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            for (band, throw) in self.throw(lamp, &ground, headlight, edges).iter().enumerate().take(edges.len()) {
                if throw.flux <= 0.0 {
                    continue;
                }
                let sum = &mut sums[if headlight { band } else { HEAD }];
                let centre = ground.foot - origin + ground.ahead * throw.along + ground.right * throw.across;
                let w = luminance * throw.flux;
                let spread = throw.square - (throw.along * throw.along + throw.across * throw.across);
                sum.0 += colour * (throw.flux * albedo);
                sum.1 += w;
                sum.2 += centre * w;
                sum.3 += w * (spread + centre.length_squared());
            }
        }
        let mut lit = false;
        for (slot, (flux, w, centre, square)) in sums.into_iter().enumerate().filter(|(_, s)| s.1 > 0.0) {
            let mean = centre / w;
            let variance = (square / w - mean.length_squared()).max(0.0);
            // A disc of that second moment (`R^2 / 2` about its middle) has `2 pi` times it for an area.
            let area = (2.0 * std::f32::consts::PI * variance).max(LEAST_AREA);
            let at = mean + origin;
            out[2 * slot] = [at.x, at.y, at.z, area];
            out[2 * slot + 1] = [flux.x, flux.y, flux.z, 0.0];
            lit = true;
        }
        out[2 * PATCHES] = [up.x, up.y, up.z, f32::from(u8::from(lit))];
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shader_check::wgsl_const;

    fn lamps_wgsl() -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lamps.wgsl")).unwrap()
    }

    /// A lamp 0.7 m up at the origin, looking down the x axis, at the dipped beam's 20000 cd (3000 units).
    fn lamp(kind: u32, main: bool, z: f32) -> LampUniform {
        LampUniform {
            position: [0.0, 0.7, z, 1.0],
            forward: [1.0, 0.0, 0.0, if main { 2.0 } else { 1.0 }],
            up: [0.0, 1.0, 0.0, kind as f32],
            colour: [3000.0, 3000.0, 3000.0, 0.0],
        }
    }

    #[test]
    fn main_beam_keeps_its_centre_and_spreads_more_below_the_axis() {
        let extra = |side: f32, up: f32| {
            let ray = Vec3::new(1.0, up, side).normalize();
            (beam(&lamp(0, true, 0.0), ray) - beam(&lamp(0, false, 0.0), ray)) / BEAM_MAIN_PEAK
        };
        assert!((0.89..0.90).contains(&extra(0.0, 0.0)));
        assert!(extra(0.2, -0.018) > 0.025);
        assert!(extra(0.2, 0.018) < 0.005);
    }

    #[test]
    fn the_beam_is_finite_on_its_cut_off() {
        // `u` is exactly `-BEAM_AIM` here: the share divided by 0.
        let on = beam(&lamp(0, false, 0.0), Vec3::new(1.0, -BEAM_AIM, 0.0));
        let under = beam(&lamp(0, false, 0.0), Vec3::new(1.0, -BEAM_AIM - 1e-4, 0.0));
        assert!((on - under).abs() < 1e-5, "{on} {under}");
    }

    #[test]
    fn the_beam_constants_are_the_shaders() {
        let source = lamps_wgsl();
        let module = naga::front::wgsl::parse_str(&source).expect("parse");
        let pair = |name: &str| {
            let (_, c) = module.constants.iter().find(|(_, c)| c.name.as_deref() == Some(name)).expect(name);
            let naga::Expression::Compose { ref components, .. } = module.global_expressions[c.init] else {
                panic!("{name} is not a pair")
            };
            components
                .iter()
                .map(|e| match module.global_expressions[*e] {
                    naga::Expression::Literal(naga::Literal::F32(v)) => v,
                    ref other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        for (name, copy) in [
            ("BEAM_AIM", BEAM_AIM),
            ("BEAM_CUT_SOFT", BEAM_CUT_SOFT),
            ("BEAM_GLARE", BEAM_GLARE),
            ("BEAM_SPILL", BEAM_SPILL),
            ("BEAM_SPILL_SHARE", BEAM_SPILL_SHARE),
            ("BEAM_MAIN_PEAK", BEAM_MAIN_PEAK),
            ("BEAM_LOWER_AIM", BEAM_LOWER_AIM),
            ("BEAM_LOWER_SHARE", BEAM_LOWER_SHARE),
        ] {
            assert_eq!(wgsl_const(&source, name) as f32, copy, "{name}");
        }
        assert_eq!(pair("BEAM_SPOT"), BEAM_SPOT);
        assert_eq!(pair("BEAM_MAIN"), BEAM_MAIN);
        assert_eq!(pair("SIGNAL_SPREAD"), SIGNAL_SPREAD);
    }

    /// What `lamp_ground` of `night.wgsl` gives a face at `at` turned `normal`, in lamp units, from the patches `slots`.
    fn received_from(uniform: &Uniform, slots: std::ops::Range<usize>, at: Vec3, normal: Vec3) -> f32 {
        let up = v3(uniform[2 * PATCHES]);
        let pi = std::f32::consts::PI;
        let mut sum = 0.0;
        for k in slots {
            let patch = uniform[2 * k];
            if patch[3] == 0.0 {
                continue;
            }
            let to = at - v3(patch);
            let d2 = to.length_squared();
            let away = to / d2.sqrt();
            let above = away.dot(up);
            if above <= 0.0 {
                continue;
            }
            let near = patch[3] / (patch[3] + pi * d2);
            let toward = normal.dot(-away);
            let point = above * toward.max(0.0);
            // A face turned from the patch sees the lit ground only inside the patch's footprint.
            let radius = (patch[3] / pi).sqrt();
            let across = (to - up * to.dot(up)).length();
            let footprint = 1.0 - smoothstep(radius, 1.2 * radius + 0.5, across);
            let turned = 1.0 - smoothstep(0.0, 0.1, toward);
            let facing = smoothstep(-0.3, 0.2, toward) * (1.0 - near) + near;
            let ground = 0.5 * (1.0 - normal.dot(up)) * (facing * (1.0 - turned) + footprint * turned);
            sum += uniform[2 * k + 1][0] * (point * (1.0 - near) + near * ground) / (pi * d2 + patch[3]);
        }
        sum
    }

    fn received(uniform: &Uniform, at: Vec3, normal: Vec3) -> f32 {
        received_from(uniform, 0..PATCHES, at, normal)
    }

    /// The light the lit ground itself would give `at` turned `normal`, in lamp units: its illuminance from `lamps`
    /// (the shader's direct term) times the albedo as a Lambertian surface, summed over 0.5 m cells.
    fn truth(lamps: &[LampUniform], at: Vec3, normal: Vec3) -> f32 {
        let step = 0.5;
        let mut sum = 0.0;
        let mut x = -5.0;
        while x < 200.0 {
            let mut z = -80.0;
            while z < 80.0 {
                let p = Vec3::new(x, 0.0, z);
                let e: f32 = lamps
                    .iter()
                    .map(|l| {
                        let to = p - v3(l.position);
                        let d = to.length();
                        l.colour[0] * beam(l, to / d) / (d * d + 0.25) * (l.position[1] / d)
                    })
                    .sum();
                let r = at - p;
                let d2 = r.length_squared();
                let away = r / d2.sqrt();
                sum += ALBEDO * e * step * step * away.y.max(0.0) * normal.dot(-away).max(0.0)
                    / (std::f32::consts::PI * d2 + step * step);
                z += step;
            }
            x += step;
        }
        sum
    }

    /// Lamp units to lux.
    const LUX: f32 = 20000.0 / 3000.0;

    #[test]
    fn the_patches_give_what_the_lit_ground_would() {
        // Lit things about the beam: a white vertical face 2 m beside the hot spot (facing the car and across the
        // beam), the car's front and a flank 8 m ahead, banks and a trunk. The point patches alone gave 0.1 to 0.3 of
        // it near the beam (their near field is the disc's own form factor, `near`).
        for main in [false, true] {
            let lamps = [lamp(1, main, -0.6), lamp(1, main, 0.6)];
            let uniform = Patches::default().uniform(&lamps, Vec3::Y, Vec3::ZERO, 0.0);
            for (name, at, n, least) in [
                ("beside the hot spot, facing the car", Vec3::new(35.0, 1.0, 2.0), -Vec3::X, 0.5),
                ("beside the hot spot, facing across", Vec3::new(35.0, 1.0, 2.0), -Vec3::Z, 0.4),
                ("flank 8 m ahead", Vec3::new(8.0, 1.0, 1.0), Vec3::X, 0.5),
                ("bank 15 m ahead", Vec3::new(15.0, 1.5, 3.0), -Vec3::X, 0.6),
                ("bank 40 m ahead", Vec3::new(40.0, 1.5, 3.0), -Vec3::X, 0.4),
                ("car front", Vec3::new(0.2, 0.6, 0.0), Vec3::X, 0.25),
            ] {
                let (model, truth) = (received(&uniform, at, n), truth(&lamps, at, n));
                println!(
                    "{} {name}: model {:.4} lux, ground {:.4} lux",
                    if main { "main" } else { "dipped" },
                    model * LUX,
                    truth * LUX
                );
                assert!(
                    model > least * truth && model < 1.5 * truth,
                    "{name}: {} against {} lux",
                    model * LUX,
                    truth * LUX
                );
            }
        }
    }

    #[test]
    fn a_white_face_beside_the_hot_spot_takes_what_the_model_says() {
        let lamps = [lamp(1, false, -0.6), lamp(1, false, 0.6)];
        let uniform = Patches::default().uniform(&lamps, Vec3::Y, Vec3::ZERO, 0.0);
        // The road at the hot spot's middle, 35 m ahead: 0.66 lux (both lamps, each 20000 cd times the lamp's height 0.7 m over the
        // distance cubed).
        let road: f32 = lamps
            .iter()
            .map(|l| {
                let to = Vec3::new(35.0, 0.0, 0.0) - v3(l.position);
                let d = to.length();
                l.colour[0] * beam(l, to / d) / (d * d) * (0.7 / d)
            })
            .sum();
        assert!((0.4..1.0).contains(&(road * LUX)), "{}", road * LUX);
        // A white vertical face 2 m beside it, a metre up, turned to the car: some 0.06 lux, which the ground's own
        // light would give it to 0.7 (`the_patches_give_what_the_lit_ground_would`), against 0.1 to 0.3 lux of moonlight.
        let face = received(&uniform, Vec3::new(35.0, 1.0, 2.0), -Vec3::X) * LUX;
        println!("road {:.3} lux, face {face:.4} lux", road * LUX);
        assert!((0.03..0.09).contains(&face), "{face}");
        // None of it reaches a face under the ground, and a face level with the road only the form's near field.
        assert_eq!(received(&uniform, Vec3::new(35.0, -0.3, 2.0), Vec3::Y), 0.0);
        // The back of the car, turned from every patch, takes next to none of the headlights' (about 2.5 % of the face's).
        let rear = received(&uniform, Vec3::new(-4.0, 0.6, 0.0), -Vec3::X) * LUX;
        println!("rear face {rear:.5} lux");
        assert!(rear < 0.1 * face, "{rear}");
    }

    #[test]
    fn nothing_is_lit_off_and_the_patches_follow_the_lamps() {
        let patches = Patches::default();
        let mut off = lamp(1, false, 0.0);
        off.position[3] = 0.0;
        assert_eq!(patches.uniform(&[off], Vec3::Y, Vec3::ZERO, 0.0)[2 * PATCHES][3], 0.0);
        let on = patches.uniform(&[lamp(1, false, 0.0)], Vec3::Y, Vec3::ZERO, 0.0);
        assert_eq!(on[2 * PATCHES][3], 1.0);
        assert!(on[0][3] >= LEAST_AREA && on[2 * HEAD][3] == 0.0);
        let dry = on[1][0];
        let wet = patches.uniform(&[lamp(1, false, 0.0)], Vec3::Y, Vec3::ZERO, 1.0)[1][0];
        assert!((wet / dry - WET_DARKEN).abs() < 1e-5);
    }

    #[test]
    fn the_tail_lamps_light_the_road_behind_and_the_bumper() {
        let patches = Patches::default();
        let tail = LampUniform {
            position: [-2.0, 0.7, 0.5, 1.0],
            forward: [-1.0, 0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0, 4.0],
            colour: [15.0, 0.0, 0.0, 0.0],
        };
        let uniform = patches.uniform(
            &[tail, LampUniform { position: [-2.0, 0.7, -0.5, 1.0], ..tail }],
            Vec3::Y,
            Vec3::ZERO,
            0.0,
        );
        let patch = uniform[2 * HEAD];
        assert!(patch[3] > 0.0 && patch[0] < -2.0, "{patch:?}");
        assert!(uniform[2 * HEAD + 1][0] > 0.0 && uniform[2 * HEAD + 1][1] == 0.0);
        // The rear bumper (faces back, 0.5 m up) takes red from it, a face turned the other way none of the near field's
        // point part.
        let bumper = received(&uniform, Vec3::new(-2.0, 0.5, 0.0), -Vec3::X);
        println!("tail patch {patch:?}, bumper {:.5} lux", bumper * LUX);
        assert!(bumper > 0.0);
    }

    #[test]
    fn the_rear_patch_gives_what_the_road_behind_would() {
        // Two brake lamps (100 cd each) 2 m behind the origin: the road they light behind, summed cell by cell, against the patch.
        let tail = LampUniform {
            position: [-2.0, 0.7, 0.5, 1.0],
            forward: [-1.0, 0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0, 4.0],
            colour: [15.0, 0.0, 0.0, 0.0],
        };
        let lamps = [tail, LampUniform { position: [-2.0, 0.7, -0.5, 1.0], ..tail }];
        let uniform = Patches::default().uniform(&lamps, Vec3::Y, Vec3::ZERO, 0.0);
        println!("tail patch {:?} flux {:?}", uniform[2 * HEAD], uniform[2 * HEAD + 1]);
        for (name, at, n) in [
            ("bumper", Vec3::new(-2.0, 0.5, 0.0), -Vec3::X),
            ("road level 3m behind facing back", Vec3::new(-5.0, 0.6, 0.0), Vec3::X),
            ("wall 8m behind", Vec3::new(-10.0, 1.5, 3.0), Vec3::X),
            ("underside", Vec3::new(-1.0, 0.3, 0.0), -Vec3::Y),
        ] {
            let mut sum = 0.0;
            let mut x = -80.0;
            while x < 5.0 {
                let mut z = -40.0;
                while z < 40.0 {
                    let p = Vec3::new(x, 0.0, z);
                    let e: f32 = lamps
                        .iter()
                        .map(|l| {
                            let to = p - v3(l.position);
                            let d = to.length();
                            l.colour[0] * signal(l, to / d) / (d * d + 0.25) * (0.7 / d)
                        })
                        .sum();
                    let r = at - p;
                    let d2 = r.length_squared();
                    let away = r / d2.sqrt();
                    sum += ALBEDO * e * 0.25 * away.y.max(0.0) * n.dot(-away).max(0.0)
                        / (std::f32::consts::PI * d2 + 0.25);
                    z += 0.5;
                }
                x += 0.5;
            }
            let model = received_from(&uniform, HEAD..PATCHES, at, n);
            println!("{name}: model {:.5} lux, road {:.5} lux", model * LUX, sum * LUX);
            if name == "bumper" || name.starts_with("wall") {
                assert!(model > 0.3 * sum && model < 1.3 * sum, "{name}: {} against {}", model * LUX, sum * LUX);
            }
        }
    }

    #[test]
    fn the_back_of_the_car_takes_nothing_from_the_patches_ahead() {
        // A vertical face a metre up on the rear bumper, turned backwards: the body is between it and all the ground the
        // headlights light, on dipped and on main beam.
        for main in [false, true] {
            let lamps = [lamp(1, main, -0.6), lamp(1, main, 0.6)];
            let uniform = Patches::default().uniform(&lamps, Vec3::Y, Vec3::ZERO, 0.0);
            for at in [Vec3::new(-4.2, 1.0, 0.0), Vec3::new(-4.2, 1.0, 0.8), Vec3::new(-2.5, 1.0, -0.8)] {
                assert_eq!(received_from(&uniform, 0..HEAD, at, -Vec3::X), 0.0, "main {main} at {at}");
            }
        }
    }
}

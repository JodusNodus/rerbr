//! Overhead lines drawn: utility poles with their wires (a catenary per span, three wires) and lattice pylons with the
//! LiDAR's high-voltage wires. Poles near the road and a pylon's legs are collision too; wires are drawn only.
use crate::deck::{quad, P};
use crate::poles::{self, Pole, Pylon, Set};
use crate::wear::{self, hash, place_seed};
use rbr_btb_writer::geometry::Triangle;

/// Poles within this many metres of the driveline collide.
pub const COLLIDE_REACH: f64 = 15.;
/// A pole stands at least this far (m) outside the road's paved strip.
pub const ROAD_CLEARANCE: f64 = 0.5;
/// A low-voltage wire's sag is `span² / SAG`, at most [`MAX_SAG`] metres.
const SAG: f64 = 1800.;
const MAX_SAG: f64 = 3.;
/// Radii (m): pole at its foot and top (a wooden low-voltage pole is 0.18-0.25 m across at the base), low-voltage wire (a 4 cm bundle: 7 cm read as black tubes overhead in the
/// compare sheets, the video's are thin lines), high-voltage wire.
const FOOT: f64 = 0.11;
const TOP: f64 = 0.07;
const WIRE: f64 = 0.016;
/// A concrete pole's radii at its foot and top: square in section (the video's tapered pale grey poles, about 28 cm across at
/// the foot and 16 at the top), up to 10 m high; taller ones in proportion.
const CONCRETE: (f64, f64) = (0.2, 0.11);
/// Where a twisted low-voltage cable ([`WIRE`] thick, read as one thin line like the video's) hangs: this far under the pole's
/// top, this far to its side.
const BUNDLE_AT: (f64, f64) = (0.45, 0.16);
const HV_WIRE: f64 = 0.04;
/// The wires hang this far (m) under the pole's top and this far to either side of it.
const DROP: f64 = 0.3;
const OFFSET: f64 = 0.7;
/// An insulator's radius and height (m), on the cross-arm under each outer wire.
const INSULATOR: (f64, f64) = (0.035, 0.14);
/// A medium-voltage cross-arm: one horizontal galvanised steel bar, this long, of this square section, centred
/// across the line's direction this far below the pole top (the video's T arms on the concrete poles).
pub const MV_HALF: f64 = 0.9;
pub const MV_WIDTH: f64 = 0.10;
pub const MV_DROP: f64 = 0.35;
/// Pin insulators on a medium-voltage pole: radius and height; the outer two stand on the arm this far in from
/// its ends, the third on the pole top (a triangle layout, the wires from their tips).
pub const MV_INSULATOR: (f64, f64) = (0.08, 0.22);
pub const MV_INSET: f64 = 0.1;
/// Galvanised steel of the medium-voltage arms and pale grey-brown porcelain of their insulators (flat colours).
pub const MV_STEEL: [f32; 4] = [0.46, 0.47, 0.48, 1.];
pub const PORCELAIN: [f32; 4] = [0.55, 0.50, 0.45, 1.];

/// The drawn faces by material (pole, steel, wire) and the collision faces.
#[derive(Default)]
pub struct Drawn {
    pub pole: Vec<Triangle>,
    /// Concrete poles: a quarter of them, grey and stouter.
    pub concrete: Vec<Triangle>,
    pub steel: Vec<Triangle>,
    /// Medium-voltage cross-arms ([`MV_STEEL`]) and their pin insulators ([`PORCELAIN`]).
    pub mv_steel: Vec<Triangle>,
    pub porcelain: Vec<Triangle>,
    pub wire: Vec<Triangle>,
    pub collision: Vec<Triangle>,
    /// Wooden poles' shafts and cross-arms with UVs into the pole atlas ([`POLE_WOOD_UV`]), in place of `pole`
    /// when the build textures the poles.
    pub pole_uv: Vec<Triangle>,
}

/// Weathered creosote wood in the `utility_pole` atlas (its base colour map, v = 0 at the top): the wooden poles'
/// UVs run in this subrect, v repeating every 2 m up the shaft.
pub const POLE_WOOD_UV: [f32; 4] = [0.03, 0.25, 0.28, 0.75];
/// The utility pole model's id in the props index (a texture source only; the poles stay procedural tubes).
pub const POLE_MODEL: &str = "sketchfab/utility_pole_2048px2";

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn unit(a: P) -> P {
    scale(a, 1. / (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-12))
}

fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A frustum from `a` (radius `ra`) to `b` (`rb`) of `sides` faces, with UVs into `rect` (u around, v every 2 m up
/// from `v0`), in place of [`tube`] for a textured wooden pole.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tube_uv(out: &mut Vec<Triangle>, a: P, b: P, ra: f64, rb: f64, sides: usize, rect: [f32; 4], v0: f64) {
    let axis = unit(sub(b, a));
    let helper = if axis[2].abs() > 0.9 { [1., 0., 0.] } else { [0., 0., 1.] };
    let u = unit(cross(axis, helper));
    let v = cross(axis, u);
    let around = |k: usize, r: f64, c: P| {
        let t = std::f64::consts::TAU * k as f64 / sides as f64;
        add(c, add(scale(u, r * t.cos()), scale(v, r * t.sin())))
    };
    let height = sub(b, a);
    let len = height[0].hypot(height[1]).hypot(height[2]);
    for k in 0..sides {
        let mid = std::f64::consts::TAU * (k as f64 + 0.5) / sides as f64;
        let quad_uv = [
            [rect[0] + (rect[2] - rect[0]) * k as f32 / sides as f32, rect[1] + (rect[3] - rect[1]) * v0 as f32],
            [rect[0] + (rect[2] - rect[0]) * (k + 1) as f32 / sides as f32, rect[1] + (rect[3] - rect[1]) * v0 as f32],
            [
                rect[0] + (rect[2] - rect[0]) * (k + 1) as f32 / sides as f32,
                rect[1] + (rect[3] - rect[1]) * (v0 + len / 2.) as f32,
            ],
            [
                rect[0] + (rect[2] - rect[0]) * k as f32 / sides as f32,
                rect[1] + (rect[3] - rect[1]) * (v0 + len / 2.) as f32,
            ],
        ];
        let outward = add(scale(u, mid.cos()), scale(v, mid.sin()));
        out.extend(quad(
            [around(k, ra, a), around(k + 1, ra, a), around(k + 1, rb, b), around(k, rb, b)],
            quad_uv,
            outward,
            None,
        ));
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn tube(
    out: &mut Vec<Triangle>,
    a: P,
    b: P,
    ra: f64,
    rb: f64,
    sides: usize,
    capped: bool,
    material: Option<u32>,
) {
    let axis = unit(sub(b, a));
    let helper = if axis[2].abs() > 0.9 { [1., 0., 0.] } else { [0., 0., 1.] };
    let u = unit(cross(axis, helper));
    let v = cross(axis, u);
    let around = |k: usize, r: f64, c: P| {
        let t = std::f64::consts::TAU * k as f64 / sides as f64;
        add(c, add(scale(u, r * t.cos()), scale(v, r * t.sin())))
    };
    let uv = [[0.; 2]; 4];
    for k in 0..sides {
        let mid = std::f64::consts::TAU * (k as f64 + 0.5) / sides as f64;
        let outward = add(scale(u, mid.cos()), scale(v, mid.sin()));
        out.extend(quad(
            [around(k, ra, a), around(k + 1, ra, a), around(k + 1, rb, b), around(k, rb, b)],
            uv,
            outward,
            material,
        ));
    }
    if capped {
        for (c, r, outward) in [(a, ra, scale(axis, -1.)), (b, rb, axis)] {
            for k in 0..sides {
                let corners = [c, around(k, r, c), around(k + 1, r, c), c];
                out.extend(quad(corners, uv, outward, material).into_iter().take(1));
            }
        }
    }
}

/// A square-section bar from `a` to `b` of half width `w` (flats up and to the sides), as 12 faces.
fn bar(out: &mut Vec<Triangle>, a: P, b: P, w: f64, material: Option<u32>) {
    let axis = unit(sub(b, a));
    let helper = if axis[2].abs() > 0.9 { [1., 0., 0.] } else { [0., 0., 1.] };
    let across = unit(cross(helper, axis));
    let up = cross(axis, across);
    let corner = |e: P, su: f64, sv: f64| add(e, add(scale(up, su * w), scale(across, sv * w)));
    let uv = [[0.; 2]; 4];
    out.extend(quad(
        [corner(a, 1., 1.), corner(a, 1., -1.), corner(a, -1., -1.), corner(a, -1., 1.)],
        uv,
        scale(axis, -1.),
        material,
    ));
    out.extend(quad(
        [corner(b, 1., 1.), corner(b, -1., 1.), corner(b, -1., -1.), corner(b, 1., -1.)],
        uv,
        axis,
        material,
    ));
    for (s, outward) in [(1., up), (-1., scale(up, -1.))] {
        out.extend(quad(
            [corner(a, s, 1.), corner(b, s, 1.), corner(b, s, -1.), corner(a, s, -1.)],
            uv,
            outward,
            material,
        ));
    }
    for (s, outward) in [(1., across), (-1., scale(across, -1.))] {
        out.extend(quad(
            [corner(a, 1., s), corner(a, -1., s), corner(b, -1., s), corner(b, 1., s)],
            uv,
            outward,
            material,
        ));
    }
}

/// The wire from `a` to `b` hanging `sag` metres in the middle, as a chain of tubes (every 10 m, three at the least).
fn catenary(out: &mut Vec<Triangle>, a: P, b: P, sag: f64, radius: f64) {
    let length = ((b[0] - a[0]).hypot(b[1] - a[1])).max(1.);
    let steps = ((length / 10.).ceil() as usize).max(3);
    let at = |i: usize| {
        let t = i as f64 / steps as f64;
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t - 4. * sag * t * (1. - t)]
    };
    for i in 0..steps {
        tube(out, at(i), at(i + 1), radius, radius, 3, false, None);
    }
}

/// Whether the pole is concrete: as the stage says, else a hash of its coordinates.
fn is_concrete(pole: &Pole) -> bool {
    pole.concrete.unwrap_or_else(|| hashed_concrete(pole))
}

/// Whether the pole carries one twisted low-voltage cable (as the stage says; three wires otherwise).
fn bundled(pole: &Pole) -> bool {
    pole.bundle.unwrap_or(false)
}

fn hashed_concrete(pole: &Pole) -> bool {
    ((pole.e * 7.3 + pole.n * 13.1).abs() as u64).wrapping_mul(2_654_435_761) >> 7 & 3 == 0
}

/// A pole's lean: the horizontal offset per metre up, in a random direction, 0.5 to 2 degrees off upright (0.5 to 1.5
/// where the pole collides, whose collision stays upright), from a hash of its place.
fn lean_of(pole: &Pole, near: bool) -> [f64; 2] {
    let seed = place_seed(pole.e, pole.n);
    let deg = 0.5 + if near { 1. } else { 1.5 } * hash(seed, 11);
    let (dir, k) = (hash(seed, 12) * std::f64::consts::TAU, deg.to_radians().tan());
    [dir.cos() * k, dir.sin() * k]
}

fn pole_faces(
    out: &mut Vec<Triangle>,
    foot: P,
    height: f64,
    lean: [f64; 2],
    capped: bool,
    concrete: bool,
    material: Option<u32>,
) {
    // A taller concrete pole (a medium-voltage line's, 12-22 m) is thicker in proportion.
    let grow = (height / 10.).max(1.);
    let (foot_r, top_r, sides) = if concrete { (CONCRETE.0 * grow, CONCRETE.1 * grow, 4) } else { (FOOT, TOP, 8) };
    tube(out, foot, add(foot, [lean[0] * height, lean[1] * height, height]), foot_r, top_r, sides, capped, material);
}

/// Poles, spans and pylons of `set` on `ground` (the stage's, EPSG:3812 frame). `clear(e, n)` is the distance of a point
/// outside the paved strip from it (negative inside) and `reach(e, n)` the distance to the driveline: a pole closer than
/// [`ROAD_CLEARANCE`] is dropped, one within [`COLLIDE_REACH`] collides on surface `wall`. With `textured_poles` the
/// wooden poles' shafts and cross-arms carry UVs into the pole atlas ([`Drawn::pole_uv`]) instead of flat `pole`.
pub fn build(
    set: &Set,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    clear: &dyn Fn(f64, f64) -> f64,
    reach: &dyn Fn(f64, f64) -> f64,
    wall: u32,
    textured_poles: bool,
) -> Drawn {
    let mut out = Drawn::default();
    let mut kept = vec![None; set.poles.len()];
    let mut poles: Vec<(Pole, f64)> = Vec::new();
    for (k, p) in set.poles.iter().enumerate() {
        if clear(p.e, p.n) < ROAD_CLEARANCE {
            continue;
        }
        if let Some(z) = ground(p.e, p.n) {
            kept[k] = Some(poles.len());
            poles.push((*p, z));
        }
    }
    let only: Vec<Pole> = poles.iter().map(|p| p.0).collect();
    // The file's spans where present (spans to poles the build dropped fall away), else the poles' own linking.
    let spans = match &set.spans {
        Some(spans) => poles::remap(spans, &kept),
        None => poles::link(&only),
    };
    // Poles lean a little, each its own way, drawn only.
    let lean: Vec<[f64; 2]> = poles.iter().map(|(p, _)| lean_of(p, reach(p.e, p.n) <= COLLIDE_REACH)).collect();
    let top = |i: usize| {
        let (p, z) = &poles[i];
        [p.e + lean[i][0] * p.height, p.n + lean[i][1] * p.height, z + p.height]
    };
    // The line's direction at each pole: along its spans, or across the road where it stands alone.
    let mut tangent = vec![[0.; 2]; poles.len()];
    let mut linked = vec![false; poles.len()];
    for [i, j] in &spans {
        let d = sub(top(*j), top(*i));
        let l = d[0].hypot(d[1]).max(1e-9);
        let d = [d[0] / l, d[1] / l];
        for (k, sign) in [(*i, 1.), (*j, -1.)] {
            tangent[k] = if linked[k] {
                [tangent[k][0] + d[0] * sign, tangent[k][1] + d[1] * sign]
            } else {
                [d[0] * sign, d[1] * sign]
            };
            linked[k] = true;
        }
    }
    for (i, (pole, z)) in poles.iter().enumerate() {
        let foot = [pole.e, pole.n, z - 0.2];
        let concrete = is_concrete(pole);
        let seed = place_seed(pole.e, pole.n);
        let lean_i = lean[i];
        let h = pole.height + 0.2;
        // A fifth of the textured wooden poles are drawn flat in an older, darker or greyer wood instead.
        let flat_wood = textured_poles && !concrete && hash(seed, 13) < 0.2;
        if textured_poles && !concrete && !flat_wood {
            let v0 = hash(seed, 14) * 4.;
            tube_uv(
                &mut out.pole_uv,
                foot,
                add(foot, [lean_i[0] * h, lean_i[1] * h, h]),
                FOOT,
                TOP,
                8,
                POLE_WOOD_UV,
                v0,
            );
        } else {
            let list = if concrete { &mut out.concrete } else { &mut out.pole };
            let start = list.len();
            pole_faces(list, foot, h, lean_i, false, concrete, None);
            let tones = if concrete { wear::CONCRETE_TONES.len() } else { wear::POLE_TONES.len() };
            wear::retone(&mut list[start..], (hash(seed, 15) * tones as f64) as usize % tones, tones);
        }
        if reach(pole.e, pole.n) <= COLLIDE_REACH {
            pole_faces(&mut out.collision, foot, pole.height + 0.2, [0.; 2], true, concrete, Some(wall));
        }
        let t = if tangent[i][0].hypot(tangent[i][1]) > 1e-6 { tangent[i] } else { [1., 0.] };
        let l = t[0].hypot(t[1]);
        let side = [-t[1] / l, t[0] / l, 0.];
        // A low-voltage cable hangs from a clamp under the top: no cross-arm or insulators.
        if bundled(pole) {
            continue;
        }
        // A concrete medium-voltage pole carries a galvanised steel T arm with three porcelain pin insulators;
        // a wooden pole keeps its wooden arm. The steel bar is centred on the shaft, so no struts.
        if concrete {
            let arm = [
                pole.e + lean_i[0] * (pole.height - MV_DROP),
                pole.n + lean_i[1] * (pole.height - MV_DROP),
                z + pole.height - MV_DROP,
            ];
            bar(&mut out.mv_steel, sub(arm, scale(side, MV_HALF)), add(arm, scale(side, MV_HALF)), MV_WIDTH / 2., None);
            for k in [-1., 1.] {
                let base = add(arm, scale(side, k * (MV_HALF - MV_INSET)));
                tube(
                    &mut out.porcelain,
                    base,
                    add(base, [0., 0., MV_INSULATOR.1]),
                    MV_INSULATOR.0,
                    MV_INSULATOR.0,
                    6,
                    true,
                    None,
                );
            }
            let head = [pole.e + lean_i[0] * pole.height, pole.n + lean_i[1] * pole.height, z + pole.height];
            tube(
                &mut out.porcelain,
                head,
                add(head, [0., 0., MV_INSULATOR.1]),
                MV_INSULATOR.0,
                MV_INSULATOR.0,
                6,
                true,
                None,
            );
            continue;
        }
        let arm = [
            pole.e + lean_i[0] * (pole.height - DROP),
            pole.n + lean_i[1] * (pole.height - DROP),
            z + pole.height - DROP,
        ];
        if textured_poles {
            tube_uv(
                &mut out.pole_uv,
                sub(arm, scale(side, OFFSET + 0.2)),
                add(arm, scale(side, OFFSET + 0.2)),
                0.04,
                0.04,
                4,
                POLE_WOOD_UV,
                (pole.height - DROP) / 2.,
            );
        } else {
            tube(
                &mut out.pole,
                sub(arm, scale(side, OFFSET + 0.2)),
                add(arm, scale(side, OFFSET + 0.2)),
                0.04,
                0.04,
                4,
                false,
                None,
            );
        }
        for k in [-1., 1.] {
            let base = add(arm, scale(side, k * OFFSET));
            tube(&mut out.steel, base, add(base, [0., 0., INSULATOR.1]), INSULATOR.0, INSULATOR.0 * 0.6, 6, true, None);
        }
        let head = [pole.e + lean_i[0] * pole.height, pole.n + lean_i[1] * pole.height, z + pole.height];
        tube(&mut out.steel, head, add(head, [0., 0., INSULATOR.1]), INSULATOR.0, INSULATOR.0 * 0.6, 6, true, None);
    }
    // Which poles are medium voltage (concrete, three wires): their wires hang from the pin insulators' tips.
    let mv: Vec<bool> = poles.iter().map(|(p, _)| is_concrete(p) && !bundled(p)).collect();
    let attach = |i: usize, k: usize| {
        let t = tangent[i];
        let l = t[0].hypot(t[1]);
        let l = if l > 1e-6 { l } else { 1. };
        let side = [-t[1] / l, t[0] / l, 0.];
        let p = top(i);
        if bundled(&poles[i].0) {
            return add(sub(p, [0., 0., BUNDLE_AT.0]), scale(side, BUNDLE_AT.1));
        }
        if mv[i] {
            let tip = MV_INSULATOR.1;
            return match k {
                0 => add(p, [0., 0., tip]),
                1 => add(sub(p, [0., 0., MV_DROP - tip]), scale(side, MV_HALF - MV_INSET)),
                _ => sub(sub(p, [0., 0., MV_DROP - tip]), scale(side, MV_HALF - MV_INSET)),
            };
        }
        match k {
            0 => add(p, [0., 0., INSULATOR.1]),
            1 => add(sub(p, [0., 0., DROP - INSULATOR.1]), scale(side, OFFSET)),
            _ => sub(sub(p, [0., 0., DROP - INSULATOR.1]), scale(side, OFFSET)),
        }
    };
    for [i, j] in &spans {
        let length = (poles[*i].0.e - poles[*j].0.e).hypot(poles[*i].0.n - poles[*j].0.n);
        // Each span hangs a little differently, and its three wires not quite alike.
        let seed = place_seed(poles[*i].0.e + poles[*j].0.e, poles[*i].0.n + poles[*j].0.n);
        // One cable between two low-voltage poles, else three wires (gathered at a low-voltage end).
        let wires = if bundled(&poles[*i].0) && bundled(&poles[*j].0) { 1 } else { 3 };
        for k in 0..wires {
            let sag = (length * length / SAG).min(MAX_SAG)
                * (0.75 + 0.5 * hash(seed, 20) + 0.16 * (hash(seed, 21 + k as u64) - 0.5));
            catenary(&mut out.wire, attach(*i, k), attach(*j, k), sag, WIRE);
        }
    }
    for pylon in &set.pylons {
        pylon_faces(&mut out, pylon, ground, reach, wall);
    }
    for wire in &set.wires {
        let points: Vec<P> = wire.iter().filter_map(|p| ground(p[0], p[1]).map(|z| [p[0], p[1], z + p[2]])).collect();
        for w in points.windows(2) {
            tube(&mut out.wire, w[0], w[1], HV_WIRE, HV_WIRE, 3, false, None);
        }
    }
    out
}

/// The half width of the tower's legs at height `h` (m).
fn shaft(pylon: &Pylon, h: f64) -> f64 {
    let up = pylon.height;
    (pylon.base * (1. - 0.6 * (h / (0.5 * up)).min(1.)) - (h - 0.5 * up).max(0.) * pylon.base * 0.5 / up).max(1.)
}

/// A lattice tower: four legs, a frame and crossed braces every panel, cross-arms.
fn pylon_faces(
    out: &mut Drawn,
    pylon: &Pylon,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    reach: &dyn Fn(f64, f64) -> f64,
    wall: u32,
) {
    let Some(base) = ground(pylon.e, pylon.n) else { return };
    let (a, s) = ([pylon.axis[0], pylon.axis[1], 0.], [-pylon.axis[1], pylon.axis[0], 0.]);
    let panels = (pylon.height / 8.).ceil().max(2.) as usize;
    let level = |k: usize| pylon.height * k as f64 / panels as f64;
    let corner = |h: f64, cu: f64, cv: f64| {
        let w = shaft(pylon, h);
        let (e, n) = (pylon.e + (a[0] * cu + s[0] * cv) * w, pylon.n + (a[1] * cu + s[1] * cv) * w);
        [e, n, if h == 0. { ground(e, n).unwrap_or(base) - 0.3 } else { base + h }]
    };
    let signs = [(1., 1.), (1., -1.), (-1., -1.), (-1., 1.)];
    let near = signs.iter().any(|&(u, v)| {
        let c = corner(0., u, v);
        reach(c[0], c[1]) <= COLLIDE_REACH
    });
    let steel = &mut out.steel;
    for k in 0..panels {
        let (h0, h1) = (level(k), level(k + 1));
        let r = if k == 0 { 0.3 } else { 0.22 };
        for (i, &(u, v)) in signs.iter().enumerate() {
            let (p0, p1) = (corner(h0, u, v), corner(h1, u, v));
            tube(steel, p0, p1, r, r * 0.9, 4, false, None);
            if near && k < 3 {
                tube(&mut out.collision, p0, p1, r, r * 0.9, 4, true, Some(wall));
            }
            // Braces on the face between this corner and the next, crossed.
            let (u2, v2) = signs[(i + 1) % 4];
            let (q0, q1) = (corner(h0, u2, v2), corner(h1, u2, v2));
            tube(steel, p0, q1, 0.08, 0.08, 3, false, None);
            tube(steel, q0, p1, 0.08, 0.08, 3, false, None);
            tube(steel, p1, q1, 0.1, 0.1, 3, false, None);
        }
    }
    for &(h, half) in &pylon.arms {
        let w = shaft(pylon, h);
        for u in [-1., 1.] {
            let c = [pylon.e + a[0] * w * u, pylon.n + a[1] * w * u, base + h];
            tube(steel, sub(c, scale(s, half)), add(c, scale(s, half)), 0.16, 0.1, 4, false, None);
            for v in [-1., 1.] {
                let root = [c[0] + s[0] * w * v, c[1] + s[1] * w * v, base + h - 3.];
                tube(steel, root, add(c, scale(s, half * v)), 0.08, 0.08, 3, false, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_: f64, _: f64) -> Option<f64> {
        Some(100.)
    }

    fn set() -> Set {
        let poles = (0..4).map(|i| Pole::new(f64::from(i) * 35., 10., 8.)).collect();
        Set { poles, ..Set::default() }
    }

    #[test]
    fn poles_in_a_line_get_three_wires_a_span_and_the_near_ones_collide() {
        let reach = |_: f64, n: f64| n.abs() + 10.;
        let drawn = build(&set(), &flat, &|_, _| 5., &reach, 113, false);
        // Four poles of 16 faces, a cross-arm each; three spans of three wires of four tubes of six faces.
        assert_eq!(drawn.pole.len(), 4 * (16 + 8));
        assert_eq!(drawn.wire.len(), 3 * 3 * 4 * 6);
        assert!(drawn.collision.iter().all(|t| t.material == Some(113)));
        assert!(drawn.collision.is_empty());
        let near = build(&set(), &flat, &|_, _| 5., &|_, _| 5., 113, false);
        assert_eq!(near.collision.len(), 4 * (16 + 16));
        // A wire sags in the middle of a span and hangs from the poles' tops.
        let low = drawn.wire.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MAX, f64::min);
        assert!(low < 107.8 - 0.5 && low > 105., "{low}");
    }

    #[test]
    fn textured_poles_carry_uvs_instead_of_flat_shafts_and_arms() {
        let reach = |_: f64, n: f64| n.abs() + 10.;
        let plain = build(&set(), &flat, &|_, _| 5., &reach, 113, false);
        assert!(!plain.pole.is_empty() && plain.pole_uv.is_empty());
        let tex = build(&set(), &flat, &|_, _| 5., &reach, 113, true);
        // A fifth of the wooden poles are drawn flat in an older wood instead; the rest and the arms are textured.
        assert!(!tex.pole_uv.is_empty() && tex.pole.len() + tex.pole_uv.len() == plain.pole.len());
        assert!(tex.pole_uv.iter().all(|t| t
            .uv
            .iter()
            .all(|uv| POLE_WOOD_UV[0] <= uv[0] && uv[0] <= POLE_WOOD_UV[2] && uv[1] >= POLE_WOOD_UV[1])));
    }

    #[test]
    fn concrete_low_voltage_poles_are_square_and_carry_one_cable() {
        let mut set = set();
        for p in &mut set.poles {
            (p.concrete, p.bundle) = (Some(true), Some(true));
        }
        let drawn = build(&set, &flat, &|_, _| 5., &|_, _| 50., 113, false);
        // Four square shafts of 8 faces, no cross-arm or insulator; one cable of four tubes of six faces a span.
        assert_eq!((drawn.concrete.len(), drawn.pole.len(), drawn.steel.len()), (4 * 8, 0, 0));
        assert_eq!(drawn.wire.len(), 3 * 4 * 6);
        // A span from a three-wire pole gathers its three wires at the cable's clamp.
        set.poles[0].bundle = None;
        let mixed = build(&set, &flat, &|_, _| 5., &|_, _| 50., 113, false);
        assert_eq!(mixed.wire.len(), (3 + 2) * 4 * 6);
    }

    #[test]
    fn the_file_s_spans_win_and_spans_to_dropped_poles_fall_away() {
        let reach = |_: f64, n: f64| n.abs() + 10.;
        // Four poles in a line link into three spans; the file names only the long one across them.
        let mut wired = set();
        wired.spans = Some(vec![[0, 3]]);
        let drawn = build(&wired, &flat, &|_, _| 5., &reach, 113, false);
        // One span of 105 m: three wires of eleven tubes of six faces.
        assert_eq!(drawn.wire.len(), 3 * 11 * 6);
        // Without stored spans the same poles link into three.
        let plain = build(&set(), &flat, &|_, _| 5., &reach, 113, false);
        assert_eq!(plain.wire.len(), 3 * 3 * 4 * 6);
        // A pole on the road drops its spans with it.
        let drawn = build(&wired, &flat, &|e, _| if e < 40. { 0. } else { 5. }, &reach, 113, false);
        assert!(drawn.wire.is_empty());
    }

    #[test]
    fn concrete_medium_voltage_poles_carry_a_steel_t_arm_and_three_wires() {
        // A concrete pole with three wires (medium voltage): a square shaft, a square-section steel T arm with
        // a porcelain pin insulator at each end (0.1 m in) and one on the head, three wires a span from their tips.
        let mut set = set();
        for p in &mut set.poles {
            (p.concrete, p.bundle) = (Some(true), Some(false));
        }
        let drawn = build(&set, &flat, &|_, _| 5., &|_, _| 50., 113, false);
        // Four square shafts of 8 faces; no wood or plain steel; a 12-face square bar and three insulators
        // (6 sides capped: 24 faces each) a pole; three wires of four tubes of six faces a span.
        assert_eq!((drawn.concrete.len(), drawn.pole.len(), drawn.pole_uv.len(), drawn.steel.len()), (4 * 8, 0, 0, 0));
        assert_eq!((drawn.mv_steel.len(), drawn.porcelain.len()), (4 * 12, 4 * 3 * 24));
        assert_eq!(drawn.wire.len(), 3 * 3 * 4 * 6);
        // Textured builds draw the same flat steel arm (only wooden shafts and arms take the pole atlas).
        let tex = build(&set, &flat, &|_, _| 5., &|_, _| 50., 113, true);
        assert!((tex.pole_uv.is_empty(), tex.mv_steel.len()) == (true, drawn.mv_steel.len()));
        // The outer wires hang 0.8 m out at the arm's height plus the insulator, the middle one on the head.
        let tops: Vec<f64> = drawn.wire.iter().flat_map(|t| t.pos).map(|p| p[2]).filter(|&z| z > 107.).collect();
        assert!(!tops.is_empty() && tops.iter().all(|&z| z <= 108.3), "{tops:?}");
    }

    #[test]
    fn a_square_bar_has_flats_up_and_to_the_sides() {
        let mut out = Vec::new();
        bar(&mut out, [0., 0., 0.], [2., 0., 0.], 0.05, None);
        assert_eq!(out.len(), 12);
        // The six faces look the right ways: two triangles each along the bar and square across it.
        let mut normals: Vec<[f64; 3]> = out.iter().map(|t| t.normal[0].map(f64::from)).collect();
        normals.sort_by(|a, b| a.partial_cmp(b).expect("normal"));
        let dirs = [[1., 0., 0.], [-1., 0., 0.], [0., 1., 0.], [0., -1., 0.], [0., 0., 1.], [0., 0., -1.]];
        for d in dirs {
            let n = normals.iter().filter(|n| d[0] * n[0] + d[1] * n[1] + d[2] * n[2] > 0.99).count();
            assert_eq!(n, 2, "{normals:?}");
        }
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut zs = Vec::new();
        for t in &out {
            for p in t.pos {
                xs.push(p[0]);
                ys.push(p[1]);
                zs.push(p[2]);
            }
        }
        let span = |v: &[f64]| v.iter().fold(0f64, |a, &b| a.max(b)) - v.iter().fold(f64::MAX, |a, &b| a.min(b));
        assert!((span(&xs) - 2.).abs() < 1e-9 && (span(&ys) - 0.1).abs() < 1e-9 && (span(&zs) - 0.1).abs() < 1e-9);
    }

    #[test]
    fn a_pole_on_the_road_is_dropped() {
        let drawn = build(&set(), &flat, &|e, _| if e < 40. { 0. } else { 5. }, &|_, _| 5., 113, false);
        assert_eq!(drawn.pole.len(), 2 * (16 + 8));
        assert!(drawn.wire.len() == 3 * 4 * 6);
    }

    #[test]
    fn every_face_looks_outward() {
        let drawn = build(&set(), &flat, &|_, _| 5., &|_, _| 5., 113, false);
        for t in drawn.pole.iter().chain(&drawn.collision) {
            let (c, n) = (t.normal(), t.normal[0].map(f64::from));
            assert!(c[0] * n[0] + c[1] * n[1] + c[2] * n[2] < -0.99, "{t:?}");
        }
    }

    #[test]
    fn a_pylon_has_legs_arms_and_collision_when_near() {
        let pylon = Pylon { e: 0., n: 0., height: 50., axis: [1., 0.], base: 7., arms: vec![(35., 19.), (50., 11.)] };
        let set = Set { pylons: vec![pylon], ..Set::default() };
        let far = build(&set, &flat, &|_, _| 50., &|_, _| 50., 113, false);
        assert!(far.collision.is_empty() && far.steel.len() > 400 && far.steel.len() < 3000, "{}", far.steel.len());
        let near = build(&set, &flat, &|_, _| 50., &|_, _| 8., 113, false);
        assert!(!near.collision.is_empty());
        let wide = far.steel.iter().flat_map(|t| t.pos).map(|p| p[1].abs()).fold(0., f64::max);
        assert!((wide - 19.).abs() < 1., "{wide}");
    }
}

//! Roadside props a driver reads the road by, drawn as flat-colour parts (no textures): village name boards, give-way and stop
//! signs, benches, waste baskets, post boxes and bollards from OSM nodes (`osm::fetch_furniture`), red and white chevron boards
//! from a short list read off the onboard video (`--props`), and lamp heads on the LiDAR's poles inside villages.
//! The video shows no straw bales or anti-cut furniture, so none is made (`notes/track-maker.md`).
//! A prop stands at least [`CLEARANCE`] m outside the paved strip (one mapped on the road is moved out, one deeper than 2 m
//! in is dropped); its post, bench, box or basket collides on the ground surface id, a board does not (it is above a bumper).
use crate::barriers::settle;
use crate::deck::{quad, P};
use crate::lines::tube;
use crate::osm::{Furniture, Node};
use crate::poles::Pole;
use rbr_btb_writer::geometry::Triangle;

/// A prop stands at least this far (m) outside the paved strip.
pub const CLEARANCE: f64 = 1.0;
/// A pole is given a lamp when this many buildings stand within [`VILLAGE`] m of it.
const BUILDINGS: usize = 4;
const VILLAGE: f64 = 35.;
/// ... and it stands within this distance (m) of the road.
const LAMP_REACH: f64 = 15.;
const UV: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

/// A prop to place.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub kind: Kind,
    pub e: f64,
    pub n: f64,
    /// The direction the front looks along, else back along the road.
    pub face: Option<[f64; 2]>,
}

/// What `--props` asks for: the mapped nodes and the chevron boards as `(route distance m, the driver turns right)`.
#[derive(Default)]
pub struct Input {
    pub nodes: Vec<Node>,
    pub chevrons: Vec<(f64, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Furniture(Furniture),
    /// A chevron board whose arrow points to the driver's right (`true`) or left.
    Chevron(bool),
}

/// The drawn faces by colour and the collision faces.
#[derive(Default)]
pub struct Drawn {
    pub white: Vec<Triangle>,
    pub red: Vec<Triangle>,
    pub black: Vec<Triangle>,
    pub steel: Vec<Triangle>,
    pub wood: Vec<Triangle>,
    pub collision: Vec<Triangle>,
    /// The props placed, and the lamps.
    pub placed: Vec<Kind>,
    pub lamps: usize,
}

/// What the props stand on: `ground(e, n)` the height, `clear` the distance outside the paved strip, `reach` the distance to
/// the driveline, `travel` the unit direction of travel at a point, `wall` the collision surface id.
pub struct Context<'a> {
    pub ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    pub clear: &'a dyn Fn(f64, f64) -> f64,
    pub reach: &'a dyn Fn(f64, f64) -> f64,
    pub travel: &'a dyn Fn(f64, f64) -> [f64; 2],
    pub wall: u32,
}

/// The specs of the mapped nodes.
pub fn specs(nodes: &[Node]) -> Vec<Spec> {
    nodes.iter().map(|n| Spec { kind: Kind::Furniture(n.kind), e: n.e, n: n.n, face: None }).collect()
}

fn lift(p: P, d: [f64; 2], k: f64, z: f64) -> P {
    [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + z]
}

/// A front-facing rectangle `x0..x1` (to the viewer's right) by `y0..y1` (up) over `foot`, `off` m towards the viewer.
fn board(out: &mut Vec<Triangle>, foot: P, r: [f64; 2], f: [f64; 2], x: [f64; 2], y: [f64; 2], off: f64) {
    poly(out, foot, r, f, &[[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]], off);
}

/// A convex polygon (viewer's right, up) over `foot`, fanned, its front towards `f`.
fn poly(out: &mut Vec<Triangle>, foot: P, r: [f64; 2], f: [f64; 2], pts: &[[f64; 2]], off: f64) {
    let at = |q: [f64; 2]| {
        let base = lift(foot, f, off, q[1]);
        [base[0] + r[0] * q[0], base[1] + r[1] * q[0], base[2]]
    };
    let normal = [f[0], f[1], 0.];
    for i in 1..pts.len() - 1 {
        let c = [at(pts[0]), at(pts[i]), at(pts[i + 1])];
        let flat = quad([c[0], c[1], c[2], c[2]], UV, normal, None)[0];
        out.push(flat);
    }
}

fn cuboid(out: &mut Vec<Triangle>, foot: P, r: [f64; 2], f: [f64; 2], half: [f64; 2], top: f64, material: Option<u32>) {
    let c = |sx: f64, sy: f64, z: f64| {
        [
            foot[0] + r[0] * half[0] * sx + f[0] * half[1] * sy,
            foot[1] + r[1] * half[0] * sx + f[1] * half[1] * sy,
            foot[2] + z,
        ]
    };
    let ring = |z: f64| [c(-1., -1., z), c(1., -1., z), c(1., 1., z), c(-1., 1., z)];
    let (lo, hi) = (ring(-0.1), ring(top));
    for i in 0..4 {
        let j = (i + 1) % 4;
        let mid = [(lo[i][0] + lo[j][0]) / 2. - foot[0], (lo[i][1] + lo[j][1]) / 2. - foot[1], 0.];
        out.extend(quad([lo[i], lo[j], hi[j], hi[i]], UV, mid, material));
    }
    out.extend(quad(hi, UV, [0., 0., 1.], material));
}

fn post(out: &mut Vec<Triangle>, foot: P, height: f64, radius: f64, material: Option<u32>) {
    tube(
        out,
        [foot[0], foot[1], foot[2] - 0.15],
        [foot[0], foot[1], foot[2] + height],
        radius,
        radius,
        4,
        material.is_some(),
        material,
    );
}

/// A regular polygon of `sides` and `radius` about `(0, 0)`, the first corner up.
fn ngon(sides: usize, radius: f64) -> Vec<[f64; 2]> {
    (0..sides)
        .map(|i| {
            let a = std::f64::consts::TAU * (i as f64 + 0.5) / sides as f64;
            [radius * a.sin(), radius * a.cos()]
        })
        .collect()
}

fn centre(pts: &[[f64; 2]], at: [f64; 2], scale: f64) -> Vec<[f64; 2]> {
    pts.iter().map(|p| [at[0] + p[0] * scale, at[1] + p[1] * scale]).collect()
}

/// A sign plate of 2.2 m post: the front pieces are drawn by `front(centre height)`, the back is grey steel.
fn plate(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], half: [f64; 2], high: f64, collide: Option<u32>) {
    post(&mut d.steel, p, high, 0.035, None);
    if let Some(m) = collide {
        post(&mut d.collision, p, high, 0.06, Some(m));
    }
    let back = [-f[0], -f[1]];
    let ry = [-r[0], -r[1]];
    board(&mut d.steel, p, ry, back, [-half[0], half[0]], [high - 2. * half[1], high], 0.045);
}

fn furniture(d: &mut Drawn, kind: Furniture, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>) {
    match kind {
        Furniture::CityLimit => {
            let h = [0.45, 0.3];
            plate(d, p, r, f, h, 2.3, wall);
            let y = [2.3 - 2. * h[1], 2.3];
            board(&mut d.black, p, r, f, [-h[0], h[0]], y, 0.05);
            board(&mut d.white, p, r, f, [-h[0] + 0.04, h[0] - 0.04], [y[0] + 0.04, y[1] - 0.04], 0.055);
        }
        Furniture::GiveWay => {
            plate(d, p, r, f, [0.45, 0.4], 2.2, wall);
            let tri = |s: f64, y: f64| centre(&[[-0.5, 0.29], [0.5, 0.29], [0., -0.58]], [0., y], s);
            poly(&mut d.red, p, r, f, &tri(0.9, 1.9), 0.05);
            poly(&mut d.white, p, r, f, &tri(0.5, 1.95), 0.055);
        }
        Furniture::Stop => {
            plate(d, p, r, f, [0.4, 0.4], 2.2, wall);
            let oct = ngon(8, 0.45);
            poly(&mut d.red, p, r, f, &centre(&oct, [0., 1.8], 1.), 0.05);
            board(&mut d.white, p, r, f, [-0.28, 0.28], [1.75, 1.85], 0.055);
        }
        Furniture::Bench => {
            cuboid(&mut d.wood, p, r, f, [0.8, 0.22], 0.45, None);
            cuboid(&mut d.wood, lift(p, f, -0.2, 0.), r, f, [0.8, 0.03], 0.9, None);
            if let Some(m) = wall {
                cuboid(&mut d.collision, p, r, f, [0.8, 0.25], 0.9, Some(m));
            }
        }
        Furniture::WasteBasket => {
            post(&mut d.steel, p, 0.9, 0.2, None);
            if let Some(m) = wall {
                post(&mut d.collision, p, 0.9, 0.2, Some(m));
            }
        }
        Furniture::PostBox => {
            cuboid(&mut d.red, p, r, f, [0.2, 0.2], 1.1, None);
            if let Some(m) = wall {
                cuboid(&mut d.collision, p, r, f, [0.2, 0.2], 1.1, Some(m));
            }
        }
        Furniture::Bollard => {
            post(&mut d.white, p, 0.9, 0.08, None);
            if let Some(m) = wall {
                post(&mut d.collision, p, 0.9, 0.08, Some(m));
            }
        }
    }
}

/// A chevron board on two posts: a red 0.8 x 0.5 m plate, a white arrow on it pointing to the viewer's right (or left).
fn chevron(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], right: bool, wall: Option<u32>) {
    for x in [-0.28, 0.28] {
        let foot = [p[0] + r[0] * x, p[1] + r[1] * x, p[2]];
        post(&mut d.steel, foot, 1.5, 0.03, None);
        if let Some(m) = wall {
            post(&mut d.collision, foot, 1.5, 0.05, Some(m));
        }
    }
    let (x, y) = ([-0.4, 0.4], [0.9, 1.4]);
    board(&mut d.white, p, r, f, [x[0] - 0.03, x[1] + 0.03], [y[0] - 0.03, y[1] + 0.03], 0.04);
    board(&mut d.red, p, r, f, x, y, 0.045);
    let s = if right { 1. } else { -1. };
    let (tip, back, mid, half) = (0.2 * s, -0.2 * s, 1.15, 0.2);
    let arm =
        |sy: f64| [[back, mid + sy * half], [tip, mid], [tip - 0.09 * s, mid], [back - 0.09 * s, mid + sy * half]];
    for sy in [1., -1.] {
        let mut a = arm(sy);
        if !right {
            a.reverse();
        }
        poly(&mut d.white, p, r, f, &a, 0.05);
    }
}

/// `p` moved out of the paved strip to [`CLEARANCE`] m (the distance field is not a true one: a few steps), `None` when it
/// is too deep in or does not get there.
fn out_of_road(mut p: [f64; 2], clear: &dyn Fn(f64, f64) -> f64) -> Option<[f64; 2]> {
    for _ in 0..8 {
        if clear(p[0], p[1]) >= CLEARANCE - 0.05 {
            return Some(p);
        }
        p = settle(p, clear, CLEARANCE)?;
    }
    (clear(p[0], p[1]) >= CLEARANCE - 0.05).then_some(p)
}

/// The props of `specs` and the lamps on `poles` among `footprints` (building outlines).
pub fn build(specs: &[Spec], poles: &[Pole], footprints: &[Vec<[f64; 2]>], ctx: &Context) -> Drawn {
    let mut d = Drawn::default();
    for s in specs {
        let Some(q) = out_of_road([s.e, s.n], ctx.clear) else { continue };
        let Some(z) = (ctx.ground)(q[0], q[1]) else { continue };
        // The front looks at the driver; the viewer's right is then the driver's right.
        let f = s.face.unwrap_or_else(|| {
            let t = (ctx.travel)(q[0], q[1]);
            [-t[0], -t[1]]
        });
        let r = [-f[1], f[0]];
        let p = [q[0], q[1], z];
        let wall = ((ctx.reach)(q[0], q[1]) <= crate::lines::COLLIDE_REACH).then_some(ctx.wall);
        d.placed.push(s.kind);
        match s.kind {
            Kind::Furniture(k) => furniture(&mut d, k, p, r, f, wall),
            Kind::Chevron(right) => chevron(&mut d, p, r, f, right, wall),
        }
    }
    let centroids: Vec<[f64; 2]> = footprints
        .iter()
        .filter(|f| !f.is_empty())
        .map(|f| {
            let k = f.len() as f64;
            [f.iter().map(|p| p[0]).sum::<f64>() / k, f.iter().map(|p| p[1]).sum::<f64>() / k]
        })
        .collect();
    for pole in poles.iter().filter(|p| (ctx.reach)(p.e, p.n) <= LAMP_REACH) {
        let houses = centroids.iter().filter(|c| (c[0] - pole.e).hypot(c[1] - pole.n) <= VILLAGE).count();
        let Some(z) = (ctx.ground)(pole.e, pole.n) else { continue };
        if houses < BUILDINGS || (ctx.clear)(pole.e, pole.n) < 0.5 {
            continue;
        }
        // An arm of 1.3 m over the road with a lamp box hanging at its end.
        let t = (ctx.travel)(pole.e, pole.n);
        let side = {
            let g = [
                (ctx.clear)(pole.e + 0.5, pole.n) - (ctx.clear)(pole.e - 0.5, pole.n),
                (ctx.clear)(pole.e, pole.n + 0.5) - (ctx.clear)(pole.e, pole.n - 0.5),
            ];
            let l = g[0].hypot(g[1]).max(1e-9);
            [-g[0] / l, -g[1] / l]
        };
        let top = z + pole.height + 0.2 - 0.35;
        let (a, b) = ([pole.e, pole.n, top], [pole.e + side[0] * 1.3, pole.n + side[1] * 1.3, top + 0.15]);
        d.lamps += 1;
        tube(&mut d.steel, a, b, 0.04, 0.03, 4, false, None);
        cuboid(&mut d.steel, [b[0], b[1], b[2] - 0.12], [t[1], -t[0]], [-t[0], -t[1]], [0.14, 0.3], 0.1, None);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_: f64, _: f64) -> Option<f64> {
        Some(10.)
    }

    fn context<'a>(clear: &'a dyn Fn(f64, f64) -> f64, reach: &'a dyn Fn(f64, f64) -> f64) -> Context<'a> {
        Context { ground: &flat, clear, reach, travel: &|_, _| [1., 0.], wall: 7 }
    }

    fn spec(kind: Furniture, e: f64, n: f64) -> Spec {
        Spec { kind: Kind::Furniture(kind), e, n, face: None }
    }

    #[test]
    fn a_sign_on_the_road_is_moved_out_and_one_deep_in_is_left_out() {
        // The paved strip covers |n| < 3.
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let near = |_: f64, n: f64| n.abs();
        let ctx = context(&clear, &near);
        let kept = build(&[spec(Furniture::GiveWay, 0., 2.)], &[], &[], &ctx);
        assert!(!kept.red.is_empty() && !kept.collision.is_empty());
        assert!(kept.collision.iter().all(|t| t.pos.iter().all(|p| p[1].abs() >= 3.9)));
        let dropped = build(&[spec(Furniture::GiveWay, 0., 0.)], &[], &[], &ctx);
        assert!(dropped.red.is_empty() && dropped.collision.is_empty());
    }

    #[test]
    fn boards_do_not_collide_far_from_the_road_and_posts_do_near_it() {
        let clear = |_: f64, n: f64| n - 3.;
        let (near, far) = (|_: f64, n: f64| n, |_: f64, _: f64| 50.);
        let spec = [spec(Furniture::CityLimit, 0., 6.)];
        assert!(!build(&spec, &[], &[], &context(&clear, &near)).collision.is_empty());
        assert!(build(&spec, &[], &[], &context(&clear, &far)).collision.is_empty());
    }

    #[test]
    fn lamps_go_on_poles_among_houses_only() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let ctx = context(&clear, &near);
        let pole = Pole { e: 0., n: 6., height: 8. };
        let houses: Vec<Vec<[f64; 2]>> = (0..BUILDINGS).map(|i| vec![[i as f64 * 5., 20.]]).collect();
        assert!(!build(&[], &[pole], &houses, &ctx).steel.is_empty());
        assert!(build(&[], &[pole], &houses[..BUILDINGS - 1], &ctx).steel.is_empty());
    }

    #[test]
    fn a_chevron_has_two_posts_a_plate_and_an_arrow() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let d =
            build(&[Spec { kind: Kind::Chevron(true), e: 0., n: 5., face: None }], &[], &[], &context(&clear, &near));
        assert_eq!(d.red.len(), 2);
        assert_eq!(d.white.len(), 2 + 2 * 2);
        assert!(!d.collision.is_empty());
    }
}

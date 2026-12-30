//! Where the rescue helicopter lands and the way it comes in (ours), physics axes (z up). Deterministic: the same
//! stage, car place and seed give the same flight.
//!
//! The search walks rings round the car, nearest first, each started at a seeded angle, and takes the first spot that
//! passes [`Spot::check`]: the collision ground under it, near the car's height, flat over the skids and level enough
//! under the rotor's disc; nothing standing in the disc (the collision mesh probed down and across, the `.trk`'s
//! trees and poles, the stage's foliage drawn without collision, people); clear of the road by
//! [`ROAD_CLEARANCE`] from the driveline. Then a way in ([`plan`]): the camera stands between the site and the car
//! seeing the site, and the helicopter comes from beyond the site, turned by a seeded side, along a path the collision
//! mesh does not cross, its cruise height lifted over the ground under the path. When no spot off the road passes,
//! the road itself is searched (the retail one landed on the road at the car); when none passes, it lands on the
//! driveline ahead of the car ([`Tier::Fallback`]).

use super::flight::{self, Flight};
use crate::stage_probe::StageProbe;
use glam::{Vec2, Vec3};
use std::collections::HashMap;

/// The rings' radii round the car, metres, and the spots on each.
const RINGS: [f32; 9] = [20.0, 25.0, 31.0, 38.0, 46.0, 55.0, 65.0, 77.0, 90.0];
const SPOTS: usize = 24;
/// The site's ground within these of the car's height, metres (below, above).
const BELOW: f32 = 15.0;
const ABOVE: f32 = 10.0;
/// The skids' footprint: ground within [`FLAT`] of the site's at this radius, its normal within [`STEEP`] of up.
const SKIDS: f32 = 2.0;
const FLAT: f32 = 0.35;
const STEEP: f32 = 0.985; // cos 10 degrees
/// The rotor's disc and the room round it, metres: the ground there within [`DISC_RISE`] of the site's.
const DISC: f32 = 6.0;
const DISC_RISE: f32 = 1.2;
/// Room from the driveline (5.1 m of rotor, about 3.5 m of half road), and from a person, metres.
pub const ROAD_CLEARANCE: f32 = 10.0;
const PERSON: f32 = 1.0;
/// The camera stands this far from the site, 1.8 m up, and this far from the car at least.
const EYE: [f32; 2] = [20.0, 60.0];
const EYE_CAR: f32 = 6.0;
const EYE_LIFT: f32 = 1.8;
/// The cruise height over the site, metres: at least this, and this over the ground under the path.
const CRUISE: f32 = 45.0;
const CRUISE_CLEARANCE: f32 = 25.0;
const CRUISE_MOST: f32 = 150.0;
/// The path is checked every this many seconds, at these heights over the skids (the cabin, the rotor).
const PATH_STEP: f32 = 0.25;
const PATH_HEIGHTS: [f32; 2] = [1.0, 3.6];
/// The ways in tried: turns from straight on (the helicopter flying at the camera), degrees.
const TURNS: [f32; 9] = [35.0, -35.0, 0.0, 70.0, -70.0, 105.0, -105.0, 140.0, -140.0];
/// The fallback lands on the driveline this far ahead of the car, metres.
const AHEAD: f32 = 35.0;

/// How the site was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Off the road, every check passed.
    Clear,
    /// On the road (no spot off it passed), every other check passed.
    Road,
    /// Nothing passed: on the driveline ahead of the car.
    Fallback,
}

/// The landing: the flight, where the camera stands, how the site was found and why the spots before it failed.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub flight: Flight,
    /// The helicam's eye, physics axes.
    pub eye: Vec3,
    pub tier: Tier,
    pub rejected: Vec<(&'static str, u32)>,
}

/// Foliage the stage draws without collision (alpha-tested faces: bushes, tree crowns, the long cards of a forest's
/// edge, cut-out fences), by 1 m square, physics axes: the lowest and highest point of its faces over each square.
#[derive(Debug, Default, Clone)]
pub struct Cover(HashMap<(i32, i32), (f32, f32)>);

impl Cover {
    /// The faces are sampled this far apart, metres.
    const STEP: f32 = 0.5;

    /// The foliage of `meshes` (stage axes) within `reach` metres of `centre` (physics axes), leaving out mesh
    /// indices in `skip`.
    pub fn near(meshes: &[crate::stage::Mesh], skip: &[usize], centre: Vec3, reach: f32) -> Cover {
        let (lo, hi) = (centre.truncate() - Vec2::splat(reach), centre.truncate() + Vec2::splat(reach));
        let mut cover = HashMap::new();
        for (k, mesh) in meshes.iter().enumerate() {
            if mesh.layer == crate::stage::Layer::Sky || skip.contains(&k) {
                continue;
            }
            // Stage axes: x and z across, y up.
            if let Some(b) = mesh.bounds {
                let (a, c) = (b.center - b.half_extent, b.center + b.half_extent);
                if a.x > hi.x || c.x < lo.x || a.z > hi.y || c.z < lo.y {
                    continue;
                }
            }
            for draw in mesh.draws.iter().filter(|d| d.state.alpha_ref.is_some() && d.state.depth_write) {
                let Some(indices) = mesh.indices.get(draw.indices.clone()) else { continue };
                for tri in indices.chunks_exact(3) {
                    let at = |k: usize| mesh.vertices.get(tri[k] as usize).map(|v| Vec3::from(v.position));
                    let (Some(a), Some(b), Some(c)) = (at(0), at(1), at(2)) else { continue };
                    let (tlo, thi) = (a.min(b).min(c), a.max(b).max(c));
                    if thi.x < lo.x || tlo.x > hi.x || thi.z < lo.y || tlo.z > hi.y {
                        continue;
                    }
                    // Sampled over its face: a long card along a forest's edge covers its own squares only.
                    let n = ((a.distance(b).max(b.distance(c)).max(c.distance(a)) / Self::STEP).ceil() as usize).max(1);
                    for i in 0..=n {
                        for j in 0..=n - i {
                            let p = a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32);
                            let e = cover.entry((p.x.floor() as i32, p.z.floor() as i32)).or_insert((p.y, p.y));
                            *e = (e.0.min(p.y), e.1.max(p.y));
                        }
                    }
                }
            }
        }
        Cover(cover)
    }

    /// Whether foliage stands within `radius` of `p` between heights `low` and `high`.
    fn within(&self, p: Vec2, radius: f32, low: f32, high: f32) -> bool {
        let r = radius.ceil() as i32 + 1;
        let (x0, y0) = (p.x.floor() as i32, p.y.floor() as i32);
        (x0 - r..=x0 + r).any(|x| {
            (y0 - r..=y0 + r).any(|y| {
                let middle = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                middle.distance(p) <= radius + 0.71
                    && self.0.get(&(x, y)).is_some_and(|&(lo, hi)| lo < high && hi > low)
            })
        })
    }
}

/// The ground and what stands on it round `centre` (physics axes) within `reach` metres, as one probe: the collision
/// mesh's triangles and the stage's drawn faces (opaque, solid, near or always drawn; both sides, as their winding is
/// the draw's, not the collision's), leaving out mesh indices in `skip`; with `cut_out`, the alpha-tested ones too
/// (foliage and fences, all of each face). The retail collision mesh reaches a few metres off the road; the drawn
/// ground reaches the hills.
pub fn local_probe(
    meshes: &[crate::stage::Mesh],
    skip: &[usize],
    collision: Option<&StageProbe>,
    (centre, reach): (Vec3, f32),
    cut_out: bool,
) -> StageProbe {
    let (lo, hi) = (centre - Vec3::new(reach, reach, 1e4), centre + Vec3::new(reach, reach, 1e4));
    let mut triangles = collision.map_or_else(Vec::new, |c| c.triangles_in(lo, hi, usize::MAX));
    let physics = |v: &crate::stage::Vertex| Vec3::new(v.position[0], v.position[2], v.position[1]);
    for (k, mesh) in meshes.iter().enumerate() {
        if mesh.layer != crate::stage::Layer::Solid || skip.contains(&k) {
            continue;
        }
        if let Some(b) = mesh.bounds {
            let (a, c) = (b.center - b.half_extent, b.center + b.half_extent);
            if a.x > hi.x || c.x < lo.x || a.z > hi.y || c.z < lo.y {
                continue;
            }
        }
        let drawn = |d: &&crate::stage::Draw| {
            (cut_out || d.state.alpha_ref.is_none())
                && !d.state.blend
                && d.state.depth_write
                && !matches!(d.lod, crate::stage::Lod::Far | crate::stage::Lod::Close)
        };
        for draw in mesh.draws.iter().filter(drawn) {
            let Some(indices) = mesh.indices.get(draw.indices.clone()) else { continue };
            for tri in indices.chunks_exact(3) {
                let at = |k: usize| mesh.vertices.get(tri[k] as usize).map(physics);
                let (Some(a), Some(b), Some(c)) = (at(0), at(1), at(2)) else { continue };
                let (tlo, thi) = (a.min(b).min(c), a.max(b).max(c));
                if thi.x < lo.x || tlo.x > hi.x || thi.y < lo.y || tlo.y > hi.y {
                    continue;
                }
                triangles.extend([[a, b, c], [a, c, b]]);
            }
        }
    }
    StageProbe::from_triangles(&triangles)
}

/// What the search reads of the stage round the car, physics axes.
pub struct Ground<'a> {
    pub probe: &'a StageProbe,
    /// The driveline's points (empty when the stage has none to read).
    pub road: &'a [Vec3],
    pub cover: &'a Cover,
    /// The `.trk`'s trees and poles.
    pub posts: &'a [crate::roadside::Post],
    /// People standing on the stage (the characters' places).
    pub people: &'a [Vec3],
}

/// The ground under `p`: its height and normal, probed from well above `around` to well below.
fn ground(probe: &StageProbe, p: Vec2, around: f32) -> Option<(f32, Vec3)> {
    let hit = probe.segment(p.extend(around + 60.0), p.extend(around - 60.0))?;
    Some((hit.point.z, hit.normal))
}

/// The horizontal distance from `p` to the polyline `road`.
fn road_distance(road: &[Vec3], p: Vec2) -> f32 {
    road.windows(2)
        .map(|w| {
            let (a, b) = (w[0].truncate(), w[1].truncate());
            let ab = b - a;
            let t =
                if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            p.distance(a + ab * t)
        })
        .fold(f32::INFINITY, f32::min)
}

/// A spot checked for a landing.
struct Spot;

impl Spot {
    /// The ground at `p` (its height and normal) when the helicopter may land there; else why not.
    fn check(g: &Ground<'_>, p: Vec2, car: Vec3, on_road: bool) -> Result<(f32, Vec3), &'static str> {
        if !on_road && !g.road.is_empty() && road_distance(g.road, p) < ROAD_CLEARANCE {
            return Err("road");
        }
        let (h, n) = ground(g.probe, p, car.z).ok_or("no ground")?;
        if !(car.z - BELOW..=car.z + ABOVE).contains(&h) {
            return Err("height");
        }
        if n.z < STEEP {
            return Err("steep");
        }
        let ring = |r: f32, k: usize, of: usize| {
            let a = k as f32 * std::f32::consts::TAU / of as f32;
            p + Vec2::new(a.cos(), a.sin()) * r
        };
        for k in 0..8 {
            let (hk, nk) = ground(g.probe, ring(SKIDS, k, 8), h).ok_or("skids off the ground")?;
            if (hk - h).abs() > FLAT || nk.z < STEEP {
                return Err("skids not flat");
            }
        }
        if g.people.iter().any(|q| q.truncate().distance(p) < DISC + PERSON) {
            return Err("people");
        }
        if g.posts.iter().any(|q| q.at.distance(p) < DISC + q.radius && q.top > h + 0.3 && q.bottom < h + 6.0) {
            return Err("post");
        }
        if g.cover.within(p, DISC, h + 0.4, h + 6.0) {
            return Err("foliage");
        }
        for k in 0..16 {
            let q = ring(if k % 2 == 0 { DISC } else { 0.55 * DISC }, k, 16);
            // Down onto the disc: the first face met is the ground, near the site's height (not a roof's edge).
            let top = g.probe.segment(q.extend(h + 40.0), q.extend(h - 5.0)).map(|hit| hit.point.z);
            if top.is_none_or(|z| (z - h).abs() > DISC_RISE) {
                return Err("disc");
            }
            // Across it, both ways (the faces of a trunk or a wall look out).
            for lift in [2.2, 4.0] {
                let (a, b) = (p.extend(h + lift), q.extend(h + lift));
                if g.probe.segment(a, b).is_some() || g.probe.segment(b, a).is_some() {
                    return Err("across the disc");
                }
            }
        }
        Ok((h, n))
    }
}

/// The site, the camera and the way in for a car at `car` with the road along `along` (unit, horizontal), from
/// `seed`.
pub fn plan(g: &Ground<'_>, car: Vec3, along: Vec2, seed: u32) -> Plan {
    let along = along.try_normalize().unwrap_or(Vec2::X);
    let turn = mix(seed) as f32 / u32::MAX as f32 * std::f32::consts::TAU;
    let side = if mix(seed ^ 0x5bd1_e995) & 1 == 0 { 1.0 } else { -1.0 };
    let phase = mix(seed ^ 0x2545_f491) as f32 / u32::MAX as f32 * std::f32::consts::TAU;
    let mut rejected = std::collections::BTreeMap::new();
    for (on_road, tier) in [(false, Tier::Clear), (true, Tier::Road)] {
        for &r in &RINGS {
            for k in 0..SPOTS {
                let a = turn + k as f32 * std::f32::consts::TAU / SPOTS as f32;
                let p = car.truncate() + Vec2::new(a.cos(), a.sin()) * r;
                let (h, normal) = match Spot::check(g, p, car, on_road) {
                    Ok(found) => found,
                    Err(why) => {
                        *rejected.entry(why).or_insert(0) += 1;
                        continue;
                    }
                };
                let site = p.extend(h);
                match way_in(g, site, normal, car, side, phase) {
                    Ok((flight, eye)) => return Plan { flight, eye, tier, rejected: rejected.into_iter().collect() },
                    Err(why) => *rejected.entry(why).or_insert(0) += 1,
                }
            }
        }
    }
    let mut plan = fallback(g, car, along, phase);
    plan.rejected = rejected.into_iter().collect();
    plan
}

/// The camera and the way in for `site`, when some way passes.
fn way_in(
    g: &Ground<'_>,
    site: Vec3,
    normal: Vec3,
    car: Vec3,
    side: f32,
    phase: f32,
) -> Result<(Flight, Vec3), &'static str> {
    let to_car = (car - site).truncate();
    let toward = to_car.try_normalize().ok_or("at the car")?;
    let eye = eye(g, site, car, toward, to_car.length()).ok_or("no camera")?;
    let beyond = -toward;
    for turn in TURNS {
        let from = Vec2::from_angle(side * turn.to_radians()).rotate(beyond);
        let mut flight = Flight { site, normal, from, cruise: CRUISE, phase };
        flight.cruise = cruise(g, &flight);
        if clear_path(g, &flight) && sees_landing(g, eye, &flight) {
            return Ok((flight, eye));
        }
    }
    Err("no way in")
}

/// The camera's eye, 1.8 m over the ground, seeing the site: on the road as the retail camera stood, the driveline's
/// point nearest the car first (not within [`EYE_CAR`] of it) among those [`EYE`] from the site; else on the ground
/// toward the car from the site.
fn eye(g: &Ground<'_>, site: Vec3, car: Vec3, toward: Vec2, car_distance: f32) -> Option<Vec3> {
    let sees = |eye: Vec3| sight(g, eye, site + Vec3::Z * 2.0);
    let lifted = |p: Vec2| ground(g.probe, p, site.z).map(|(h, _)| p.extend(h + EYE_LIFT));
    let mut road: Vec<Vec2> = g.road.iter().map(|p| p.truncate()).collect();
    road.sort_by(|a, b| a.distance(car.truncate()).total_cmp(&b.distance(car.truncate())));
    let on_road = road
        .into_iter()
        .filter(|p| p.distance(car.truncate()) > EYE_CAR && (EYE[0]..=EYE[1]).contains(&p.distance(site.truncate())))
        .filter_map(lifted)
        .find(|&eye| sees(eye));
    on_road.or_else(|| {
        let back = (car_distance + 6.0).clamp(EYE[0], EYE[1]);
        [0.0f32, 20.0, -20.0, 40.0, -40.0]
            .into_iter()
            .filter_map(|turn| lifted(site.truncate() + Vec2::from_angle(turn.to_radians()).rotate(toward) * back))
            .find(|&eye| sees(eye))
    })
}

/// Whether `b` is seen from `a`: neither the probe's faces nor the foliage between.
fn sight(g: &Ground<'_>, a: Vec3, b: Vec3) -> bool {
    let steps = (a.distance(b) as usize).max(1);
    g.probe.segment(a, b).is_none()
        && (1..steps).all(|k| {
            let p = a.lerp(b, k as f32 / steps as f32);
            !g.cover.within(p.truncate(), 0.0, p.z - 0.1, p.z + 0.1)
        })
}

/// The cruise height that keeps the path over the ground under it before the descent.
fn cruise(g: &Ground<'_>, flight: &Flight) -> f32 {
    let mut cruise = CRUISE;
    let mut t = 0.0;
    while t < flight::LAND {
        let share = flight::height_share(t);
        if share < 0.3 {
            break;
        }
        let p = flight.site.truncate() + flight.from * flight::remaining(t);
        if let Some((h, _)) = ground(g.probe, p, flight.site.z + 100.0) {
            cruise = cruise.max((h - flight.site.z + CRUISE_CLEARANCE) / share);
        }
        t += 1.0;
    }
    cruise.min(CRUISE_MOST)
}

/// Whether the collision mesh crosses none of the path.
fn clear_path(g: &Ground<'_>, flight: &Flight) -> bool {
    let steps = (flight::LAND / PATH_STEP) as usize;
    (0..steps).all(|k| {
        let (a, b) = (flight.position(k as f32 * PATH_STEP), flight.position((k + 1) as f32 * PATH_STEP));
        // The last step ends on the ground: only its rotor's height.
        PATH_HEIGHTS.iter().filter(|&&lift| k + 1 < steps || lift > 2.0).all(|&lift| {
            let up = Vec3::Z * lift;
            g.probe.segment(a + up, b + up).is_none()
        })
    })
}

/// Whether the eye sees the helicopter coming down.
fn sees_landing(g: &Ground<'_>, eye: Vec3, flight: &Flight) -> bool {
    [12.0, 15.0, 18.0].iter().all(|&t| sight(g, eye, flight.position(t) + Vec3::Z * 1.5))
}

/// On the driveline ahead of the car (or along its way), on the ground there when there is some.
fn fallback(g: &Ground<'_>, car: Vec3, along: Vec2, phase: f32) -> Plan {
    let p = car.truncate() + along * AHEAD;
    let (h, normal) = ground(g.probe, p, car.z).unwrap_or((car.z - 0.5, Vec3::Z));
    let site = p.extend(h);
    let flight = Flight { site, normal, from: along, cruise: CRUISE, phase };
    let flight = Flight { cruise: cruise(g, &flight), ..flight };
    Plan { flight, eye: car + Vec3::Z * EYE_LIFT, tier: Tier::Fallback, rejected: Vec::new() }
}

/// A small integer hash for the seeded picks (ours).
pub fn mix(x: u32) -> u32 {
    let x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    let x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat square of ground at height 0, `half` metres each way; its faces look up.
    fn flat(half: f32) -> Vec<[Vec3; 3]> {
        let (a, b, c, d) = (
            Vec3::new(-half, -half, 0.0),
            Vec3::new(half, -half, 0.0),
            Vec3::new(half, half, 0.0),
            Vec3::new(-half, half, 0.0),
        );
        vec![[a, c, b], [a, d, c]]
    }

    /// A closed box from `lo` to `hi`, its faces looking out.
    fn block(lo: Vec3, hi: Vec3) -> Vec<[Vec3; 3]> {
        let c = |x: bool, y: bool, z: bool| {
            Vec3::new(if x { hi.x } else { lo.x }, if y { hi.y } else { lo.y }, if z { hi.z } else { lo.z })
        };
        // Each face as two triangles wound so that (v2 - v0) x (v1 - v0) looks out.
        let quad = |a: Vec3, b: Vec3, cc: Vec3, d: Vec3, out: Vec3| {
            let n = (cc - a).cross(b - a);
            if n.dot(out) > 0.0 {
                vec![[a, b, cc], [a, cc, d]]
            } else {
                vec![[a, cc, b], [a, d, cc]]
            }
        };
        [
            quad(
                c(false, false, false),
                c(false, true, false),
                c(false, true, true),
                c(false, false, true),
                Vec3::NEG_X,
            ),
            quad(c(true, false, false), c(true, true, false), c(true, true, true), c(true, false, true), Vec3::X),
            quad(
                c(false, false, false),
                c(true, false, false),
                c(true, false, true),
                c(false, false, true),
                Vec3::NEG_Y,
            ),
            quad(c(false, true, false), c(true, true, false), c(true, true, true), c(false, true, true), Vec3::Y),
            quad(c(false, false, true), c(true, false, true), c(true, true, true), c(false, true, true), Vec3::Z),
        ]
        .concat()
    }

    fn road() -> Vec<Vec3> {
        (-60..=60).map(|k| Vec3::new(k as f32 * 10.0, 0.0, 0.0)).collect()
    }

    fn plan_on(triangles: &[[Vec3; 3]], people: &[Vec3], seed: u32) -> Plan {
        plan_with(triangles, people, &[], seed)
    }

    fn plan_with(triangles: &[[Vec3; 3]], people: &[Vec3], posts: &[crate::roadside::Post], seed: u32) -> Plan {
        let probe = StageProbe::from_triangles(triangles);
        let road = road();
        let g = Ground { probe: &probe, road: &road, cover: &Cover::default(), posts, people };
        plan(&g, Vec3::new(0.0, 0.0, 0.3), Vec2::X, seed)
    }

    #[test]
    fn it_lands_off_the_road_near_the_car_the_same_for_a_seed() {
        let ground = flat(1000.0);
        let a = plan_on(&ground, &[], 7);
        assert_eq!(a.tier, Tier::Clear);
        let site = a.flight.site;
        assert!(site.y.abs() >= ROAD_CLEARANCE && site.truncate().length() <= RINGS[0] + 0.01, "{site}");
        assert_eq!(site.z, 0.0);
        assert_eq!(plan_on(&ground, &[], 7), a);
        assert_ne!(plan_on(&ground, &[], 8).flight.site, site);
        // The eye stands on the road (y = 0), off the car and at a camera's distance from the site; the helicopter
        // comes from beyond the site, away from the car.
        let eye = a.eye.truncate();
        assert!(eye.y.abs() < 1e-3 && eye.length() > EYE_CAR, "{eye}");
        assert!((EYE[0]..=EYE[1]).contains(&eye.distance(site.truncate())), "{eye}");
        let toward = (Vec3::new(0.0, 0.0, 0.3) - site).truncate().normalize();
        assert!(a.flight.from.dot(toward) < 0.0);
    }

    #[test]
    fn it_keeps_off_a_block_and_people() {
        let ground = flat(1000.0);
        let free = plan_on(&ground, &[], 3).flight.site;
        // A shed where it would land, then a person there.
        let shed = block(free - Vec3::new(2.0, 2.0, 0.0), free + Vec3::new(2.0, 2.0, 3.0));
        let moved = plan_on(&[ground.clone(), shed].concat(), &[], 3).flight.site;
        assert!(moved.distance(free) > DISC, "{moved} {free}");
        let person = free + Vec3::new(3.0, 0.0, 0.0);
        let away = plan_on(&ground, &[person], 3).flight.site;
        assert!(away.distance(person) >= DISC + PERSON, "{away} {person}");
    }

    #[test]
    fn it_lands_on_the_road_in_a_forest() {
        // Trees from 7 m off the road's middle, every 4 m.
        let tree = |x: i32, y: i32| crate::roadside::Post {
            at: Vec2::new(x as f32 * 4.0, y as f32 * 4.0 + 7.0f32.copysign(y as f32)),
            radius: 0.3,
            bottom: 0.0,
            top: 15.0,
            hardness: 1.0,
            ..Default::default()
        };
        let forest: Vec<_> = (-40..=40).flat_map(|x| (-30..=30).filter(|&y| y != 0).map(move |y| tree(x, y))).collect();
        let a = plan_with(&flat(1000.0), &[], &forest, 1);
        assert_eq!(a.tier, Tier::Road);
        assert!(a.flight.site.y.abs() < 4.0, "{}", a.flight.site);
        // No ground at all: ahead of the car.
        let none = plan_on(&[], &[], 1);
        assert_eq!(none.tier, Tier::Fallback);
        assert_eq!(none.flight.site.truncate(), Vec2::new(AHEAD, 0.0));
    }

    #[test]
    fn foliage_keeps_it_off() {
        let mut cover = Cover::default();
        cover.0.insert((3, 3), (0.5, 4.0));
        assert!(cover.within(Vec2::new(0.0, 0.0), DISC, 0.4, 6.0));
        assert!(!cover.within(Vec2::new(-10.0, 0.0), DISC, 0.4, 6.0));
        assert!(!cover.within(Vec2::new(0.0, 0.0), DISC, 5.0, 6.0));
    }
}

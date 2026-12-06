//! Root flare for trunks that leave the model straight into the ground (the "pole in the soil" look): the lowest metre of a
//! solid part is subdivided and its radius swells towards the ground in a few buttresses, normals tilted to follow.

use rbr_btb_writer::trees::SourcePart;
use std::collections::HashMap;

/// Bump when [`root_flare`] changes (the cached models carry it in their stamp).
pub const VERSION: u32 = 7;
/// The flare reaches this many trunk radii up (clamped to [`ZONE_MIN`], [`ZONE_MAX`] m); buttresses reach 1.4 times that.
const ZONE_RADII: f64 = 4.;
/// ... and at least this share of the tree's height: the foot sink (up to 12 % of it) buries the zone's lower part.
const ZONE_SHARE: f64 = 0.16;
const ZONE_MIN: f64 = 1.0;
const ZONE_MAX: f64 = 1.6;
/// The foot sink buries the lowest ~0.3 m of a trunk, so the zone starts higher than the ground shows.
/// The trunk's radius gain at the very base (lobes scale it down between buttresses).
const GAIN: f64 = 1.;
const LOBES: usize = 5;
/// Edges longer than this (m) inside the zone are split.
const EDGE: f64 = 0.2;
const ROUNDS: usize = 4;
/// A model whose base already spreads this far past the trunk keeps its own roots.
const FLARED: f32 = 1.3;
/// A base narrower than this share of the trunk's radius is a taper to be filled out.
const TAPERED: f32 = 0.85;
/// A taper is filled out only this far (m) above the lowest vertex.
const HELD_TOP: f64 = 0.8;
/// Vertices further out than this many trunk radii (twigs, roots, branches) are left alone.
const REACH: f32 = 1.3;
const VERTEX_LIMIT: usize = 60_000;

type V3 = [f32; 3];

/// The `q` quantile of `v` (at least `least` values): the trunk's own radius, low enough to skip branches.
fn quantile(v: &mut [f32], q: f32, least: usize) -> Option<f32> {
    (v.len() >= least).then(|| *v.select_nth_unstable_by(((v.len() - 1) as f32 * q) as usize, f32::total_cmp).1)
}

/// The radius factor at metres `y` above the base, angle `a`: 1 above the zone.
struct Flare {
    zone: f64,
    phase: f64,
}

impl Flare {
    fn lobe(&self, a: f64) -> f64 {
        let step = std::f64::consts::TAU / LOBES as f64;
        let mut best: f64 = 0.;
        for k in 0..LOBES {
            // Uneven spacing from the phase: lobes do not sit on a regular star.
            let at = self.phase + step * k as f64 + 0.35 * step * (self.phase * 7. + k as f64 * 2.3).sin();
            let d = (a - at + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            best = best.max((-(d / 0.3).powi(2)).exp());
        }
        best
    }

    fn top(&self, a: f64) -> f64 {
        self.zone * (0.7 + 0.7 * self.lobe(a))
    }

    /// Radius multiplier.
    fn factor(&self, y: f64, a: f64) -> f64 {
        let top = self.top(a);
        if y >= top {
            return 1.;
        }
        1. + GAIN * (0.3 + 0.7 * self.lobe(a)) * (1. - y / top).powf(2.)
    }
}

/// The middle of the points' extent across (its 10th to 90th percentile: roots and twigs do not pull it).
fn middle<'a>(points: impl IntoIterator<Item = &'a V3> + Clone) -> [f32; 2] {
    let mid = |k: usize| {
        let mut v: Vec<f32> = points.clone().into_iter().map(|p| p[k]).collect();
        v.sort_unstable_by(f32::total_cmp);
        let at = |q: f32| v[((v.len() - 1) as f32 * q) as usize];
        (at(0.1) + at(0.9)) / 2.
    };
    [mid(0), mid(2)]
}

/// Where a model's base is measured: its solid parts, the lowest solid vertex's height, metres per unit across and up,
/// and the trunk's axis at the foot.
struct Frame {
    solid: Vec<usize>,
    y0: f32,
    side: f32,
    up: f32,
    centre: [f32; 2],
}

impl Frame {
    fn of(parts: &[SourcePart], width: f64, height: f64, cut_out: &dyn Fn(&SourcePart) -> bool) -> Option<Frame> {
        let points = || parts.iter().flat_map(|p| p.positions.iter());
        let across = points().fold(1e-6f32, |r, p| r.max(p[0].abs()).max(p[2].abs()));
        let (y0, y1) = points().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        let side = width as f32 / (2. * across);
        let up = height as f32 / (y1 - y0).max(1e-6);
        let solid: Vec<usize> = (0..parts.len()).filter(|&i| !cut_out(&parts[i])).collect();
        // Heights are from the lowest solid vertex: a model's lowest point can be a twig or a ground disc under the trunk.
        let y0 = solid.iter().flat_map(|&i| parts[i].positions.iter()).fold(f32::MAX, |l, p| l.min(p[1]));
        if y0 == f32::MAX {
            return None;
        }
        let low = |hi: f32| -> Vec<V3> {
            solid.iter().flat_map(|&i| parts[i].positions.iter()).filter(|p| ((p[1] - y0) * up) < hi).copied().collect()
        };
        // The trunk's own axis: the models of a pack do not all stand on their node's origin.
        let mut foot = low(0.5);
        if foot.len() < 4 {
            foot = low(1.0);
        }
        if foot.len() < 4 {
            return None;
        }
        Some(Frame { solid, y0, side, up, centre: middle(&foot) })
    }

    /// Metres from the axis, and up from the lowest solid vertex.
    fn radius(&self, p: &V3) -> f32 {
        (p[0] - self.centre[0]).hypot(p[2] - self.centre[1]) * self.side
    }
    fn y(&self, p: &V3) -> f32 {
        (p[1] - self.y0) * self.up
    }

    /// The solid vertices between `lo` and `hi` m up.
    fn band<'a>(&'a self, parts: &'a [SourcePart], lo: f32, hi: f32) -> impl Iterator<Item = &'a V3> + 'a {
        self.solid.iter().flat_map(move |&i| parts[i].positions.iter()).filter(move |p| (lo..hi).contains(&self.y(p)))
    }
}

/// Swells the base of the unit-fit `parts` (a `width` by `height` m tree, axis at x = z = 0) in place, if it is a straight
/// pole there. Run after the broadleaves' pinch.
pub fn root_flare(parts: &mut [SourcePart], width: f64, height: f64, cut_out: &dyn Fn(&SourcePart) -> bool) {
    let Some(frame) = Frame::of(parts, width, height, cut_out) else { return };
    let Frame { solid, y0, side, up, centre } = frame;
    let radius = |p: &V3| (p[0] - centre[0]).hypot(p[2] - centre[1]) * side;
    let rows = |lo: f32, hi: f32| -> Vec<f32> {
        solid
            .iter()
            .flat_map(|&i| parts[i].positions.iter())
            .filter(|p| (lo..hi).contains(&((p[1] - y0) * up)))
            .map(radius)
            .filter(|r| *r > 0.02)
            .collect()
    };
    let trunk = quantile(&mut rows(0.4, 1.6), 0.25, 6);
    let base = quantile(&mut rows(0.3, 0.7), 0.5, 4).or_else(|| quantile(&mut rows(0.2, 1.0), 0.5, 4));
    let Some(trunk) = trunk else { return };
    if base.is_some_and(|b| b > FLARED * trunk) {
        return;
    }
    // A trunk that tapers to a point or a cap at the ground (low-poly birches) is first held to its full radius.
    let tapered = base.is_none_or(|b| b < TAPERED * trunk);
    let flare = Flare {
        zone: (ZONE_RADII * f64::from(trunk)).max(ZONE_SHARE * height).clamp(ZONE_MIN, ZONE_MAX),
        phase: f64::from(trunk * 977.).fract() * std::f64::consts::TAU,
    };
    let reach = REACH * trunk;
    let ceiling = flare.zone * 1.4;
    for &i in &solid {
        let part = &mut parts[i];
        for _ in 0..ROUNDS {
            subdivide(part, (side, up, y0), centre, ceiling as f32, reach);
        }
        for (p, n) in part.positions.iter_mut().zip(part.normals.iter_mut()) {
            let (r, y) = (radius(p), f64::from((p[1] - y0) * up));
            if r > reach || r < 0.02 || y >= ceiling {
                continue;
            }
            let a = f64::from(p[2] - centre[1]).atan2(f64::from(p[0] - centre[0]));
            let f = flare.factor(y, a);
            let held = if tapered && y < HELD_TOP { f64::from((trunk / r).max(1.)) } else { 1. };
            // The outline's slope going down tilts the normal up.
            let slope = (flare.factor(y, a) - flare.factor(y + 0.05, a)) * f64::from(r) / 0.05;
            let h = n[0].hypot(n[2]);
            n[1] += slope as f32 * h;
            let len = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            *n = n.map(|v| v / len);
            let k = (f * held) as f32;
            p[0] = centre[0] + (p[0] - centre[0]) * k;
            p[2] = centre[1] + (p[2] - centre[1]) * k;
        }
    }
}

/// Stilt roots: a base whose roots stand out as separate legs far past the trunk, with ground showing between them (the
/// petiolate oak's: about its foot the trunk is 1.4 m at 2-4 m up, its roots 4.0 m at 0.3-1.2 m, in 13 of 24 directions;
/// it drew as a trunk on claws at Theux s570 and s4475). Measured: the base's median radius over [`STILT_SPREAD`] trunk
/// radii and its vertices in fewer than [`STILT_SECTORS`] of 24 directions. Of the Chevron tree set's 17 broadleaf models
/// only the petiolate oak is one; the scanned flares (black poplar, red oaks: 2.7-3.4 radii) are closed, in all 24.
const STILT_SPREAD: f32 = 2.;
const STILT_SECTORS: usize = 20;
/// Heights (m) of the base and the trunk the test measures.
const STILT_BASE: (f32, f32) = (0.3, 1.2);
const STILT_TRUNK: (f32, f32) = (2., 4.);
/// The pull: whole up to the trunk band, fading out across it; a root ends at most this many trunk radii past the trunk.
const STILT_REACH: f32 = 0.25;

/// Pulls stilt roots (see [`STILT_SPREAD`]) in towards the trunk of the unit-fit `parts` (a `width` by `height` m tree) so
/// the trunk meets the ground as a flared trunk: a vertex `d` past the trunk's radius `t` moves to `t + 0.25 t tanh(d /
/// 0.25 t)` (order kept, at most 1.25 t) about the trunk's axis at 2-4 m (the petiolate's stands 1.7 m off its foot's
/// middle), fully below 2 m, not at all from 4 m. Whether the base was such; nothing moves
/// otherwise. Run instead of the pinch and the flare.
pub fn pull_stilts(parts: &mut [SourcePart], width: f64, height: f64, cut_out: &dyn Fn(&SourcePart) -> bool) -> bool {
    let Some(mut frame) = Frame::of(parts, width, height, cut_out) else { return false };
    let trunk = |frame: &Frame| {
        let mut r: Vec<f32> = frame.band(parts, STILT_TRUNK.0, STILT_TRUNK.1).map(|p| frame.radius(p)).collect();
        quantile(&mut r, 0.25, 8)
    };
    let Some(about_foot) = trunk(&frame) else { return false };
    let base: Vec<&V3> = frame.band(parts, STILT_BASE.0, STILT_BASE.1).collect();
    let mut radii: Vec<f32> = base.iter().map(|p| frame.radius(p)).collect();
    let Some(spread) = quantile(&mut radii, 0.5, 8) else { return false };
    let mut sectors = [false; 24];
    for p in &base {
        let a = (p[2] - frame.centre[1]).atan2(p[0] - frame.centre[0]);
        sectors[(((a + std::f32::consts::PI) / std::f32::consts::TAU * 24.) as usize).min(23)] = true;
    }
    if spread <= STILT_SPREAD * about_foot || sectors.iter().filter(|&&s| s).count() >= STILT_SECTORS {
        return false;
    }
    // The pull is about the trunk's own axis: a foot on legs has no middle of its own.
    frame.centre = middle(&frame.band(parts, STILT_TRUNK.0, STILT_TRUNK.1).copied().collect::<Vec<_>>());
    let Some(trunk) = trunk(&frame) else { return false };
    let reach = STILT_REACH * trunk;
    for &i in &frame.solid {
        for p in parts[i].positions.iter_mut() {
            let (r, y) = (frame.radius(p), frame.y(p));
            if r <= trunk || y >= STILT_TRUNK.1 {
                continue;
            }
            let t = ((y - STILT_TRUNK.0) / (STILT_TRUNK.1 - STILT_TRUNK.0)).clamp(0., 1.);
            let w = 1. - t * t * (3. - 2. * t);
            let pulled = trunk + reach * ((r - trunk) / reach).tanh();
            let k = (r + w * (pulled - r)) / r;
            p[0] = frame.centre[0] + (p[0] - frame.centre[0]) * k;
            p[2] = frame.centre[1] + (p[2] - frame.centre[1]) * k;
        }
    }
    true
}

/// Splits the triangles' edges longer than [`EDGE`] m that start under `ceiling` m (and whose ends are within `reach`):
/// edges decide, so neighbours stay watertight.
fn subdivide(part: &mut SourcePart, (side, up, y0): (f32, f32, f32), centre: [f32; 2], ceiling: f32, reach: f32) {
    let metres = |p: V3| [(p[0] - centre[0]) * side, (p[1] - y0) * up, (p[2] - centre[1]) * side];
    let split = |part: &SourcePart, a: u16, b: u16| {
        let (pa, pb) = (metres(part.positions[a as usize]), metres(part.positions[b as usize]));
        let len = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
        len > EDGE as f32 && pa[1].min(pb[1]) < ceiling && pa[0].hypot(pa[2]) < reach && pb[0].hypot(pb[2]) < reach
    };
    let mut mids: HashMap<(u16, u16), u16> = HashMap::new();
    let mut out: Vec<u16> = Vec::with_capacity(part.indices.len());
    let mut mid = |part: &mut SourcePart, a: u16, b: u16| -> Option<u16> {
        let key = (a.min(b), a.max(b));
        if let Some(&m) = mids.get(&key) {
            return Some(m);
        }
        if part.positions.len() >= VERTEX_LIMIT {
            return None;
        }
        let (i, j) = (a as usize, b as usize);
        let avg = |u: V3, v: V3| [(u[0] + v[0]) / 2., (u[1] + v[1]) / 2., (u[2] + v[2]) / 2.];
        let n = avg(part.normals[i], part.normals[j]);
        let len = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        part.positions.push(avg(part.positions[i], part.positions[j]));
        part.normals.push(n.map(|v| v / len));
        let (u, v) = (part.uvs[i], part.uvs[j]);
        part.uvs.push([(u[0] + v[0]) / 2., (u[1] + v[1]) / 2.]);
        let m = (part.positions.len() - 1) as u16;
        mids.insert(key, m);
        Some(m)
    };
    for t in std::mem::take(&mut part.indices).chunks_exact(3) {
        let (a, b, c) = (t[0], t[1], t[2]);
        let want = [split(part, a, b), split(part, b, c), split(part, c, a)];
        let m = [
            if want[0] { mid(part, a, b) } else { None },
            if want[1] { mid(part, b, c) } else { None },
            if want[2] { mid(part, c, a) } else { None },
        ];
        let v = [a, b, c];
        match (m[0], m[1], m[2]) {
            (None, None, None) => out.extend([a, b, c]),
            (Some(ab), Some(bc), Some(ca)) => out.extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]),
            // One edge split: the triangle fans round the new vertex.
            _ => {
                let k = (0..3).find(|&k| m[k].is_some() && m[(k + 1) % 3].is_none() && m[(k + 2) % 3].is_none());
                if let Some(k) = k {
                    let x = m[k].unwrap_or(v[k]);
                    out.extend([v[k], x, v[(k + 2) % 3], x, v[(k + 1) % 3], v[(k + 2) % 3]]);
                } else {
                    // Two edges split: the corner between them is cut off, the rest is two triangles.
                    let k = (0..3).find(|&k| m[k].is_none()).unwrap_or(0);
                    // Edge k is whole; the corner opposite it is v[(k + 2) % 3].
                    let corner = v[(k + 2) % 3];
                    let (p, q) = (m[(k + 1) % 3].unwrap_or(v[(k + 1) % 3]), m[(k + 2) % 3].unwrap_or(corner));
                    out.extend([corner, q, p, v[k], v[(k + 1) % 3], p, v[k], p, q]);
                }
            }
        }
    }
    part.indices = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tube of radius 0.3 m, 6 m tall, 12 sides, in a unit space of 0.6 m width (its widest point is x = 0.15).
    fn tube() -> SourcePart {
        tube_of(12)
    }

    fn tube_of(sides: usize) -> SourcePart {
        let rings = 13usize;
        let mut part =
            SourcePart { positions: vec![], normals: vec![], uvs: vec![], indices: vec![], albedo: None, cut: None };
        for r in 0..rings {
            for s in 0..sides {
                let a = std::f32::consts::TAU * s as f32 / sides as f32;
                part.positions.push([0.15 * a.cos(), r as f32 / (rings - 1) as f32, 0.15 * a.sin()]);
                part.normals.push([a.cos(), 0., a.sin()]);
                part.uvs.push([s as f32 / sides as f32, r as f32]);
            }
        }
        for r in 0..rings - 1 {
            for s in 0..sides {
                let (a, b) = ((r * sides + s) as u16, (r * sides + (s + 1) % sides) as u16);
                let (c, d) = (a + sides as u16, b + sides as u16);
                part.indices.extend([a, b, c, b, d, c]);
            }
        }
        part
    }

    #[test]
    fn a_pole_swells_at_its_base_and_stays_closed() {
        let mut parts = [tube()];
        // Unit x of 0.15 is 0.3 m.
        let before = parts[0].indices.len();
        root_flare(&mut parts, 0.6, 6., &|_| false);
        let p = &parts[0];
        assert!(p.indices.len() > before);
        let r = |v: &V3| v[0].hypot(v[2]) * 2.;
        let base = p.positions.iter().filter(|v| v[1] < 0.01).map(r).fold(0f32, f32::max);
        assert!(base > 0.45, "{base}");
        let high = p.positions.iter().filter(|v| v[1] * 6. > 3.0).map(r).fold(0f32, f32::max);
        let worst = p.positions.iter().filter(|v| v[1] * 6. > 3.0).max_by(|a, b| r(a).total_cmp(&r(b)));
        assert!((high - 0.3).abs() < 1e-3, "{high} {worst:?}");
        assert_eq!(p.positions.len(), p.normals.len());
        assert!(p.indices.iter().all(|&i| (i as usize) < p.positions.len()));
        // No degenerate triangles from the splits.
        assert!(p.indices.chunks(3).all(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]));
    }

    #[test]
    fn stilt_roots_are_pulled_in_and_a_closed_flare_is_not() {
        // The tube (0.3 m, rings 0.5 m apart) on eight legs splayed out from its lowest metre, in 12 directions.
        let mut part = tube();
        for (k, v) in part.positions.iter_mut().enumerate() {
            let (ring, side) = (k / 12, k % 12);
            if ring < 3 {
                let out = if side % 3 != 2 { 1. + 6. * (3 - ring) as f32 / 3. } else { 1. };
                v[0] *= out;
                v[2] *= out;
            }
        }
        // The model's width is its widest extent's: still 2 m to the unit.
        let width =
            |p: &SourcePart| 4. * f64::from(p.positions.iter().fold(0f32, |m, v| m.max(v[0].abs()).max(v[2].abs())));
        let mut parts = [part.clone()];
        assert!(pull_stilts(&mut parts, width(&part), 6., &|_| false));
        // Every root ends within 1.25 trunk radii (0.375 m), the trunk above 2 m is as it was.
        let r = |v: &V3| v[0].hypot(v[2]) * 2.;
        let widest = parts[0].positions.iter().map(r).fold(0f32, f32::max);
        assert!(widest <= 0.375 + 1e-3, "{widest}");
        let high = |p: &SourcePart| p.positions.iter().filter(|v| v[1] * 6. >= 2.).copied().collect::<Vec<_>>();
        assert_eq!(high(&parts[0]), high(&part));
        assert_eq!(parts[0].indices, part.indices);
        // A closed flare (the base three times the trunk all round, 24 sides) and a straight pole stay as they are.
        let mut closed = tube_of(24);
        closed.positions.iter_mut().filter(|v| v[1] < 0.2).for_each(|v| (v[0], v[2]) = (v[0] * 3., v[2] * 3.));
        for p in [closed, tube_of(24)] {
            let mut parts = [p.clone()];
            assert!(!pull_stilts(&mut parts, width(&p), 6., &|_| false));
            assert_eq!(parts[0].positions, p.positions);
        }
    }

    #[test]
    fn a_flared_base_is_left_alone() {
        let mut part = tube();
        for v in part.positions.iter_mut().filter(|v| v[1] < 0.1) {
            v[0] *= 2.;
            v[2] *= 2.;
        }
        let before = part.positions.clone();
        let mut parts = [part];
        root_flare(&mut parts, 0.6, 6., &|_| false);
        assert_eq!(parts[0].positions, before);
    }
}

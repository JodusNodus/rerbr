//! Root flare for trunks that leave the model straight into the ground (the "pole in the soil" look): the lowest metre of a
//! solid part is subdivided and its radius swells towards the ground in a few buttresses, normals tilted to follow.

use rbr_btb_writer::trees::SourcePart;
use std::collections::HashMap;

/// Bump when [`root_flare`] changes (the cached models carry it in their stamp).
pub const VERSION: u32 = 1;
/// The flare reaches this many trunk radii up (clamped to [`ZONE_MIN`], [`ZONE_MAX`] m); buttresses reach 1.4 times that.
const ZONE_RADII: f64 = 2.5;
const ZONE_MIN: f64 = 0.5;
const ZONE_MAX: f64 = 1.2;
/// The trunk's radius gain at the very base (lobes scale it down between buttresses).
const GAIN: f64 = 1.1;
const LOBES: usize = 5;
/// Edges longer than this (m) inside the zone are split.
const EDGE: f64 = 0.2;
const ROUNDS: usize = 3;
/// A model whose base already spreads this far past the trunk keeps its own roots.
const FLARED: f32 = 1.35;
/// Vertices further out than this many trunk radii (twigs, roots, branches) are left alone.
const REACH: f32 = 1.3;
const VERTEX_LIMIT: usize = 60_000;

type V3 = [f32; 3];

fn median(v: &mut [f32]) -> Option<f32> {
    (v.len() >= 8).then(|| *v.select_nth_unstable_by(v.len() / 2, f32::total_cmp).1)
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
        1. + GAIN * (0.3 + 0.7 * self.lobe(a)) * (1. - y / top).powf(2.2)
    }
}

/// Swells the base of the unit-fit `parts` (a `width` by `height` m tree, axis at x = z = 0) in place, if it is a straight
/// pole there. Run after the broadleaves' pinch.
pub fn root_flare(parts: &mut [SourcePart], width: f64, height: f64, cut_out: &dyn Fn(&SourcePart) -> bool) {
    let points = || parts.iter().flat_map(|p| p.positions.iter());
    let across = points().fold(1e-6f32, |r, p| r.max(p[0].abs()).max(p[2].abs()));
    let (y0, y1) = points().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    let side = width as f32 / (2. * across);
    let up = height as f32 / (y1 - y0).max(1e-6);
    let solid: Vec<usize> = (0..parts.len()).filter(|&i| !cut_out(&parts[i])).collect();
    let rows = |lo: f32, hi: f32| -> Vec<f32> {
        solid
            .iter()
            .flat_map(|&i| parts[i].positions.iter())
            .filter(|p| (lo..hi).contains(&((p[1] - y0) * up)))
            .map(|p| p[0].hypot(p[2]) * side)
            .filter(|r| *r > 0.02)
            .collect()
    };
    let Some(trunk) = median(&mut rows(1.0, 3.0)) else { return };
    let Some(base) = median(&mut rows(0., 0.3)) else { return };
    if base > FLARED * trunk {
        return;
    }
    let flare = Flare {
        zone: (ZONE_RADII * f64::from(trunk)).clamp(ZONE_MIN, ZONE_MAX),
        phase: f64::from(trunk * 977.).fract() * std::f64::consts::TAU,
    };
    let reach = REACH * trunk;
    let ceiling = flare.zone * 1.4;
    for &i in &solid {
        let part = &mut parts[i];
        for _ in 0..ROUNDS {
            subdivide(part, side, up, y0, ceiling as f32, reach);
        }
        for (p, n) in part.positions.iter_mut().zip(part.normals.iter_mut()) {
            let (r, y) = (p[0].hypot(p[2]) * side, f64::from((p[1] - y0) * up));
            if r > reach || r < 0.02 || y >= ceiling {
                continue;
            }
            let a = f64::from(p[2]).atan2(f64::from(p[0]));
            let f = flare.factor(y, a);
            // The outline's slope going down tilts the normal up.
            let slope = (flare.factor(y, a) - flare.factor(y + 0.05, a)) * f64::from(r) / 0.05;
            let h = n[0].hypot(n[2]);
            n[1] += slope as f32 * h;
            let len = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            *n = n.map(|v| v / len);
            p[0] *= f as f32;
            p[2] *= f as f32;
        }
    }
}

/// Splits the triangles' edges longer than [`EDGE`] m that start under `ceiling` m (and whose ends are within `reach`):
/// edges decide, so neighbours stay watertight.
fn subdivide(part: &mut SourcePart, side: f32, up: f32, y0: f32, ceiling: f32, reach: f32) {
    let metres = |p: V3| [p[0] * side, (p[1] - y0) * up, p[2] * side];
    let split = |part: &SourcePart, a: u16, b: u16| {
        let (pa, pb) = (metres(part.positions[a as usize]), metres(part.positions[b as usize]));
        let len = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
        len > EDGE as f32
            && pa[1].min(pb[1]) < ceiling
            && pa[0].hypot(pa[2]) < reach
            && pb[0].hypot(pb[2]) < reach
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

    /// A tube of radius 0.3 m, 6 m tall, 12 sides, in a unit space of 4 m width.
    fn tube() -> SourcePart {
        let (sides, rings) = (12usize, 13usize);
        let mut part = SourcePart { positions: vec![], normals: vec![], uvs: vec![], indices: vec![], albedo: None, cut: None };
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
        // 4 m wide, 6 m tall: unit x of 0.15 is 0.3 m.
        let before = parts[0].indices.len();
        root_flare(&mut parts, 4., 6., &|_| false);
        let p = &parts[0];
        assert!(p.indices.len() > before);
        let r = |v: &V3| v[0].hypot(v[2]) * 2.;
        let base = p.positions.iter().filter(|v| v[1] < 0.01).map(r).fold(0f32, f32::max);
        assert!(base > 0.45, "{base}");
        let high = p.positions.iter().filter(|v| v[1] * 6. > 3.0).map(r).fold(0f32, f32::max);
        assert!((high - 0.3).abs() < 1e-3, "{high}");
        assert_eq!(p.positions.len(), p.normals.len());
        assert!(p.indices.iter().all(|&i| (i as usize) < p.positions.len()));
        // No degenerate triangles from the splits.
        assert!(p.indices.chunks(3).all(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]));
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
        root_flare(&mut parts, 4., 6., &|_| false);
        assert_eq!(parts[0].positions, before);
    }
}

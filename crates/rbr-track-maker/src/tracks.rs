//! Unpaved ways drawn (`--yards osm` with `--ground-detail`): OSM's farm and forest tracks, unpaved service ways and
//! surfaced paths as ribbons on the ground, so a track is seen where the ortho shows only canopy or a blur. Grade 3-5
//! tracks (and dirt) are two worn wheel ruts with grass between; grade 1-2 and gravel are a pale stony strip. The
//! collision keeps the loose surface id `yards` gives; nothing here collides.
use crate::build::{ribbon, RIBBON_LIFT};
use crate::maths::smoothstep as smooth;
use crate::osm::Highway;
use rbr_btb_writer::geometry::{Grid, Triangle};
use rbr_btb_writer::road::Line;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ruts,
    Gravel,
}

/// An unpaved way to draw: the centre line every metre from the stage road outwards.
#[derive(Clone, Debug)]
pub struct Track {
    pub way: i64,
    pub kind: Kind,
    pub points: Vec<[f64; 2]>,
    pub width: f64,
}

/// Tracks are drawn this far from the stage line, metres.
pub const REACH: f64 = 80.;
/// A run shorter than this is not drawn, metres.
const SHORTEST: f64 = 8.;
/// A run that stays within this of the paved edge is not drawn, metres: where the way the stage follows lies off the
/// paved strip it drew as slabs of gravel along the road's side (Theux route 1176 m, 31 m long, and 1249 m).
const BESIDE: f64 = 3.5;
/// A run starts this far inside the paved edge, metres, at the point where its way crosses that line: the track's mouth
/// lies under the road's ribbon past the road texture's fade (0.6 m, `verge`). From the way's first point past it (a
/// metre apart) it started up to half a metre outside the edge, and with the fade a strip of the photo's grass lay
/// between the lane and the drive (Theux route 1242 m, the user's note 44). Its vertices that near the paved strip lie
/// [`SINK`] lower, under the road's ribbon.
const INSIDE: f64 = 1.;
const SINK: f64 = crate::build::RIBBON_LIFT / 2.;
/// A strip of ground narrower than this between a track and the paved edge is covered by the track, metres: a drive that
/// forks off at a shallow angle ran on beside the lane behind a sliver of grass (Theux route 1239 m; the user, 8 Dec 2026:
/// "road still doesn't connect fully"). The wedge at the mouth is its corner's ([`corner`]).
const SLIVER: f64 = 1.8;
/// Width at the road's mouth grows by [`FLARE`] over [`FLARE_LENGTH`]; the last [`TAPER_LENGTH`] metres narrow to [`TAPER`].
const FLARE: f64 = 0.8;
const FLARE_LENGTH: f64 = 6.;
const TAPER_LENGTH: f64 = 8.;
const TAPER: f64 = 0.5;
/// Metres per texture repeat along the ribbon (a whole number of the photo's tiles).
const PERIOD: f64 = 6.;
const TILE: f64 = 2.;
/// The width the textures' profiles are laid out for.
const NOMINAL: f64 = 3.5;

/// The look and width of `h`, `None` for a way not drawn here: paved ways (side roads), bridges, tunnels, and paths and
/// drives with no unpaved `surface` tag.
pub fn style(h: &Highway) -> Option<(Kind, f64)> {
    if h.bridge || h.tunnel || h.layer != 0 {
        return None;
    }
    let tagged = h.surface.as_deref().and_then(crate::yards::tagged);
    let paved = h.surface.as_deref().is_some_and(|s| tagged.is_none() && s != "grass");
    if paved {
        return None;
    }
    let of_tag = |id: u8| if id == crate::yards::GRAVEL { Kind::Gravel } else { Kind::Ruts };
    let (kind, width) = match h.class.as_str() {
        "track" => {
            let kind = match h.tracktype.as_deref() {
                Some("grade1" | "grade2") => Kind::Gravel,
                Some(_) => Kind::Ruts,
                None => tagged.map_or(Kind::Ruts, of_tag),
            };
            (kind, 3.5)
        }
        "service" => (tagged.map_or(Kind::Gravel, of_tag), 3.),
        "path" | "bridleway" | "cycleway" | "footway" => (of_tag(tagged?), 1.8),
        _ => return None,
    };
    Some((kind, h.width.map_or(width, |w| w.clamp(1.2, 6.))))
}

/// The tracks of `ways` within [`REACH`] of the stage `line`, each run starting [`INSIDE`] the paved edge (`edge(s, side)`:
/// its offset from the line at arc `s`, left of travel +1), the end nearer the road first. `skip` lists ways drawn as
/// side roads.
pub fn select(ways: &[Highway], skip: &[i64], line: &Line, edge: &dyn Fn(f64, f64) -> f64) -> Vec<Track> {
    let mut out = Vec::new();
    for h in ways.iter().filter(|h| !skip.contains(&h.id)) {
        let Some((kind, width)) = style(h) else { continue };
        let pts = crate::osmroads::dense(&h.line);
        let away: Vec<f64> = pts
            .iter()
            .map(|p| {
                let (s, d) = rbr_btb_writer::road::project(line, [p[0], p[1], 0.]);
                let (q, t) = line.sample(s);
                let left = t[0] * (p[1] - q[1]) - t[1] * (p[0] - q[0]) >= 0.;
                d - edge(s, if left { 1. } else { -1. }) + INSIDE
            })
            .collect();
        let mut k = 0;
        while k < pts.len() {
            if away[k] < 0. || away[k] > REACH {
                k += 1;
                continue;
            }
            let end = (k..pts.len()).find(|&j| away[j] < 0. || away[j] > REACH).unwrap_or(pts.len());
            let mut run: Vec<[f64; 2]> = pts[k..end].to_vec();
            // (from where the way crosses the line [`INSIDE`] the edge, on either end that comes from the road)
            let cross = |i: usize, j: usize| {
                let f = away[i] / (away[i] - away[j]);
                [pts[i][0] + (pts[j][0] - pts[i][0]) * f, pts[i][1] + (pts[j][1] - pts[i][1]) * f]
            };
            if k > 0 && away[k - 1] < 0. {
                run.insert(0, cross(k, k - 1));
            }
            if end < pts.len() && away[end] < 0. {
                run.push(cross(end - 1, end));
            }
            // A run that never leaves the road's side is the stage's own way wandering off the paved strip, not a track.
            let leaves = away[k..end].iter().any(|&a| a - INSIDE > BESIDE);
            if run.len() as f64 >= SHORTEST && leaves {
                if away[end - 1] < away[k] {
                    run.reverse();
                }
                out.push(Track { way: h.id, kind, points: run, width });
            }
            k = end;
        }
    }
    out
}

/// The ribbons of `tracks` on `grid`, one list per kind `(ruts, gravel)`; a track ends where the surface does.
/// `hint` is a height near the ground at a point, to pick the surface among overlapping ones; `clearance` how far a
/// point lies outside the stage road's paved strip (negative inside). `gravel_period`: the metres of a texture repeat
/// along a gravel strip when it is drawn with the road look's unpaved material (else the tracks' own [`PERIOD`]).
pub fn build(
    tracks: &[Track],
    grid: &Grid,
    hint: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    clearance: &(dyn Fn(f64, f64) -> f64 + Sync),
    gravel_period: Option<f64>,
) -> (Vec<Triangle>, Vec<Triangle>) {
    use rayon::prelude::*;
    // Each track is its own: drawn on every thread, taken in the list's order.
    let drawn: Vec<Vec<Triangle>> = tracks
        .par_iter()
        .map(|t| {
            let period = gravel_period.filter(|_| t.kind == Kind::Gravel).unwrap_or(PERIOD);
            let mut drawn = one(t, grid, hint, clearance, period);
            for p in drawn.iter_mut().flat_map(|t| t.pos.iter_mut()).filter(|p| clearance(p[0], p[1]) < 0.3) {
                p[2] -= SINK;
            }
            drawn
        })
        .collect();
    let (mut ruts, mut gravel) = (Vec::new(), Vec::new());
    for (t, drawn) in tracks.iter().zip(drawn) {
        match t.kind {
            Kind::Ruts => ruts.extend(drawn),
            Kind::Gravel => gravel.extend(drawn),
        }
    }
    (ruts, gravel)
}

fn one(
    t: &Track,
    grid: &Grid,
    hint: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    clearance: &(dyn Fn(f64, f64) -> f64 + Sync),
    period: f64,
) -> Vec<Triangle> {
    let mut points = Vec::with_capacity(t.points.len());
    let mut z = None;
    for p in &t.points {
        let guess = z.or_else(|| hint(p[0], p[1]));
        let Some(g) = guess else { break };
        match grid.ground(p[0], p[1], g).filter(|(h, _)| (h - g).abs() < 1.5) {
            Some((h, _)) => {
                z = Some(h);
                points.push([p[0], p[1], h]);
            }
            None => break,
        }
    }
    if (points.len() as f64) < SHORTEST {
        return Vec::new();
    }
    let n = points.len();
    let mut width: Vec<f64> = (0..n)
        .map(|i| {
            let flare = FLARE * (1. - i as f64 / FLARE_LENGTH).max(0.);
            let u = (1. - (n - 1 - i) as f64 / TAPER_LENGTH).max(0.);
            t.width * (1. + flare) * (1. - TAPER * u * u * (3. - 2. * u))
        })
        .collect();
    // Beside the road with under [`SLIVER`] m of ground between the two, the strip reaches the paved edge.
    let mut shifted = vec![0.; n];
    for i in 0..n {
        let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let left = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
        let p = points[i];
        let gap = clearance(p[0], p[1]) - width[i] / 2.;
        if gap > 0. && gap < SLIVER {
            let at = |k: f64| clearance(p[0] + left[0] * k, p[1] + left[1] * k);
            let toward = if at(0.5) < at(-0.5) { 1. } else { -1. };
            let extra = (gap + INSIDE) * smooth(SLIVER, SLIVER - 0.6, gap);
            width[i] += extra;
            shifted[i] = toward * extra / 2.;
        }
    }
    let z = points[0][2];
    let centre = Line::new(points, width);
    let shift = Line { width: shifted, ..centre.clone() };
    let mut drawn = ribbon(&centre, &shift, grid, period);
    // (the ribbon's winding: the corners take it)
    let up = drawn.first().is_none_or(|t| t.normal()[2] >= 0.);
    for (c, arc) in corners(t, clearance) {
        drawn.extend(corner(c, &arc, z, grid, period, up));
    }
    drawn
}

/// The corners of `t`'s mouth ([`corner`]) where it starts at the road: each its point on the road's edge and the arc.
pub fn corners(t: &Track, clearance: &(dyn Fn(f64, f64) -> f64 + Sync)) -> Vec<([f64; 2], Vec<[f64; 2]>)> {
    let (Some(&first), Some(&q)) = (t.points.first(), t.points.get(4)) else { return Vec::new() };
    if clearance(first[0], first[1]) >= 1. {
        return Vec::new();
    }
    let l = (q[0] - first[0]).hypot(q[1] - first[1]).max(1e-9);
    let dir = [(q[0] - first[0]) / l, (q[1] - first[1]) / l];
    let half = t.width * (1. + FLARE) / 2.;
    [1., -1.].into_iter().filter_map(|side| outline(first, dir, half, side, clearance)).collect()
}

/// Radius of a mouth's corner, metres, and the most either of its arms runs along the two edges.
const CORNER: f64 = 3.;
const CORNER_ARM: f64 = 12.;
/// Metres the corner's stone fades out over at its rim (the gravel texture's fade over a 3 m strip).
const CORNER_FADE: f64 = 0.6;

/// The corner's outline on the `side` (left of the track +1) of a mouth at `start` heading `dir`, `half` wide: the
/// point where the track's edge leaves the road's, and the arc of radius [`CORNER`] tangent to both edges.
fn outline(
    start: [f64; 2],
    dir: [f64; 2],
    half: f64,
    side: f64,
    clearance: &(dyn Fn(f64, f64) -> f64 + Sync),
) -> Option<([f64; 2], Vec<[f64; 2]>)> {
    let left = [-dir[1] * side, dir[0] * side];
    let edge = |t: f64| [start[0] + left[0] * half + dir[0] * t, start[1] + left[1] * half + dir[1] * t];
    // Where the track's edge leaves the road: its last crossing of the paved edge.
    let ts: Vec<f64> = (0..=360).map(|k| -6. + f64::from(k) * 0.1).collect();
    let t = ts.windows(2).rev().find(|w| {
        let (a, b) = (edge(w[0]), edge(w[1]));
        clearance(a[0], a[1]) <= 0. && clearance(b[0], b[1]) > 0.
    })?;
    let c = edge(t[1]);
    // The road's edge there, the way that leads away from the track on this side.
    let gradient = {
        let h = 0.25;
        let g = [
            clearance(c[0] + h, c[1]) - clearance(c[0] - h, c[1]),
            clearance(c[0], c[1] + h) - clearance(c[0], c[1] - h),
        ];
        let l = g[0].hypot(g[1]);
        if l < 1e-9 {
            return None;
        }
        [g[0] / l, g[1] / l]
    };
    let mut along = [-gradient[1], gradient[0]];
    if along[0] * left[0] + along[1] * left[1] < 0. {
        along = along.map(|v| -v);
    }
    // The angle between the two edges, and the arms of the arc tangent to both.
    let cos = (dir[0] * along[0] + dir[1] * along[1]).clamp(-1., 1.);
    let angle = cos.acos();
    if angle > 150f64.to_radians() {
        return None;
    }
    let arm = (CORNER / (angle / 2.).tan()).clamp(0.5, CORNER_ARM);
    let a = [c[0] + dir[0] * arm, c[1] + dir[1] * arm];
    let mut b = [c[0] + along[0] * arm, c[1] + along[1] * arm];
    // (onto the road's edge where it bends)
    for _ in 0..2 {
        let d = clearance(b[0], b[1]);
        b = [b[0] - gradient[0] * d, b[1] - gradient[1] * d];
    }
    let steps = 10;
    let arc: Vec<[f64; 2]> = (0..=steps)
        .map(|k| {
            let u = f64::from(k) / f64::from(steps);
            [0, 1].map(|i| (1. - u).powi(2) * a[i] + 2. * u * (1. - u) * c[i] + u * u * b[i])
        })
        .collect();
    Some((c, arc))
}

/// The corner `c`, `arc` ([`outline`]) drawn: the ground between the track's edge and the road's out to the arc, as the
/// track's own stone. Where two ways meet the ground in the angle is worn to the surface (the aerial photo's gravel
/// triangle at the fork, Theux route 1246 m; ours the track ran on behind a grass wedge; the user, 8-9 Dec 2026: "road
/// still doesn't connect fully"). `z` is a height near the ground, `up` the ribbon's winding.
fn corner(c: [f64; 2], arc: &[[f64; 2]], z: f64, grid: &Grid, period: f64, up: bool) -> Vec<Triangle> {
    let steps = arc.len() - 1;
    let along = {
        let (a, b) = (arc[0], arc[steps]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    let inner: Vec<[f64; 2]> = arc
        .iter()
        .map(|p| {
            let (dx, dy) = (c[0] - p[0], c[1] - p[1]);
            let l = dx.hypot(dy);
            let k = if l > 1e-9 { (CORNER_FADE / l).min(0.5) } else { 0. };
            [p[0] + dx * k, p[1] + dy * k]
        })
        .collect();
    // Heights on the ground, under the track's ribbon (and, sunk with it by [`SINK`] near the edge, the road's).
    let vertex = |p: [f64; 2], u: f32| -> Option<([f64; 3], [f32; 2])> {
        let (h, _) = grid.ground(p[0], p[1], z).filter(|(h, _)| (h - z).abs() < 1.5)?;
        let lift = 0.75 * RIBBON_LIFT;
        let v = ((p[0] * along[0] + p[1] * along[1]) / period).rem_euclid(64.);
        Some(([p[0], p[1], h + lift], [u, v as f32]))
    };
    let mut out = Vec::new();
    let mut push = |corners: [Option<([f64; 3], [f32; 2])>; 3]| {
        let [Some(p), Some(q), Some(r)] = corners else { return };
        let mut t = Triangle { pos: [p.0, q.0, r.0], uv: [p.1, q.1, r.1], normal: [[0., 0., 1.]; 3], material: None };
        if (t.normal()[2] >= 0.) != up {
            t.pos.swap(1, 2);
            t.uv.swap(1, 2);
        }
        out.push(t);
    };
    // (u: the strip's middle is whole stone, its rim none)
    let (mid, solid, rim) = (0.5, 0.2, 0.01);
    for k in 0..steps {
        push([vertex(c, mid), vertex(inner[k], solid), vertex(inner[k + 1], solid)]);
        push([vertex(inner[k], solid), vertex(arc[k], rim), vertex(arc[k + 1], rim)]);
        push([vertex(inner[k], solid), vertex(arc[k + 1], rim), vertex(inner[k + 1], solid)]);
    }
    out
}

fn photo(folder: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = crate::road::find_diffuse(folder)?;
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    rbr_image::decode(&bytes).ok_or_else(|| format!("{}: not an image", file.display()))
}

/// A strip's edge that wanders with v in whole turns, so the texture tiles.
fn wander(side: f64, v: f64) -> f64 {
    let t = std::f64::consts::TAU * v;
    0.025 * (t * 3. + side).sin() + 0.018 * (t * 5. + 2. * side).sin() + 0.012 * (t * 11. + side).sin()
}

/// The two textures `(ruts, gravel)`, DXT5 with alpha, from the photos of `dir` (`grass_ground`, `rock_ground_02`).
pub fn textures(dir: &Path) -> Result<(Vec<u8>, Vec<u8>), String> {
    textures_in(&dir.join("grass_ground"), &dir.join("rock_ground_02"), None)
}

/// The two textures from resolved photo folders, the gravel strip from `gravel` (the surf pack's) when given.
pub fn textures_in(grass: &Path, rock: &Path, gravel: Option<&Path>) -> Result<(Vec<u8>, Vec<u8>), String> {
    let grass = photo(grass)?;
    let rock = photo(rock)?;
    let grav = gravel.map(photo).transpose()?;
    let (w, h) = (256u32, 1024u32);
    let texel = |img: &(u32, u32, Vec<u8>), x: f64, y: f64| -> [f64; 3] {
        let (iw, ih) = (f64::from(img.0), f64::from(img.1));
        let (px, py) =
            ((x.rem_euclid(1.) * iw) as usize % img.0 as usize, (y.rem_euclid(1.) * ih) as usize % img.1 as usize);
        let i = (py * img.0 as usize + px) * 4;
        [0, 1, 2].map(|k| f64::from(img.2[i + k]) / 255.)
    };
    // The photo's mean over a texel (3 x 3 taps): one tap a texel drew the stones as coarse dark cobbles.
    let (du, dv) = (NOMINAL / TILE / f64::from(w) / 3., PERIOD / TILE / f64::from(h) / 3.);
    let sample = |img: &(u32, u32, Vec<u8>), x: f64, y: f64| -> [f64; 3] {
        let mut sum = [0f64; 3];
        for (i, j) in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))) {
            let c = texel(img, x + f64::from(i) * du, y + f64::from(j) * dv);
            (0..3).for_each(|k| sum[k] += c[k] / 9.);
        }
        sum
    };
    let mut ruts = vec![0u8; (w * h * 4) as usize];
    let mut gravel = ruts.clone();
    for j in 0..h {
        for i in 0..w {
            let (u, v) = ((f64::from(i) + 0.5) / f64::from(w), (f64::from(j) + 0.5) / f64::from(h));
            let x = u * 2. - 1.;
            // The photos' coordinates: metres over the nominal width, tiling along the ribbon.
            let (sx, sy) = (u * NOMINAL / TILE, v * PERIOD / TILE);
            let (g, r) = (sample(&grass, sx, sy), sample(&rock, sx * 0.8, sy * 0.8));
            let k = ((j * w + i) * 4) as usize;
            // Ruts: dirt wheel tracks at +-0.5 of the half width, thin bare soil between, grass over the rest.
            let a = x.abs();
            let rut = (-((a - 0.5 + 0.015 * (std::f64::consts::TAU * v * 4.).sin()) / 0.2).powi(2)).exp();
            let edge = 1. - smooth(0.82 + wander(x.signum(), v), 0.98 + wander(x.signum(), v), a);
            // (the video's ruts at driving height, Theux s7160: half the asphalt's luma, grey-brown, B/G 0.75; at
            // [0.2, 0.17, 0.13] of the photo, tuned from above, they drew as black grooves, a quarter of it, B/G 0.5)
            let soil = [r[0] * 0.39 + 0.008, r[1] * 0.34 + 0.006, r[2] * 0.32];
            let tint = [g[0] * 0.3, g[1] * 0.32, g[2] * 0.22];
            // Between the ruts the grass shows through the ortho; at the edge nothing.
            let mid = 0.3 + 0.2 * smooth(0.3, 0., a);
            for c in 0..3 {
                let col = soil[c] * rut + tint[c] * (1. - rut);
                ruts[k + c] = (col.clamp(0., 1.) * 255.) as u8;
            }
            ruts[k + 3] = (((rut * 0.92 + (1. - rut) * mid) * edge).clamp(0., 1.) * 255.) as u8;
            // Gravel: the stone photo (the surf pack's gravel photo when given), paler, the whole width but for
            // a ragged edge.
            // (the stones thin out over the outer third into the ground, in tongues: a strip with a cut edge read as a slab)
            let ragged = 0.2 * (crate::road::noise(61, u * 10., v * 48., 10, 48) - 0.5)
                + 0.1 * (crate::road::noise(62, u * 28., v * 120., 28, 120) - 0.5);
            let edge = 1. - smooth(0.6 + wander(x.signum(), v) + ragged, 0.98 + wander(x.signum(), v) + ragged, a);
            let stone = gravel_colour(grav.as_ref().map(|g| sample(g, sx, sy)).unwrap_or(r));
            for c in 0..3 {
                gravel[k + c] = (stone[c].clamp(0., 1.) * 255.) as u8;
            }
            gravel[k + 3] = (edge.clamp(0., 1.) * 255.) as u8;
        }
    }
    let encode = |rgba| rbr_image::encode(true, w, h, rgba);
    Ok((encode(ruts), encode(gravel)))
}

/// How far a gravel strip's stone goes to the grey of its own brightness, and what it is lit by.
const GRAVEL_GREY: f64 = 0.6;
const GRAVEL_GAIN: f64 = 0.75;

/// A gravel strip's colour from its photo's: the Ardennes' drives and forest roads are crushed grey limestone (Street
/// View, Chevron route 3345), the pack's gravel photo brown (mean (80,62,44)), which drew as a strip of soil.
/// At 0.75 grey and lit 0.5 a drive beside the stage's own gravel lane (the same photo, `road::texture_long_pixels`) was
/// a dark slab against its pale stone (Theux route 1239 m).
fn gravel_colour(stone: [f64; 3]) -> [f64; 3] {
    let luma = 0.299 * stone[0] + 0.587 * stone[1] + 0.114 * stone[2];
    [0, 1, 2].map(|c| (stone[c] + (luma - stone[c]) * GRAVEL_GREY) * GRAVEL_GAIN + [0.012, 0.011, 0.01][c])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brown_gravel_photo_draws_as_grey_stone_a_little_warm() {
        // The pack's gravel photo's mean.
        let [r, g, b] = gravel_colour([80. / 255., 62. / 255., 44. / 255.]);
        assert!(r > g && g > b, "{r} {g} {b}");
        assert!(r - b < 0.06 && (0.17..0.24).contains(&g), "{r} {g} {b}");
    }

    fn way(class: &str, surface: Option<&str>, tracktype: Option<&str>) -> Highway {
        Highway {
            id: 1,
            line: vec![[0., 0.], [10., 0.]],
            class: class.into(),
            width: None,
            surface: surface.map(str::to_owned),
            tracktype: tracktype.map(str::to_owned),
            bridge: false,
            tunnel: false,
            layer: 0,
            service: None,
            access: None,
        }
    }

    #[test]
    fn grade_and_surface_pick_the_look_and_paved_or_untagged_paths_are_not_drawn() {
        assert_eq!(style(&way("track", None, Some("grade3"))), Some((Kind::Ruts, 3.5)));
        assert_eq!(style(&way("track", None, Some("grade2"))).map(|s| s.0), Some(Kind::Gravel));
        assert_eq!(style(&way("track", Some("gravel"), None)).map(|s| s.0), Some(Kind::Gravel));
        assert_eq!(style(&way("track", Some("asphalt"), None)), None);
        assert_eq!(style(&way("service", Some("dirt"), None)).map(|s| s.0), Some(Kind::Ruts));
        assert_eq!(style(&way("path", None, None)), None);
        assert_eq!(style(&way("path", Some("ground"), None)), Some((Kind::Ruts, 1.8)));
    }

    #[test]
    fn a_mouth_has_a_corner_each_side_reaching_further_into_the_sharp_angle() {
        // A road along x, its edge at y = 3; a track leaving it at 45 degrees from x = 50, 3 m wide.
        let clearance = |_: f64, y: f64| y.abs() - 3.;
        let k = std::f64::consts::FRAC_1_SQRT_2;
        let points: Vec<[f64; 2]> = (0..30).map(|i| [50. + f64::from(i) * k, 2. + f64::from(i) * k]).collect();
        let t = Track { way: 1, kind: Kind::Gravel, points, width: 3. };
        let corners = corners(&t, &clearance);
        assert_eq!(corners.len(), 2);
        for (c, arc) in &corners {
            // The corner's point and the arc's road end on the edge, its track end off the road.
            assert!(clearance(c[0], c[1]).abs() < 0.1, "{c:?}");
            let (a, b) = (arc[0], arc[arc.len() - 1]);
            assert!(clearance(b[0], b[1]).abs() < 0.05 && clearance(a[0], a[1]) > 0.5, "{a:?} {b:?}");
        }
        // The sharp angle lies ahead along x: its arm along the road is the longer.
        let arm = |(c, arc): &([f64; 2], Vec<[f64; 2]>)| (arc[arc.len() - 1][0] - c[0]).abs();
        let (ahead, behind) = if corners[0].1[10][0] > corners[0].0[0] { (0, 1) } else { (1, 0) };
        assert!(arm(&corners[ahead]) > 2. * arm(&corners[behind]), "{corners:?}");
    }

    #[test]
    fn a_track_is_cut_at_the_paved_edge_and_starts_there() {
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![5.; 101]);
        let mut h = way("track", None, Some("grade3"));
        h.line = vec![[50., -30.], [50., 30.]];
        let t = select(&[h], &[], &line, &|s, _| line.width_at(s) / 2.);
        assert_eq!(t.len(), 2);
        // A metre inside the paved edge (2.5 m off the line), where the way crosses that line.
        assert!(t.iter().all(|t| t.points.len() > 25 && (t.points[0][1].abs() - 1.5).abs() < 1e-6));
    }
}

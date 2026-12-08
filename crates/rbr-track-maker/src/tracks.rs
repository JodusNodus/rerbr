//! Unpaved ways drawn (`--yards osm` with `--ground-detail`): OSM's farm and forest tracks, unpaved service ways and
//! surfaced paths as ribbons on the ground, so a track is seen where the ortho shows only canopy or a blur. Grade 3-5
//! tracks (and dirt) are two worn wheel ruts with grass between; grade 1-2 and gravel are a pale stony strip. The
//! collision keeps the loose surface id `yards` gives; nothing here collides.
use crate::build::ribbon;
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
const BESIDE: f64 = 4.;
/// A run starts this far inside the paved edge, metres: the track's mouth meets the asphalt (0.8 m clear of it, a grass
/// strip lay between every track and the road). Its vertices that near the paved strip lie [`SINK`] lower, under the
/// road's ribbon.
const INSIDE: f64 = 0.5;
const SINK: f64 = crate::build::RIBBON_LIFT / 2.;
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
            // A run that never leaves the road's side is the stage's own way wandering off the paved strip, not a track.
            let leaves = away[k..end].iter().any(|&a| a > BESIDE);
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
/// point lies outside the stage road's paved strip (negative inside).
pub fn build(
    tracks: &[Track],
    grid: &Grid,
    hint: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    clearance: &(dyn Fn(f64, f64) -> f64 + Sync),
) -> (Vec<Triangle>, Vec<Triangle>) {
    use rayon::prelude::*;
    // Each track is its own: drawn on every thread, taken in the list's order.
    let drawn: Vec<Vec<Triangle>> = tracks
        .par_iter()
        .map(|t| {
            let mut drawn = one(t, grid, hint);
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

fn one(t: &Track, grid: &Grid, hint: &(dyn Fn(f64, f64) -> Option<f64> + Sync)) -> Vec<Triangle> {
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
    let width = (0..n)
        .map(|i| {
            let flare = FLARE * (1. - i as f64 / FLARE_LENGTH).max(0.);
            let u = (1. - (n - 1 - i) as f64 / TAPER_LENGTH).max(0.);
            t.width * (1. + flare) * (1. - TAPER * u * u * (3. - 2. * u))
        })
        .collect();
    let centre = Line::new(points, width);
    let shift = Line { width: vec![0.; centre.points.len()], ..centre.clone() };
    ribbon(&centre, &shift, grid, PERIOD)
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
    let (w, h) = (128u32, 512u32);
    let sample = |img: &(u32, u32, Vec<u8>), x: f64, y: f64| -> [f64; 3] {
        let (iw, ih) = (f64::from(img.0), f64::from(img.1));
        let (px, py) =
            ((x.rem_euclid(1.) * iw) as usize % img.0 as usize, (y.rem_euclid(1.) * ih) as usize % img.1 as usize);
        let i = (py * img.0 as usize + px) * 4;
        [0, 1, 2].map(|k| f64::from(img.2[i + k]) / 255.)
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
            let soil = [r[0] * 0.2 + 0.008, r[1] * 0.17 + 0.006, r[2] * 0.13];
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
            let edge = 1. - smooth(0.78 + wander(x.signum(), v), 0.97 + wander(x.signum(), v), a);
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
const GRAVEL_GREY: f64 = 0.75;
const GRAVEL_GAIN: f64 = 0.5;

/// A gravel strip's colour from its photo's: the Ardennes' drives and forest roads are crushed grey limestone (Street
/// View, Chevron route 3345), the pack's gravel photo brown (mean (80,62,44)), which drew as a strip of soil.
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
        assert!(r - b < 0.03 && (0.11..0.16).contains(&g), "{r} {g} {b}");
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
    fn a_track_is_cut_at_the_paved_edge_and_starts_there() {
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![5.; 101]);
        let mut h = way("track", None, Some("grade3"));
        h.line = vec![[50., -30.], [50., 30.]];
        let t = select(&[h], &[], &line, &|s, _| line.width_at(s) / 2.);
        assert_eq!(t.len(), 2);
        // Half a metre inside the paved edge (2.5 m off the line).
        assert!(t.iter().all(|t| t.points.len() > 25 && (t.points[0][1].abs() - 2.).abs() < 0.6));
    }
}

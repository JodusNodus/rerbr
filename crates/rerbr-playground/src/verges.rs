//! Hand-drawn swathes in the plan's east/south units. Keep low growth
//! on the open straights and let nettles run up the shaded banks.
use super::{banks::hash, plan, surface::dryness, terrain::field, Mesh};
use geo::{Buffer, Contains, MultiPolygon, Point};
use rbr_btb_writer::{bank::TextureZip, objects::Objects, road::Line};
use std::collections::HashMap;
use std::path::PathBuf;

// Centre of the stand, spread to either side and mature height in metres.
const STANDS: &[(&str, f64, f64)] = &[
    // North gate and the drainage cut below the climb.
    ("M612 102.5H643 Q681 104 696 85", 1.15, 0.53),
    ("M625 118 Q670 121 687 111 C708 99 716 77 738 67", 1.65, 0.69),
    ("M699 83 Q725 52 748 42", 1.35, 0.42),
    ("M760 54 Q800 40 847 53", 1.9, 0.62),
    ("M631 100 Q642 98 652 102 M672 100 Q680 98 689 92", 2.45, 0.7),
    ("M637 121 Q649 125 659 121 M684 117 L702 102", 2.25, 0.55),
    // Ridge gaps and the little island at the far end of the quarry.
    ("M790 30 Q872 31 916 67 M928 78 Q957 110 952 136", 1.7, 0.59),
    ("M932 134 Q929 159 893 159 M854 168 Q821 178 825 208", 1.65, 0.57),
    ("M944 318 Q949 368 897 397 M887 413 Q923 411 946 383", 1.6, 0.61),
    // Outside the Hook, a break at the apex, then the damp inside bank.
    ("M785 380 L745 358 Q715 340 719 317", 1.5, 0.62),
    ("M736 352 Q713 333 720 313", 2.4, 0.41),
    ("M774 356 L746 340 Q727 327 740 315", 1.35, 0.5),
    ("M737 297 Q753 289 774 300 L828 329", 1.85, 0.7),
    ("M792 328 L841 355 Q879 372 901 347", 1.3, 0.48),
    ("M718 219 C644 179 644 229 675 275", 1.8, 0.65),
    ("M639 237 C645 265 693 319 673 357", 1.4, 0.47),
    ("M756 368 Q726 355 719 334 M738 327 Q742 335 759 342", 2.6, 0.64),
    // Western woodland road, broken up at the turnarounds and pad.
    ("M20 522V488 C20 445 62 439 55 401 S10 320 27 263", 2.2, 0.62),
    ("M68 413 C76 372 27 322 42 269 C55 228 93 227 94 181", 1.65, 0.51),
    ("M31 254 C54 211 75 225 78 173 Q80 135 111 120", 1.9, 0.57),
    ("M193 123 H247 Q295 126 306 115 M201 138 H249", 1.6, 0.43),
    // West Bend and the entrance to the skidpads.
    ("M310 101 C309 36 356 3 423 45", 1.45, 0.53),
    ("M315 66 Q323 45 339 34", 2.05, 0.38),
    ("M326 93 Q332 42 367 43 Q393 42 412 58", 1.15, 0.4),
    ("M259 230 V208 Q259 187 276 166", 1.25, 0.49),
    ("M233 349 Q228 406 175 426", 1.7, 0.46),
    // Short growth inside the drift line, deeper patches outside the turns.
    ("M314 300 C299 273 306 225 335 227 L365 231", 1.65, 0.32),
    ("M368 232 Q408 239 446 226 M465 220 Q503 207 525 233", 1.35, 0.43),
    ("M536 262 Q526 307 479 304 M451 300 Q397 270 353 276", 2.3, 0.38),
    ("M284 278 Q275 192 345 203 M450 199 Q509 173 541 208", 2.1, 0.68),
    ("M383 303 C419 303 453 349 508 326", 1.8, 0.53),
    // Open gaps at the loose pad exits and around the suspension forks.
    ("M80 120 Q93 54 160 72 M175 79 Q199 97 201 120", 2.2, 0.53),
    ("M84 153 Q99 189 128 191 M159 189 Q186 182 199 146", 1.55, 0.37),
    ("M225 478 Q269 483 311 479 M251 495 Q289 517 355 506", 1.75, 0.4),
    ("M716 480 Q759 477 776 482 M728 521 Q768 508 794 484", 1.85, 0.52),
    ("M131 548 Q184 544 253 548 M297 570 Q324 574 400 569", 1.7, 0.39),
    // Break the long straight edges into separate low sweeps.
    ("M300 462 Q384 458 451 462 M475 461 H550 M568 462 H703", 1.4, 0.38),
    ("M366 479 H448 M520 478 Q593 482 633 478 M646 479 H705", 1.3, 0.43),
    ("M604 483 Q621 480 627 486 M631 482 Q650 489 661 482", 2.5, 0.67),
    ("M622 486 L636 488 M649 481 L677 484", 1.65, 0.51),
    ("M403 504 Q421 501 439 505 M454 524 Q469 528 491 524", 2.2, 0.67),
    ("M372 506 Q447 508 516 505 M550 507 H647", 1.6, 0.58),
    ("M397 523 H480 M491 524 Q578 521 657 525", 1.45, 0.57),
    ("M527 548 H615 M652 547 H779 M800 548 H864", 1.1, 0.39),
    ("M558 571 Q686 574 823 571 M571 590 H782", 1.55, 0.42),
    ("M562 616 H640 M698 616 H840", 1.6, 0.44),
    // Taller uncut strips against the rails, leaving the gate and cattle path open.
    ("M201 153 Q205 143 210 144 L224 143.5 M233 144 Q246 142 258 145", 0.9, 0.37),
    ("M206 157 Q215 160 219 166 M239 160 Q250 158 253 151", 1.4, 0.45),
];

// Sample the actual exported triangles, including the shaped jump shoulders.
pub(super) struct Ground<'a>(HashMap<(i32, i32), Vec<&'a [[f32; 3]]>>);

impl<'a> Ground<'a> {
    pub(super) fn new(mesh: &'a Mesh) -> Self {
        let mut cells = HashMap::<_, Vec<_>>::new();
        for tri in mesh.positions.chunks_exact(3) {
            let span = |i: usize| {
                let v = [0, 1, 2].map(|j| (tri[j][i] / 8.).floor() as i32);
                *v.iter().min().unwrap()..=*v.iter().max().unwrap()
            };
            for x in span(0) {
                for z in span(2) {
                    cells.entry((x, z)).or_default().push(tri);
                }
            }
        }
        Self(cells)
    }

    pub(super) fn at(&self, x: f32, z: f32) -> Option<f32> {
        let key = ((x / 8.).floor() as i32, (z / 8.).floor() as i32);
        for tri in self.0.get(&key)? {
            let (a, b, c) = (tri[0], tri[1], tri[2]);
            let cross = |p: [f32; 3], q: [f32; 3]| (p[0] - a[0]) * (q[2] - a[2]) - (p[2] - a[2]) * (q[0] - a[0]);
            let det = cross(b, c);
            if det.abs() < 1e-7 {
                continue;
            }
            let u = cross([x, 0., z], c) / det;
            let v = cross(b, [x, 0., z]) / det;
            if u >= 0. && v >= 0. && u + v <= 1. {
                return Some(a[1] + u * (b[1] - a[1]) + v * (c[1] - a[1]));
            }
        }
        None
    }
}

fn tuft(mesh: &mut Mesh, [x, h, z]: [f32; 3], height: f32, angle: f32) {
    let height = height * super::M;
    for a in [angle, angle + std::f32::consts::FRAC_PI_2] {
        let (s, c) = a.sin_cos();
        let point = |u: f32, v: f32| [x + (u - 0.5) * height * c, h + (0.93 - v) * height, z + (u - 0.5) * height * s];
        for uv in [[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]] {
            mesh.positions.push(point(uv[0], uv[1]));
            mesh.normals.push([0., 1., 0.]);
            mesh.uvs.push(uv);
        }
    }
}

// Order follows meadow (green, dry, flowering), then the four tall
// roadside mixtures and the two woodland species selected by plant.
const PLANTS: [&str; 9] =
    ["red_fescue", "dry_bent", "oxeye", "cocksfoot", "hairgrass", "rush", "yarrow", "nettle", "bracken"];

const CARDS: [&str; 6] = ["g2_b", "g2_c", "g2_d", "g2_e", "n_tall_a", "n_tall_b"];

fn plant(terrain: &Ground, clear: &MultiPolygon, paired: bool) -> [Mesh; 6] {
    let mut meshes = std::array::from_fn(|_| Mesh::default());
    for &(path, width, height) in STANDS {
        for stroke in plan::paths(path) {
            let line = Line::new(stroke.0.iter().map(|p| [p.x, p.y, 0.]).collect(), vec![]);
            for i in 0..(line.length() * 2.) as i64 {
                let ([x, y, _], [dx, dy, _]) = line.sample(i as f64 * 0.5);
                let random = |k| hash((x * 100.) as i64, (y * 100.) as i64, k);
                let growth = (0.56 + 0.82 * field(x, y, 5., 51) + 0.54 * field(x, y, 1.4, 52)).clamp(0., 1.);
                if random(53) > growth {
                    continue;
                }
                let shift = width * (0.68 * field(x, y, 3., 54) + random(55) - 0.5);
                let nettles = height >= 0.48 && field(x, y, 4., 56) > 0.21;
                for j in 0..(4. + growth * 8.) as u64 {
                    let r = |k| random(60 + j * 8 + k);
                    let along = (r(0) - 0.5) * 1.25;
                    let across = shift + (r(1) - 0.5) * width * (0.6 + 1.2 * growth);
                    let (u, v) = (x + dx * along - dy * across, y + dy * along + dx * across);
                    let Some(h) = terrain.at(u as f32, -(v as f32)) else { continue };
                    if !clear.contains(&Point::new(u, v)) {
                        continue;
                    }
                    let kind = if nettles && r(2) < 0.6 {
                        4 + (r(3) * 2.) as usize
                    } else if paired {
                        // Keep flowers in colonies and rushes along the damper cuts.
                        if field(u, v, 4.2, 178) > 0.34 && r(3) < 0.48 {
                            3
                        } else if dryness(u, v) < 0.41 && r(3) < 0.5 {
                            2
                        } else {
                            usize::from(r(6) + 0.4 * field(u, v, 3.8, 181) > 0.52)
                        }
                    } else {
                        (r(3) * 4.) as usize
                    };
                    let size = height * (0.46 + 0.37 * growth + 0.48 * r(4));
                    tuft(
                        &mut meshes[kind],
                        [u as f32, h, -(v as f32)],
                        size as f32,
                        (r(5) * std::f64::consts::PI) as f32,
                    );
                }
            }
        }
    }
    meshes
}

// Fine blades disappear in alpha-tested mips. Keep the strongest sample in
// each 2x2 block, including its colour, before generating the mip chain.
fn blade_tile(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut tile = Vec::with_capacity(rgba.len() / 4);
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            let at = ((2 * y * w + 2 * x) * 4) as usize;
            let row = w as usize * 4;
            let p = [at, at + 4, at + row, at + row + 4].into_iter().max_by_key(|i| rgba[i + 3]).unwrap();
            tile.extend_from_slice(&rgba[p..p + 4]);
        }
    }
    tile
}

// A dense base keeps the clump visible when distant blades share a mip texel.
// The taller stems break up the silhouette without a solid top edge.
fn meadow_tile(kind: usize) -> Vec<u8> {
    let dry = kind == 1;
    let mut pixels = vec![0; 256 * 256 * 4];
    for i in 0..340 {
        let r = |salt| hash(i, dry as i64, salt);
        let stalk = i % 19 == 0;
        let root = 30. + r(1) * 196.;
        let height = if stalk { 172. + 78. * r(2) } else { 46. + 151. * r(2) };
        let lean = (r(3) - 0.5) * if stalk { 64. } else { 132. };
        let base = if dry { [148., 143., 83.] } else { [112., 137., 68.] };
        let tone = 0.68 + 0.54 * r(4);
        for y in 0..height as usize {
            let t = y as f64 / height;
            let head = stalk && t > 0.88;
            let mid = root + lean * t * (0.32 + t * 0.68) + (root - 128.) * t * 0.16;
            let half = if head {
                1.6
            } else if stalk {
                0.65
            } else {
                2.8 * (1. - t) + 0.35
            };
            let rgb = if head { [208., 183., 115.] } else { base };
            for x in (mid - half).ceil() as i32..=(mid + half).floor() as i32 {
                if !(0..256).contains(&x) {
                    continue;
                }
                let at = ((255 - y) * 256 + x as usize) * 4;
                let gain = tone * (0.36 + 0.71 * t.sqrt());
                pixels[at..at + 3].copy_from_slice(&rgb.map(|c| (c * gain) as u8));
                pixels[at + 3] = 255;
            }
        }
    }
    // Low clusters of cream and golden flowers above the leaves.
    if kind == 2 {
        for i in 0..15 {
            let r = |salt| hash(i, 0, salt);
            let x = 25. + 206. * r(200);
            let top = 14 + (85. * r(201)) as usize;
            for y in top..225 {
                let stem = (x + (128. - x) * ((y - top) as f64 / 256.).powi(2)) as usize;
                let at = (256 * y + stem) * 4;
                pixels[at..at + 4].copy_from_slice(&[109, 132, 51, 255]);
            }
            for dy in -6i32..=6 {
                for dx in -9i32..=9 {
                    let radius = dx * dx + 2 * dy * dy;
                    if radius <= 40 + (17. * r(202)) as i32 {
                        let at = ((top as i32 + dy) * 256 + x as i32 + dx) as usize * 4;
                        let colour = if radius < 9 || i % 3 == 0 { [236, 171, 37, 255] } else { [239, 230, 184, 255] };
                        pixels[at..at + 4].copy_from_slice(&colour);
                    }
                }
            }
        }
    }
    pixels
}

// Broad meadow sweeps follow the shoulders, with gaps where the grass is
// cut short. Heights stay below the brake boards (bottom edge 0.67 m).
fn meadow(terrain: &Ground, clear: &MultiPolygon, paired: bool) -> [Mesh; 3] {
    let mut meshes = std::array::from_fn(|_| Mesh::default());
    let mut grow = |x: f64, y: f64, size: f64, angle: f64| {
        if super::service::clearing(x as f32, y as f32) {
            return;
        }
        let Some(h) = terrain.at(x as f32, -y as f32) else { return };
        if !clear.contains(&Point::new(x, y)) {
            return;
        }
        let dry = dryness(x, y) + 0.22 * field(x, y, 2., 105) > 0.58;
        let flowering = field(x, y, 4.5, 151) + 0.45 * field(x, y, 1.1, 152) > 0.51 && angle < 0.58;
        let kind = if flowering { 2 } else { dry as usize };
        tuft(&mut meshes[kind], [x as f32, h, -y as f32], size as f32, (angle * std::f64::consts::PI) as f32);
    };
    // Put low, spreading grasses under the taller hand-placed nettles.
    for &(path, width, height) in STANDS {
        for stroke in plan::paths(path) {
            let line = Line::new(stroke.0.iter().map(|p| [p.x, p.y, 0.]).collect(), vec![]);
            for i in 0..(line.length() * 5.) as i64 {
                let ([x, y, _], [dx, dy, _]) = line.sample(i as f64 / 5.);
                if y >= 450. {
                    continue;
                }
                let r = |k| hash((x * 100.) as i64, (y * 100.) as i64, k);
                let growth = (0.66 + 0.7 * field(x, y, 5., 51) + 0.5 * field(x, y, 1.4, 52)).clamp(0., 1.);
                if growth < r(120) {
                    continue;
                }
                let across = (r(121) - 0.5) * width * 2.2;
                grow(x - dy * across, y + dx * across, height * (0.35 + growth * 0.52 + r(122) * 0.24), r(123));
            }
        }
    }
    for (x0, x1, y0, y1) in [
        (270, 750, 455, 464),
        (280, 750, 476, 491),
        (340, 670, 501, 509),
        (340, 680, 521, 534),
        (455, 865, 539, 550),
        (400, 865, 568, 594),
        (490, 870, 612, 625),
    ] {
        for i in x0 * 2..x1 * 2 {
            for j in y0 * 2..y1 * 2 {
                let r = |salt| hash(i, j, salt);
                let x = (i as f64 + r(100)) * 0.5;
                let y = (j as f64 + r(101)) * 0.5;
                let margin = (y - y0 as f64).min(y1 as f64 - y);
                let growth = super::terrain::ease(0.47 + 0.73 * field(x, y, 6., 102) + 0.51 * field(x, y, 1.6, 103))
                    * super::terrain::ease(margin / 1.8);
                if growth < r(104) {
                    continue;
                }
                let size = 0.22 + growth * (0.19 + 0.26 * r(107));
                grow(x, y, size, r(108));
                if growth > 0.72 && (!paired || r(110) < 0.32) {
                    grow(x + 0.23, y + 0.19, size * 0.79, r(109));
                }
            }
        }
    }
    meshes
}

// Two crossed cards share a root, not a silhouette. Tilt the tips slightly
// out of plane so the stand still reads from a high roadside camera.
fn paired_views(mesh: &mut Mesh) {
    for (points, uvs) in mesh.positions.chunks_exact_mut(6).zip(mesh.uvs.chunks_exact_mut(6)) {
        let dx = points[1][0] - points[0][0];
        let dz = points[1][2] - points[0][2];
        for (p, [_, v]) in points.iter_mut().zip(uvs.iter()) {
            p[0] -= dz * 0.13 * (1. - v);
            p[2] += dx * 0.13 * (1. - v);
        }
    }
    for pair in mesh.uvs.chunks_exact_mut(12) {
        for (i, uv) in pair.iter_mut().enumerate() {
            uv[0] = (uv[0] + (i / 6) as f32) * 0.5;
        }
    }
}

pub fn write(
    terrain: &Ground,
    grass: &MultiPolygon,
    bank: &mut TextureZip,
    objects: &mut Objects,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<(), String> {
    let clear = grass.buffer(-0.49 * super::UNITS_PER_METRE);
    use super::scenery::{self, Kind, Model};
    let mut rows = Vec::new();
    let mut add = |width, height, mut pixels: Vec<u8>, mesh| {
        super::november::foliage(&mut pixels, super::november::GRASS);
        rows.push(Model { half_width: 0.5, width, height, pixels, mesh });
    };
    if let Some(images) = super::props::plants(&PLANTS)? {
        let clumps = meadow(terrain, &clear, true).into_iter().chain(plant(terrain, &clear, true));
        for ((w, h, pixels), mut mesh) in images.into_iter().zip(clumps) {
            paired_views(&mut mesh);
            add(w, h, pixels, mesh);
        }
        return scenery::write_cards(&mut rows, Kind::Tuft, bank, objects, sections, names);
    }
    for (i, mesh) in meadow(terrain, &clear, false).into_iter().enumerate() {
        add(256, 256, meadow_tile(i), mesh);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let dir = PathBuf::from(home).join("rerbr-tracks/assets/catalogue/tufts/cards-v1");
        let paths = CARDS.map(|key| dir.join(format!("{key}.png")));
        if paths.iter().all(|p| p.is_file()) {
            for ((key, path), mesh) in CARDS.into_iter().zip(paths).zip(plant(terrain, &clear, false)) {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let (w, h, rgba) = rbr_image::decode_png(&bytes).map_err(|e| format!("{key}: {e}"))?;
                if key.starts_with("g2_") {
                    if w < 2 || h < 2 {
                        return Err(format!("{key}: invalid grass card dimensions"));
                    }
                    add(w / 2, h / 2, blade_tile(w, h, &rgba), mesh);
                } else {
                    add(w, h, rgba, mesh);
                }
            }
        }
    }
    scenery::write_cards(&mut rows, Kind::Tuft, bank, objects, sections, names)
}

#[test]
fn roots_follow_the_slope_across_cell_boundaries() {
    let mut mesh = Mesh::default();
    mesh.face([[6., 1., -6.], [18., 7., -6.], [6., 4., -18.]]);
    let ground = Ground::new(&mesh);
    assert_eq!(ground.at(8., -10.), Some(3.));
    assert_eq!(ground.at(16., -15.), None);
    assert_eq!(ground.at(0., 0.), None);
}

#[test]
fn stands_leave_roads_clear_and_grow_on_both_sides_of_the_site() {
    let plan = plan::build();
    let ground = Mesh::flat(&plan.grass);
    let mut counts = [0; 4];
    let terrain = Ground::new(&ground);
    let clear = plan.grass.buffer(-0.49 * super::UNITS_PER_METRE);
    for mesh in plant(&terrain, &clear, true).into_iter().chain(meadow(&terrain, &clear, true)) {
        assert!(!mesh.positions.is_empty());
        assert_eq!(mesh.positions.len(), mesh.uvs.len());
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        for clump in mesh.positions.chunks_exact(12) {
            let [x, _, z] = clump[0];
            counts[usize::from(x > 610.) + 2 * usize::from(z < -450.)] += 1;
            for i in [0, 1, 6, 7] {
                let [x, _, z] = clump[i];
                assert!(plan.grass.contains(&Point::new(x as f64, -z as f64)), "blade at {x},{z}");
            }
        }
    }
    assert!(counts.iter().all(|n| *n > 100), "{counts:?}");
}

#[test]
fn fine_stems_keep_their_own_colour_in_the_smaller_tile() {
    let mut tile = [0; 32];
    tile[16..20].copy_from_slice(&[80, 95, 56, 255]);
    tile[12..16].copy_from_slice(&[134, 108, 62, 165]);
    assert_eq!(blade_tile(4, 2, &tile), [80, 95, 56, 255, 134, 108, 62, 165]);
}

#[test]
fn meadow_grass_has_a_dense_base_and_sparse_seed_heads() {
    for kind in 0..3 {
        let pixels = meadow_tile(kind);
        let coverage = |y: usize| pixels[y * 1024..(y + 1) * 1024].chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(coverage(236) > 160);
        let limit = if kind == 2 { 90 } else { 50 };
        assert!((1..limit).contains(&coverage(49)));
        let bytes = rbr_image::encode(true, 256, 256, pixels);
        assert_eq!(rbr_btb::scene::alpha(&bytes), rbr_btb::scene::Alpha::Cutout);
    }
}

#[test]
fn paired_cards_keep_roots_and_use_different_views() {
    let mut m = Mesh::default();
    tuft(&mut m, [4., 1., -5.], 0.5, 0.2);
    let original = m.positions.clone();
    paired_views(&mut m);
    assert_eq!(m.positions.len(), 12);
    for (i, (&[u, v], p)) in m.uvs.iter().zip(&m.positions).enumerate() {
        let start = if i < 6 { 0. } else { 0.5 };
        assert!(u == start || u == start + 0.5);
        assert_eq!(*p == original[i], v == 1.);
    }
}

#[test]
fn local_plant_views_have_silhouettes_and_cutout_alpha() {
    let Some(images) = super::props::plants(&PLANTS).unwrap() else { return };
    for (w, h, pixels) in images {
        let visible = pixels.chunks_exact(4).filter(|p| p[3] >= 128).count();
        assert!((pixels.len() / 40..pixels.len() / 6).contains(&visible));
        assert!(pixels.chunks_exact(w as usize * 4).any(|line| line[..1024] != line[1024..]));
        let dds = rbr_image::encode(true, w, h, pixels);
        assert_eq!(rbr_btb::scene::alpha(&dds), rbr_btb::scene::Alpha::Cutout);
    }
}

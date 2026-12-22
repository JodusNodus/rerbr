//! Thin ground-following ribbons between individual tufts and tree cards.
//! Positions use the SVG's east/south axes until they are written to the mesh.
use super::{
    banks::hash,
    landscape::margin,
    props,
    scenery::{self, Kind, Model},
    service,
    surface::dryness,
    terrain::field,
    verges::Ground,
    Mesh, UNITS_PER_METRE as M,
};
use geo::{BooleanOps, Buffer, MultiPolygon};
use rbr_btb_writer::{bank::TextureZip, objects::Objects, road::Line};

const LOW: [&str; 8] =
    ["sward_fine", "sward_hay", "sward_bloom", "sward_rush", "scrub_fern", "scrub_nettle", "scrub_thorn", "scrub_fir"];
const FAR: [&str; 4] = ["stand_fir", "stand_mixed", "stand_leaf", "stand_pine"];

// Sample all five roots before emitting any panel. A missing root is usually
// a junction, a hole in the verge or the rim of the terrain.
fn ribbon(mesh: &mut Mesh, ground: &Ground, roots: [[f64; 2]; 5], height: f64, flip: bool) {
    let mut bottom = [[0.; 3]; 5];
    for (p, [x, y]) in bottom.iter_mut().zip(roots) {
        let Some(h) = ground.at(x as f32, -(y as f32)) else { return };
        *p = [x as f32, h, -(y as f32)];
    }
    panel(mesh, bottom, height, flip);
}

fn panel(mesh: &mut Mesh, bottom: [[f32; 3]; 5], height: f64, flip: bool) {
    for i in 0..4 {
        for (j, v) in [(i, 1.), (i + 1, 1.), (i + 1, 0.), (i, 1.), (i + 1, 0.), (i, 0.)] {
            let [x, h, z] = bottom[j];
            mesh.positions.push([x, h + (height * M) as f32 * (0.9 - v), z]);
            mesh.normals.push([0., 1., 0.]);
            mesh.uvs.push([if flip { 4 - j } else { j } as f32 / 4., v]);
        }
    }
}

fn roadsides(ground: &Ground, grass: &MultiPolygon) -> [Mesh; 8] {
    let mut rows = std::array::from_fn(|_| Mesh::default());
    // Offset rings follow the actual disturbed gravel outline, including forks.
    // The first pass is cut short, the second is taller and patchier.
    for (layer, setback) in [0.88, 2.85, 6.6, 12.5].into_iter().enumerate() {
        let scrub = layer >= 2;
        let spacing = if scrub { 5.4 } else { 3.75 };
        for polygon in grass.buffer(-setback) {
            for ring in polygon.rings() {
                let line = Line::new(ring.0.iter().map(|p| [p.x, p.y, 0.]).collect(), vec![]);
                for i in 0..(line.length() / spacing) as usize {
                    let s = (i as f64 + 0.5) * spacing;
                    let ([x, y, _], _) = line.sample(s);
                    // Ignore the rectangular outer border of the plan.
                    if x.min(y).min(1000. - x).min(650. - y) < setback + 0.1 {
                        continue;
                    }
                    let r = |salt| hash((x * 100.) as i64, (y * 100.) as i64, salt);
                    let patch = field(x, y, 13., 320) + 0.4 * field(x, y, 3.8, 321);
                    let open = y > 447. && x > 169.;
                    if scrub && (open || (275. ..575.).contains(&x) && (165. ..365.).contains(&y)) {
                        continue;
                    }
                    let growth =
                        rbr_btb_writer::roadside::growth(x / super::UNITS_PER_METRE, y / super::UNITS_PER_METRE);
                    let keep = if scrub {
                        0.63 + 0.57 * patch
                    } else {
                        [0.83, 0.66][layer] + 0.61 * (growth - 0.5) + 0.21 * patch
                    };
                    if r(322) > keep {
                        continue;
                    }
                    let wet = dryness(x, y) < 0.44;
                    let k = if scrub {
                        if layer == 3 && r(331) < 0.36 {
                            7
                        } else if wet {
                            4
                        } else if r(323) < 0.45 {
                            5
                        } else {
                            6
                        }
                    } else if field(x, y, 9., 324) > 0.42 && !open {
                        2
                    } else if wet && layer > 0 {
                        3
                    } else {
                        usize::from(dryness(x, y) > 0.59)
                    };
                    let height = [0.35, 0.66, 1.05, 1.55][layer] * (0.68 + 0.55 * r(325) + 0.22 * patch);
                    let height = if scrub { height } else { height * (0.53 + 0.75 * growth) };
                    let height = if open { height.min(0.39) } else { height };
                    let span = spacing * (0.94 + 0.48 * r(326));
                    let roots = std::array::from_fn(|j| {
                        let t = j as f64 * 0.25 - 0.5;
                        let ([u, v, _], [dx, dy, _]) = line.sample(s + t * span);
                        let shift = (0.45 * field(u, v, 4., 327)
                            + 0.28 * (r(328 + j as u64) - 0.5)
                            + t * (r(333) - 0.5) * 1.82)
                            * setback.min(3.);
                        [u - dy * shift, v + dx * shift]
                    });
                    if roots.iter().any(|&[u, v]| {
                        service::clearing(u as f32, v as f32) || scrub && props::clearing(u as f32, v as f32)
                    }) {
                        continue;
                    }
                    ribbon(&mut rows[k], ground, roots, height, r(334) < 0.5);
                }
            }
        }
    }
    rows
}

const HEDGES: [&str; 4] = ["hedge_hawthorn", "hedge_hazel", "hedge_beech", "hedge_blackthorn"];

fn hedges(ground: &Ground, grass: &MultiPolygon) -> [Mesh; 4] {
    use geo::{Contains, Point};
    let mut rows = std::array::from_fn(|_| Mesh::default());
    let verge = grass.buffer(-3.);
    // Property lines, not parallel offsets of every road. Keep the pasture
    // opening, access to the timber stacks and the jump sight lines open.
    for (row, (x, y, ex, ey, kind)) in [
        (177., 140., 205., 140.5, 0),
        (245., 141., 273., 140., 1),
        (181., 119., 245., 120., 3),
        (256., 119., 290., 116., 0),
        (151., 179., 150., 237., 1),
        (130., 196., 129., 246., 3),
        (493., 96., 556., 100., 2),
        (566., 100., 614., 100., 0),
        (656., 121., 697., 123., 1),
        (470., 319., 512., 321., 3),
        (500., 378., 566., 380., 0),
        (530., 400., 580., 401., 1),
        (742., 376., 805., 418., 3),
        (918., 495., 938., 524., 2),
        (91., 453., 132., 453., 1),
    ]
    .into_iter()
    .enumerate()
    {
        let length = f64::hypot(ex - x, ey - y);
        let (dx, dy) = ((ex - x) / length, (ey - y) / length);
        let count = (length / 7.6).round() as i64;
        for i in 0..count {
            let r = |salt| hash(row as i64, i, salt);
            if i > 0 && i < count - 1 && r(430) < 0.12 {
                continue;
            }
            let k = if kind != 2 && r(431) < 0.23 { (kind + 1) % 4 } else { kind };
            let height = [2.18, 2.52, 1.52, 2.28][k] * (0.85 + 0.29 * r(432));
            let centre = (i as f64 + 0.5) * length / count as f64;
            for side in [-1., 1.] {
                let roots = std::array::from_fn(|j| {
                    let along = centre + (j as f64 - 2.) * length / count as f64 * 0.273;
                    let shift = side * 0.46 + 0.52 * (along * 0.21).sin() + 0.38 * (r(433 + j as u64) - 0.5);
                    [x + dx * along - dy * shift, y + dy * along + dx * shift]
                });
                if roots.iter().all(|&[u, v]| {
                    verge.contains(&Point::new(u, v))
                        && !props::clearing(u as f32, v as f32)
                        && !service::clearing(u as f32, v as f32)
                }) {
                    ribbon(&mut rows[k], ground, roots, height, (side > 0.) != (r(440) > 0.5));
                }
            }
        }
    }
    rows
}

fn ridges(ground: &Ground) -> [Mesh; 4] {
    let mut rows = std::array::from_fn(|_| Mesh::default());
    // Broken groups on the outer slopes, roughly across the line of sight.
    for i in -6..31 {
        for j in -6..23 {
            let r = |salt| hash(i, j, salt);
            let x = (i as f64 + r(340)) * 42.;
            let y = (j as f64 + r(341)) * 42.;
            if !(112. ..271.).contains(&margin(x as f32, y as f32)) || field(x, y, 87., 342) + r(343) < 0.26 {
                continue;
            }
            let (sin, cos) = ((y - 325.).atan2(x - 500.) + 0.66 * (r(344) - 0.5)).sin_cos();
            let roots = std::array::from_fn(|k| {
                let along = (k as f64 - 2.) * (12. + 5. * r(345));
                let bend = (r(346 + k as u64) - 0.5) * 6.;
                [x - along * sin + bend * cos, y + along * cos + bend * sin]
            });
            let kind = (r(352) * 4.) as usize;
            ribbon(&mut rows[kind], ground, roots, 10. + 6. * r(353), r(354) < 0.5);
        }
    }
    super::landscape::stands(|roots, kind, height, flip| panel(&mut rows[kind], roots, height, flip));
    rows
}

pub fn write(
    ground: &Ground,
    grass: &MultiPolygon,
    bank: &mut TextureZip,
    objects: &mut Objects,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<(), String> {
    let mut low = props::cards(&LOW, 1024, 256)?.unwrap_or_default();
    use super::november::{foliage, GRASS, HEDGE, NEEDLES};
    for ((_, _, pixels), key) in low.iter_mut().zip(LOW) {
        foliage(pixels, if key == "scrub_fir" { NEEDLES } else { GRASS });
    }
    let mut near = if low.is_empty() { vec![] } else { Vec::from(roadsides(ground, grass)) };
    if let Some(mut images) = props::cards(&HEDGES, 1024, 256)? {
        for (i, (width, _, pixels)) in images.iter_mut().enumerate() {
            foliage(pixels, HEDGE);
            rbr_btb_writer::roadside::hedge(pixels, *width as usize, i as u64 + 11);
        }
        low.extend(images);
        near.extend(hedges(ground, grass));
    }
    let mut far = props::cards(&FAR, 2048, 512)?.unwrap_or_default();
    for ((_, _, pixels), tone) in far.iter_mut().zip([NEEDLES, [0.88, 0.82, 0.62], HEDGE, NEEDLES]) {
        foliage(pixels, tone);
    }
    for (images, meshes, kind) in [(low, near, Kind::Shrub), (far, Vec::from(ridges(ground)), Kind::Ridge)] {
        let mut rows: Vec<_> = images
            .into_iter()
            .zip(meshes)
            .map(|((width, height, pixels), mesh)| Model { half_width: 0.5, width, height, pixels, mesh })
            .collect();
        scenery::write_cards(&mut rows, kind, bank, objects, sections, names)?;
    }
    Ok(())
}

#[test]
fn strips_follow_the_bank_and_skip_missing_roots() {
    let mut slope = Mesh::default();
    slope.face([[0., 0., 0.], [8., 4., 0.], [0., 0., -8.]]);
    let ground = Ground::new(&slope);
    let mut roots = std::array::from_fn(|i| [1. + i as f64, 1.]);
    let mut strip = Mesh::default();
    ribbon(&mut strip, &ground, roots, 1., true);
    assert_eq!(strip.positions.len(), 24);
    for (&[x, y, _], &[u, v]) in strip.positions.iter().zip(&strip.uvs) {
        assert!((y - (x * 0.5 + (0.9 - v) * super::M)).abs() < 1e-5);
        assert_eq!(u, (5. - x) / 4.);
    }
    roots[2] = [8., 8.];
    ribbon(&mut strip, &ground, roots, 1., false);
    assert_eq!(strip.positions.len(), 24);
}

#[test]
fn strips_leave_lanes_and_sight_lines_clear() {
    let plan = super::plan::build();
    let mut mesh = Mesh::flat(&plan.grass);
    super::landscape::basin(&mut mesh);
    let ground = Ground::new(&mesh);
    for (i, row) in roadsides(&ground, &plan.grass).iter().enumerate() {
        assert!(!row.positions.is_empty(), "{}", LOW[i]);
        assert_eq!(row.positions.len() % 24, 0);
        for quad in row.positions.chunks_exact(6) {
            let [x, _, z] = quad[0];
            assert!(ground.at((x + quad[1][0]) * 0.5, (z + quad[1][2]) * 0.5).is_some());
            if -z > 454. && x > 176. {
                assert!(i < 4 && quad[5][1] - quad[0][1] < 0.4 * super::M);
            }
        }
    }
    for row in hedges(&ground, &plan.grass) {
        assert!(!row.positions.is_empty());
        for [x, _, z] in row.positions {
            assert!(ground.at(x, z).is_some());
            assert!(!props::clearing(x, -z) && !service::clearing(x, -z));
        }
    }
    for row in ridges(&ground) {
        assert!(!row.positions.is_empty());
        assert!(row.positions.iter().all(|&[x, _, z]| margin(x, -z) > 70.));
    }
}

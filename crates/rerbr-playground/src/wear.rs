//! Visual deposits. Stone roots follow the gravel faces. Rubber sits just
//! above level pavement, below the painted rings and braking marks.
use super::{
    banks::hash,
    plan,
    surface::Floor,
    terrain::{ease, field},
    Mesh, UNITS_PER_METRE,
};
use geo::{Area, BooleanOps, Contains, MultiPolygon, Point, Polygon};
use rbr_btb_writer::{bank::TextureZip, materials, objects::Objects, road::Line, roadside};

pub fn stones(gravel: &Mesh) -> [Mesh; 2] {
    let mut chips: [Mesh; 2] = std::array::from_fn(|_| Mesh::default());
    for (tri, edge) in gravel.positions.chunks_exact(3).zip(gravel.edge.chunks_exact(3)) {
        if edge.iter().all(|&w| w < 0.25) {
            continue;
        }
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let area = ((b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])).abs() * 0.5;
        let x = (a[0] + b[0] + c[0]) / 3.;
        let z = (a[2] + b[2] + c[2]) / 3.;
        let random = |salt| hash((x * 100.) as i64, (z * 100.) as i64, salt) as f32;
        let patch = field(x as f64, -z as f64, 3.8, 73) as f32;
        let count = (area * (2.5 + 5. * patch).max(0.) + random(1)) as u64;
        for i in 0..count {
            let r = |s| random(2 + i * 8 + s);
            let u = r(0).sqrt();
            let weights = [1. - u, u * r(1), u * (1. - r(1))];
            let blend = |v: [f32; 3]| v[0] * weights[0] + v[1] * weights[1] + v[2] * weights[2];
            let grit = blend([edge[0], edge[1], edge[2]]);
            if grit < 0.15 + 0.7 * r(2) {
                continue;
            }
            let [x, y, z] = [0, 1, 2].map(|j| blend([a[j], b[j], c[j]]));
            let size = 0.017 + 0.064 * r(3).powi(2) * grit;
            let peak = [x, y + size * (0.29 + 0.41 * r(4)), z];
            let ring = |k: usize| {
                let angle = std::f32::consts::TAU * (r(5) + k as f32 / 5.);
                [x + size * angle.cos(), y - size * 0.23, z + size * angle.sin() * (0.55 + 0.48 * r(6))]
            };
            let mesh = &mut chips[usize::from(r(7) > 0.42)];
            for k in 0..5 {
                mesh.face([ring(k), peak, ring((k + 1) % 5)]);
            }
        }
    }
    chips
}

// A pair of tracks follows each sweep. Each pass has a different line and
// slip angle, so the marks fan out through the turn.
const SWEEPS: &[(&str, usize)] = &[
    ("M318 99 C318 43 353 23 392 39", 4),
    ("M330 56 C354 21 398 30 432 62", 2),
    ("M461 108 C464 143 434 160 402 170 Q363 183 369 205", 3),
    ("M330 302 C277 346 272 202 333 213 Q375 221 400 221", 5),
    ("M390 175 C344 207 391 240 459 207", 5),
    ("M456 208 C539 174 585 259 517 308", 4),
    ("M538 217 C568 260 535 339 454 313", 3),
    ("M454 312 C391 293 363 264 322 309", 3),
    ("M322 309 Q288 349 259 372", 3),
    ("M182 406 C79 428 54 305 114 282", 4),
    ("M82 337 C78 284 121 263 190 278", 3),
    ("M536 390 H511 C476 390 460 373 460 332 C460 281 368 262 330 302", 3),
    ("M300 334 C274 364 251 368 219 367 C181 366 140 319 140 378 V399", 2),
    ("M131 603 H50 C38 603 28 593 28 581 V543", 3),
    ("M506 603 Q543 603 562 602 M534 605 L590 605", 1),
];

fn marks(tarmac: &MultiPolygon) -> Mesh {
    let mut mesh = Mesh::default();
    for &(path, passes) in SWEEPS {
        for curve in plan::paths(path) {
            let line = Line::new(curve.0.iter().map(|p| [p.x, p.y, 0.]).collect(), vec![]);
            let n = line.length().ceil() as usize;
            for pass in 0..passes {
                let phase = pass as f64 * 2.39 + line.points[0][0];
                for side in [-1., 1.] {
                    let row = |i: usize| {
                        let t = i as f64 / n as f64;
                        let s = line.length() * t;
                        let ([x, y, _], _) = line.sample(s);
                        let (a, _) = line.sample(s - 2.);
                        let (b, _) = line.sample(s + 2.);
                        let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
                        let across =
                            side * 0.76 * super::UNITS_PER_METRE + 1.15 * phase.sin() + 0.75 * (phase + 4.8 * t).cos();
                        [-1., 1.].map(|sign| {
                            let d = across
                                + sign * super::UNITS_PER_METRE * (0.15 + 0.08 * (t * std::f64::consts::PI).sin());
                            [(x - d * angle.sin()) as f32, 0.008, -(y + d * angle.cos()) as f32]
                        })
                    };
                    let mut prev = row(0);
                    for i in 1..=n {
                        let next = row(i);
                        let [a, b] = prev;
                        let [d, c] = next;
                        prev = next;
                        if ![a, b, c, d].iter().all(|p| tarmac.contains(&Point::new(p[0] as f64, -p[2] as f64))) {
                            continue;
                        }
                        let u = (i - 1) as f32 / n as f32;
                        let v = i as f32 / n as f32;
                        mesh.positions.extend([a, d, c, a, c, b]);
                        mesh.normals.extend([[0., 1., 0.]; 6]);
                        mesh.uvs.extend([[0., u], [0., v], [1., v], [0., u], [1., v], [1., u]]);
                    }
                }
            }
        }
    }
    mesh
}

fn tread() -> Vec<u8> {
    let mut rgba = Vec::new();
    for y in 0..1024 {
        let v = y as f64 / 1023.;
        let pressure = ease(v / 0.18) * ease((1. - v) / 0.28);
        for x in 0..64 {
            let u = x as f64 / 63.;
            let rib = 0.76 + 0.24 * (u * 27.).cos();
            let edge = ease(u / 0.23) * ease((1. - u) / 0.23);
            let grain = 0.38 + 0.62 * hash(x, y, 11);
            let alpha = 155. * pressure * edge * rib * grain;
            rgba.extend([26, 24, 23, alpha as u8]);
        }
    }
    rgba
}

pub fn pavement(
    tarmac: &MultiPolygon,
    floor: &super::surface::Floor,
    bank: &mut TextureZip,
    objects: &mut Objects,
    sections: &mut String,
    names: &mut Vec<String>,
) -> Result<(), String> {
    let name = "yard\\shoulder";
    let texture = bank.put(shoulder_texture(), "dds")?;
    materials::section(sections, name, &texture, true);
    shoulders(tarmac, floor).write(objects, name, false)?;
    names.push(name.into());
    let name = "yard\\rubber";
    let texture = bank.put(rbr_image::encode(true, 64, 1024, tread()), "dds")?;
    materials::section(sections, name, &texture, true);
    marks(tarmac).write(objects, name, false)?;
    names.push(name.into());
    Ok(())
}

#[test]
fn rubber_fades_at_both_ends_and_blends_over_the_road() {
    let pixels = tread();
    let alpha = |x: usize, y: usize| pixels[4 * (64 * y + x) + 3];
    for x in 0..64 {
        assert_eq!((alpha(x, 0), alpha(x, 1023)), (0, 0));
    }
    let bytes = rbr_image::encode(true, 64, 1024, pixels);
    assert_eq!(rbr_btb::scene::alpha(&bytes), rbr_btb::scene::Alpha::Translucent);
    let plan = plan::build();
    let mesh = marks(&plan.tarmac);
    assert!(!mesh.positions.is_empty());
    assert_eq!(mesh.positions.len(), mesh.uvs.len());
    for [x, y, z] in mesh.positions {
        assert!(y > 0. && y < 0.015);
        assert!(plan.tarmac.contains(&Point::new(x as f64, -z as f64)));
    }
}

#[test]
fn chips_only_grow_on_loose_shoulders() {
    let mut mesh = Mesh::default();
    mesh.face([[0., 0., 0.], [8., 0., 0.], [0., 0., -8.]]);
    mesh.edge = vec![0.; 3];
    assert!(stones(&mesh).iter().all(|m| m.positions.is_empty()));
    mesh.edge.fill(1.);
    let chips = stones(&mesh);
    assert!(chips.iter().any(|m| !m.positions.is_empty()));
    for chip in chips {
        for face in chip.positions.chunks_exact(3) {
            assert!(face[0][1] < 0. && face[1][1] > 0. && face[2][1] < 0.);
        }
    }
}

// Identical repairs on both halves of the atlas so a change in tree
// cover only changes the amount of leaf litter. Pad against mip bleed.
fn shoulder_texture() -> Vec<u8> {
    let mut pixels = Vec::with_capacity(256 * 4096 * 4);
    for y in 0..4096 {
        let s = (y as f64 + 0.5) * roadside::PERIOD / 4096.;
        for litter in [0.04, 0.95] {
            for x in 0..128 {
                let d = ((x as f64 - 3.5) / 120.).clamp(0., 1.) * roadside::WIDTH;
                let mut pixel = roadside::edge(s, d, 17, litter, true);
                // A faint dust film keeps the DDS in the blended pass and tapers to clear.
                pixel[3] = pixel[3].max((10. * ease((roadside::WIDTH - d) / 0.25)) as u8);
                pixels.extend(pixel);
            }
        }
    }
    rbr_image::encode(true, 256, 4096, pixels)
}

fn shoulders(tarmac: &MultiPolygon, floor: &Floor) -> Mesh {
    let mut mesh = Mesh::default();
    for polygon in tarmac {
        for (hole, ring) in polygon.rings().enumerate() {
            let mut path = Polygon::new(ring.clone(), vec![]);
            // Traverse with pavement on the left, including traffic islands.
            if (path.signed_area() < 0.) == (hole == 0) {
                path.exterior_mut(|r| r.0.reverse());
            }
            let line = Line::new(path.exterior().0.iter().map(|p| [p.x, p.y, 0.]).collect(), vec![]);
            let length = line.length();
            if length < 5. * UNITS_PER_METRE {
                continue;
            }
            let count = (length / UNITS_PER_METRE).ceil() as usize;
            let tiles = (length / (UNITS_PER_METRE * roadside::PERIOD)).round().max(1.);
            let row = |i: usize| {
                let s = length * i as f64 / count as f64;
                let sample = |d: f64| line.sample((s + d).rem_euclid(length)).0;
                let [x, y, _] = sample(0.);
                let (a, b) = (sample(-0.7), sample(0.7));
                let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
                let at = |d: f64| [(x - angle.sin() * d) as f32, 0.005, -(y + angle.cos() * d) as f32];
                let pair = [at(0.04), at(roadside::WIDTH * UNITS_PER_METRE)];
                let inside = pair.iter().all(|p| polygon.contains(&Point::new(p[0] as f64, -p[2] as f64)));
                (pair, inside, floor.cover(at(-9.))[1], (tiles * s / length) as f32)
            };
            let mut prev = row(0);
            for i in 1..=count {
                let ([a, b], ok, shade, u) = prev;
                prev = row(i);
                let ([d, c], valid, cover, v) = prev;
                let up = |p: [f32; 3], q: [f32; 3]| (p[2] - a[2]) * (q[0] - a[0]) - (p[0] - a[0]) * (q[2] - a[2]);
                if !ok || !valid || up(d, c) <= 0. || up(c, b) <= 0. {
                    continue;
                }
                let edge = if shade + cover > 0.16 { 132. } else { 4. } / 256.;
                let inner = edge + 120. / 256.;
                mesh.positions.extend([a, d, c, a, c, b]);
                mesh.normals.extend([[0., 1., 0.]; 6]);
                mesh.uvs.extend([[edge, u], [edge, v], [inner, v], [edge, u], [inner, v], [inner, u]]);
            }
        }
    }
    mesh
}

#[test]
fn shoulder_stays_on_pavement_around_islands() {
    use geo::polygon;
    let road = polygon![
        exterior: [(x:0.,y:0.),(x:40.,y:0.),(x:40.,y:40.),(x:0.,y:40.)],
        interiors: [[(x:10.,y:10.),(x:30.,y:10.),(x:30.,y:30.),(x:10.,y:30.)]]
    ];
    let mesh = shoulders(&MultiPolygon(vec![road.clone()]), &Floor::default());
    assert!(mesh.positions.len() > 800);
    for [x, _, z] in mesh.positions {
        assert!(road.contains(&Point::new(x as f64, -z as f64)));
    }
    assert_eq!(rbr_btb::scene::alpha(&shoulder_texture()), rbr_btb::scene::Alpha::Translucent);
}

//! Provisional longitudinal profiles. Replace a rectangle of the gravel
//! mesh per lane so drawing and tyre contact use the same triangles.
use super::{Mesh, M, UNITS_PER_METRE};

use geo::{BooleanOps, MultiPolygon, Rect};
use rbr_btb_writer::road::Line;

#[derive(Clone, Copy)]
pub enum Course {
    Mixed,
    /// Same line as free roam, with an ordinary finish before returning to the spawn.
    Verification,
    Jumps,
    Washboard,
    Smooth,
}

// Jump, washboard and both braking lanes are eight metres wide.
pub(super) const HALF: i32 = 6;

impl Course {
    pub fn route(self, mixed: Line) -> (Line, f64) {
        let line = self.path(mixed);
        let width = if matches!(self, Self::Mixed | Self::Verification) { 7. } else { 8. };
        let points = line.points.iter().map(|p| p.map(|x| x / UNITS_PER_METRE)).collect();
        let line = Line::new(points, vec![width; line.points.len()]);
        let finish = if matches!(self, Self::Mixed) { line.length() } else { line.length() - 55. };
        (line, finish)
    }

    fn path(self, mixed: Line) -> Line {
        let (start, end, y, profile) = match self {
            Self::Mixed | Self::Verification => return mixed,
            Self::Jumps => (175, 800, -470., jumps as fn(f32) -> f32),
            Self::Smooth => (293, 705, -559., (|_| 0.) as fn(f32) -> f32),
            Self::Washboard => (293, 705, -515., ribs as fn(f32) -> f32),
        };
        let points = (start..=end).map(|x| [x as f64, y, profile(x as f32) as f64]).collect::<Vec<_>>();
        Line::new(points, vec![])
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) fn jumps(x: f32) -> f32 {
    let ramp =
        |start, crest, end, foot| smooth((x - start) / (crest - start)) * (1. - smooth((x - end) / (foot - end)));
    M * (0.6 * ramp(310., 330., 330., 350.) + 1.5 * ramp(426., 465., 475., 514.) + big_jump(x))
}

// Round both ends of a constant grade. Integrating a trapezoidal
// slope gives a continuous tangent at takeoff, crest and runout.
fn bank(x: f32, length: f32, entry: f32, exit: f32) -> f32 {
    let grade = 3. / (length - (entry + exit) * 0.5);
    let x = x.clamp(0., length);
    if x < entry {
        grade * x * x / (2. * entry)
    } else if x > length - exit {
        3. - grade * (length - x).powi(2) / (2. * exit)
    } else {
        grade * (x - entry * 0.5)
    }
}

fn big_jump(x: f32) -> f32 {
    let distance = (x - 635.) / M;
    if distance <= 0. {
        bank(43. + distance, 43., 14., 6.5)
    } else {
        // Read the bank backwards. Ease into the descent over 26 m,
        // hold the grade through fast landings, then blend out over 18 m.
        bank(50. - distance, 50., 18., 26.)
    }
}

fn ribs(x: f32) -> f32 {
    // 2 m wavelength, feather the ends to avoid a step.
    M * 0.025 * (std::f32::consts::PI * (x - 420.) / M).sin() * smooth((x - 420.) / 6.) * smooth((580. - x) / 6.)
}

fn washboard_fade(x: f32, across: f32) -> f32 {
    smooth((6. - across.abs()) / 3.) * smooth((x - 420.) / 6.) * smooth((580. - x) / 6.)
}

// Traffic polishes the low points and leaves more loose limestone on
// the crests. Use the existing packed-gravel blend on the shaped vertices.
fn washboard_wear(x: f32, across: f32, base: f32, variation: f32) -> f32 {
    let crest = (std::f32::consts::PI * (x - 420.) / M).sin();
    let trough = smooth((0.2 - crest) / 1.2);
    let rib = 0.38 * base + 0.66 * trough * (0.92 + 0.15 * variation);
    base + washboard_fade(x, across) * (rib.min(1.) - base)
}

#[test]
fn washboard_gravel_follows_the_profile_and_feathers_into_flat_gravel() {
    let base = 0.45;
    let crest = 420. + 12.5 * M;
    let low = crest + M;
    assert!(ribs(crest) > 0. && ribs(low) < 0.);
    assert!(washboard_wear(crest, 0., base, 0.) < base);
    assert!(washboard_wear(low, 0., base, 0.) > base);
    assert_eq!(washboard_wear(crest, 6., base, 0.), base);
    assert_eq!(washboard_wear(580., 0., base, 0.), base);
}

pub fn shoulders() -> MultiPolygon {
    MultiPolygon(vec![
        Rect::new((310., 455.), (710., 464.)).to_polygon(),
        Rect::new((310., 476.), (710., 485.)).to_polygon(),
    ])
}

pub fn gravel(area: &MultiPolygon, turf: &mut Mesh) -> Mesh {
    let first_bank = turf.positions.len();
    let mut flat = area.clone();
    let mut mesh = Mesh::default();
    // Keep fine sampling where height changes. Longer flat panels carry the
    // same tyre tracks through the run-ups, run-outs and gravel braking strip.
    for (start, end, y, step) in [
        (180, 310, 470, 5.),
        (310, 710, 470, 1.),
        (710, 820, 470, 5.),
        (295, 420, 515, 5.),
        (420, 580, 515, 0.125),
        (580, 705, 515, 5.),
        (60, 930, 559, 6.),
    ] {
        let half = HALF;
        let bank = y == 470 && start == 310;
        let patch = Rect::new((start as f64, (y - half) as f64), (end as f64, (y + half) as f64)).to_polygon();
        flat = flat.difference(&patch);
        let extent = if bank { 15 } else { half };
        let offsets = [-15, -13, -11, -9, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 9, 11, 13, 15];
        let count = ((end - start) as f32 / step) as usize;
        for i in 0..count {
            let point = |i: usize, dy: f32| {
                let x = start as f32 + i as f32 * step;
                let rise = match y {
                    470 => jumps(x) * smooth((15. - dy.abs()) / 11.),
                    515 => ribs(x) * smooth((6. - dy.abs()) / 3.),
                    _ => 0.,
                };
                [x, rise, -(y as f32 + dy)]
            };
            for pair in offsets.windows(2).filter(|p| p[0] >= -extent && p[1] <= extent) {
                let mesh = if (-half..half).contains(&pair[0]) { &mut mesh } else { &mut *turf };
                let (t, u) = (pair[0] as f32, pair[1] as f32);
                let [a, b, c, d] = [point(i, t), point(i + 1, t), point(i + 1, u), point(i, u)];
                mesh.face([a, b, c]);
                mesh.face([a, c, d]);
            }
        }
    }
    // Feather loose gravel into the jump banks. The road and the bank share
    // the same weight at six units, while the spill width varies outside.
    let shoulder = |x: f32, z: f32| {
        let d = (z + 470.).abs();
        let noise = |scale, salt| super::terrain::field(x as f64, -z as f64, scale, salt) as f32;
        let width = 2.1 + 0.9 * noise(6., 71) + 0.74 * noise(1.7, 72);
        smooth((x - 310.) / 12.) * smooth((710. - x) / 12.) * smooth(1. - (d - 6.).abs() / width)
    };
    turf.edge.resize(first_bank, 0.);
    turf.edge.extend(turf.positions[first_bank..].iter().map(|&[x, _, z]| shoulder(x, z)));
    // Packed lines stay visible over the crest without changing the measured profile.
    for (&[x, _, z], normal) in mesh.positions.iter().zip(&mut mesh.normals) {
        let (centre, start, end, half) = if z > -490. {
            (470., 180., 820., 6.)
        } else if z > -535. {
            (515., 295., 705., 6.)
        } else {
            (559., 60., 930., HALF as f32)
        };
        let fade = smooth((x - start) / 24.) * smooth((end - x) / 24.);
        let noise = |size, salt| super::terrain::field(x as f64, -z as f64, size, salt) as f32;
        let wander = 0.65 * super::terrain::field(x as f64, centre as f64, 33., 66) as f32;
        let d = (z + centre + wander).abs();
        let rut = smooth(1. - (d - 0.8 * M).abs() / 1.32) * (0.74 + 0.24 * noise(11., 67));
        let stain = smooth(0.35 + 0.72 * noise(5., 68));
        let braking = if centre == 559. { smooth((x - 505.) / 45.) * smooth((750. - x) / 140.) } else { 0. };
        let wear = fade * (rut + (0.42 + 0.38 * braking) * stain + 0.26 * braking * smooth(1. - d / 4.)).min(1.);
        mesh.wear.push(if centre == 515. {
            // The real ridges are low. Boost their longitudinal shading
            // near the wheel tracks without raising the running surface.
            let strength = 1. + 0.9 * washboard_fade(x, z + centre);
            normal[0] *= strength;
            let length = normal[0].hypot(normal[1]).hypot(normal[2]);
            *normal = normal.map(|v| v / length);
            washboard_wear(x, z + centre, wear, noise(6., 87))
        } else {
            wear
        });
        let loose = smooth(((z + centre).abs() - half + 2.2 + noise(5., 69)) / 2.6);
        mesh.edge.push(if centre == 470. && (310.0..=710.).contains(&x) {
            shoulder(x, z).max(fade * loose)
        } else {
            fade * loose
        });
    }
    let rest = Mesh::flat(&flat);
    mesh.positions.extend(rest.positions);
    mesh.normals.extend(rest.normals);
    mesh
}

#[test]
fn profiles_return_to_grade() {
    for x in [310., 350., 514., 710., 711.] {
        assert_eq!(jumps(x), 0.);
    }
    assert_eq!(jumps(635.) / M, 3.);
    assert_eq!(ribs(420.), 0.);
    assert_eq!(ribs(580.), 0.);
    for i in 0..45 {
        let peak = 420. + (6.5 + 2. * i as f32) * M;
        assert!((ribs(peak) / M - 0.025).abs() < 1e-5);
        assert!((ribs(peak + M) / M + 0.025).abs() < 1e-5);
    }
}

// All boards and painted lines share one origin, 350 m east of the site boundary.
pub fn brake_station(metres: i32) -> f64 {
    (350. + metres as f64) * UNITS_PER_METRE
}

// Visual only. Leave the grip of the underlying material unchanged.
pub fn paint() -> Mesh {
    let mut mesh = Mesh::default();
    let mut quad = |[a, b, c, d]: [[f32; 2]; 4]| {
        for face in [[a, b, c], [a, c, d]] {
            mesh.face(face.map(|[x, y]| [x, 0.015, -y]));
        }
    };
    for centre in [130., 340.] {
        for r in [22.5, 45.] {
            for i in 0..240 {
                if r == 45. && i % 8 >= 5 {
                    continue;
                }
                let p = |i: i32, r: f32| {
                    let a = std::f32::consts::TAU * i as f32 / 240.;
                    [140. + r * a.cos(), centre + r * a.sin()]
                };
                quad([p(i, r), p(i, r + 0.35), p(i + 1, r + 0.35), p(i + 1, r)]);
            }
        }
    }
    for y in [559., 603.] {
        for metres in (-300..=250).step_by(50) {
            let t = brake_station(metres) as f32;
            let half = if matches!(metres, -300 | 0 | 200) { HALF as f32 - 0.5 } else { 2. };
            quad([[t, y - half], [t + 0.55, y - half], [t + 0.55, y + half], [t, y + half]]);
        }
    }
    mesh
}

// Flexible sight posts outside the driving surface. Double bands mark
// the crests and washboard limits. Single bands measure the landing.
pub fn posts(ground: &super::verges::Ground, white: &mut Mesh) -> Mesh {
    let mut orange = Mesh::default();
    let mut pair = |x: f32, y: f32, double: bool| {
        for side in [-1., 1.] {
            let z = -y + side * 7.;
            let base = ground.at(x, z).expect("post on turf");
            let point = |i: i32, h| {
                let a = std::f32::consts::FRAC_PI_3 * i as f32;
                [x + M * 0.095 * a.cos(), base + M * h, z + M * 0.095 * a.sin()]
            };
            for (bottom, top, band) in
                [(-0.15, 0.53, false), (0.53, 0.71, double), (0.71, 0.87, false), (0.87, 1.15, true)]
            {
                let mesh = if band { &mut orange } else { &mut *white };
                for i in 0..6 {
                    let [a, b, c, d] = [point(i, bottom), point(i, top), point(i + 1, top), point(i + 1, bottom)];
                    mesh.face([a, b, c]);
                    mesh.face([a, c, d]);
                }
            }
            for i in 1..5 {
                orange.face([point(0, 1.15), point(i + 1, 1.15), point(i, 1.15)]);
            }
        }
    };
    for x in [330., 465., 635., 650., 665., 680., 695., 710.] {
        pair(x, 470., x <= 635.);
    }
    for x in [420., 580.] {
        pair(x, 515., true);
    }
    orange
}

#[test]
fn banks_fit_the_grass_and_the_jump_returns_gradually() {
    use geo::Area;
    let plan = super::plan::build();
    assert!(shoulders().difference(&plan.grass).unsigned_area() < 0.001);
    for x in 310..710 {
        let t = x as f32;
        let grade = jumps(t + 1.) - jumps(t);
        let change = (grade - (jumps(t) - jumps(t - 1.))).abs();
        if x >= 635 {
            assert!((-0.108..0.).contains(&grade));
            // The crest also includes the steeper takeoff tangent.
            assert!(change < if x == 635 { 0.0062 } else { 0.0042 }, "grade change {change} at {x}");
        } else {
            assert!(grade.abs() <= 0.101);
            assert!(change < 0.019);
        }
    }
}

#[test]
fn touchdown_zone_keeps_descending_before_the_runout() {
    let height = |metres| big_jump(635. + metres * M);
    assert_eq!(height(0.), 3.);
    for d in [26., 28., 30.] {
        let grade = (height(d + 2.) - height(d)) / 2.;
        assert!((-0.108..-0.106).contains(&grade));
    }
    assert!(height(49.) < 0.004);
    assert_eq!(height(50.), 0.);
}

#[test]
fn verification_follows_the_mixed_lap_with_runout() {
    let plan = super::plan::build();
    let (line, finish) = Course::Verification.route(plan.lap.clone());
    let (mixed, length) = Course::Mixed.route(plan.lap);
    assert_eq!(line.points, mixed.points);
    assert!((finish - (length - 55.)).abs() < 1e-5);
    assert!((3500.0..3550.0).contains(&finish));
}

#[test]
fn suspension_runs_start_and_finish_on_level_gravel() {
    use geo::{Contains, Point};
    for course in [Course::Jumps, Course::Washboard, Course::Smooth] {
        let plan = super::plan::build();
        let (line, finish) = course.route(plan.lap);
        for &[x, y, _] in &line.points {
            assert!(plan.gravel.contains(&Point::new(x * UNITS_PER_METRE, -y * UNITS_PER_METRE)));
        }
        for at in [0., finish, finish + 15., line.length()] {
            assert_eq!(line.sample(at).0[2], 0.);
        }
        assert!((line.length() - finish - 55.).abs() < 1e-5);
    }
}

// The amber segments on the SVG are the inside targets for the drift line.
// Clip paint to the sealed surface and leave the measured rings clear.
pub fn clipping(plan: &super::plan::Plan) -> Mesh {
    use geo::{Contains, Point};
    let mut paint = Mesh::default();
    for line in &plan.clipping {
        let point = |s, off| {
            let ([x, y, _], [dx, dy, _]) = line.sample(s);
            [(x - dy * off) as f32, 0.012, -((y + dx * off) as f32)]
        };
        for i in 0..line.length() as usize {
            if i % 6 >= 4 {
                continue;
            }
            let t = i as f64;
            let quad = [point(t, -0.36), point(t + 1., -0.36), point(t + 1., 0.36), point(t, 0.36)];
            if quad.iter().all(|&[x, _, z]| {
                let r = (x - 140.).hypot(z + 340.);
                (r - 45.).abs() > 1. && (r - 22.5).abs() > 1. && plan.tarmac.contains(&Point::new(x as f64, -z as f64))
            }) {
                let [a, b, c, d] = quad;
                paint.face([a, b, c]);
                paint.face([a, c, d]);
            }
        }
    }
    paint
}

#[test]
fn drift_targets_follow_the_five_planned_arcs() {
    let plan = super::plan::build();
    let paint = clipping(&plan);
    assert_eq!(plan.clipping.len(), 5);
    for line in &plan.clipping {
        assert!(paint.positions.iter().any(|&[x, _, z]| rbr_btb_writer::road::project(
            line,
            [x as f64, -z as f64, 0.]
        )
        .1 < 0.5));
    }
}

#[test]
fn loose_gravel_matches_across_the_jump_banks() {
    let mut turf = Mesh::default();
    let road = gravel(&MultiPolygon::empty(), &mut turf);
    for mesh in [&road, &turf] {
        assert_eq!(mesh.edge.len(), mesh.positions.len());
        let mut seam = 0;
        for (&[x, _, z], &weight) in mesh.positions.iter().zip(&mesh.edge) {
            if (322.0..=698.0).contains(&x) && (z + 470.).abs() == 6. {
                assert_eq!(weight, 1.);
                seam += 1;
            }
        }
        assert!(seam > 700);
    }
}

#[test]
fn washboard_has_two_metre_ribs_under_both_wheels() {
    let road = gravel(&MultiPolygon::empty(), &mut Mesh::default());
    for side in [-1., 1.] {
        for (x, mm) in [(450.75, 25.), (452.25, -25.), (453.75, 25.)] {
            assert!(road.positions.iter().any(|&[east, height, south]| east == x
                && south == -515. + side
                && (height / M * 1000. - mm).abs() < 0.01));
        }
    }
}

#[test]
fn flat_run_ins_and_brake_strip_carry_wear_without_changing_height() {
    let road = gravel(&MultiPolygon::empty(), &mut Mesh::default());
    for (start, end, centre, half) in [
        (180., 310., 470., 6.),
        (710., 820., 470., 6.),
        (295., 420., 515., 6.),
        (580., 705., 515., 6.),
        (60., 930., 559., HALF as f32),
    ] {
        let mut packed = false;
        let mut loose = false;
        for (i, &[x, h, z]) in road.positions.iter().enumerate() {
            let d = (z + centre).abs();
            if x > start && x < end && d <= half {
                assert_eq!(h, 0.);
                packed |= d <= 2. && road.wear[i] > 0.65;
                loose |= d == half && road.edge[i] > 0.85;
            }
        }
        assert!(packed && loose, "missing tyre wear or loose shoulder at {start}, {centre}");
    }
}

//! Adapted from rbr-track-maker's props::chevron and rally::arrow_board
//! (staging/track-maker a8e4a2972). Board sizes are in metres. The boards
//! are visual only and face the approaching driver on the forward route.
use super::{plan::Plan, props::Placement, verges::Ground, Mesh};
use geo::{Contains, Point};

struct Board {
    foot: [f32; 3],
    front: [f32; 2],
}

impl Board {
    fn new(ground: &super::verges::Ground, x: f64, z: f64, dx: f64, dz: f64) -> Self {
        let d = dx.hypot(dz);
        Self {
            foot: [x as f32, ground.at(x as f32, z as f32).expect("board on turf"), z as f32],
            front: [(dx / d) as f32, (dz / d) as f32],
        }
    }

    fn point(&self, x: f32, y: f32, depth: f32) -> [f32; 3] {
        let [a, b, c] = self.foot;
        let [u, v] = self.front;
        [a + super::M * (-v * x + u * depth), b + super::M * y, c + super::M * (u * x + v * depth)]
    }

    fn panel(&self, mesh: &mut Mesh, half: f32, lo: f32, hi: f32, depth: f32) {
        let p = |x, y| self.point(x, y, depth);
        let [a, b, c, d] = [p(-half, lo), p(-half, hi), p(half, hi), p(half, lo)];
        if depth < 0. {
            mesh.face([a, c, b]);
            mesh.face([a, d, c]);
        } else {
            mesh.face([a, b, c]);
            mesh.face([a, c, d]);
        }
    }

    fn post(&self, steel: &mut Mesh, offset: f32, top: f32) {
        let ring = |i: i32, h| {
            let a = i as f32 * std::f32::consts::FRAC_PI_3;
            self.point(offset + 0.035 * a.cos(), h, 0.035 * a.sin())
        };
        for i in 0..6 {
            let [a, b, c, d] = [ring(i, -0.4), ring(i + 1, -0.4), ring(i + 1, top), ring(i, top)];
            steel.face([a, b, c]);
            steel.face([a, c, d]);
        }
    }

    // Seven-segment figures facing the driver on the eastbound strips.
    fn distance(&self, metres: u32, steel: &mut Mesh, white: &mut Mesh, ink: &mut Mesh) {
        for x in [-0.62, 0.62] {
            self.post(steel, x, 1.56);
        }
        self.panel(steel, 0.86, 0.67, 1.63, -0.04);
        self.panel(white, 0.86, 0.67, 1.63, 0.04);
        let text = metres.to_string();
        for (i, digit) in text.chars().enumerate() {
            let x = 0.49 * (i as f32 - (text.len() - 1) as f32 * 0.5);
            let segments = match digit {
                '0' => "abcdef",
                '1' => "bc",
                '2' => "abged",
                '5' => "afgcd",
                _ => unreachable!(),
            };
            for (segment, dx, dy) in [
                ('a', 0., 0.34),
                ('b', 0.17, 0.17),
                ('c', 0.17, -0.17),
                ('d', 0., -0.34),
                ('e', -0.17, -0.17),
                ('f', -0.17, 0.17),
                ('g', 0., 0.),
            ] {
                if !segments.contains(segment) {
                    continue;
                }
                let (w, h) = if dx == 0. { (0.205, 0.04) } else { (0.04, 0.13) };
                let p = |u: f32, v: f32| self.point(x + dx + u, 1.15_f32 + dy + v, 0.05);
                let [a, b, c, d] = [p(-w, -h), p(-w, h), p(w, h), p(w, -h)];
                ink.face([a, b, c]);
                ink.face([a, c, d]);
            }
        }
    }

    fn chevron(&self, right: bool, steel: &mut Mesh, white: &mut Mesh, red: &mut Mesh) {
        for x in [-0.28, 0.28] {
            self.post(steel, x, 1.5);
        }
        self.panel(steel, 0.43, 0.87, 1.43, -0.04);
        self.panel(white, 0.43, 0.87, 1.43, 0.04);
        self.panel(red, 0.4, 0.9, 1.4, 0.045);
        let s = if right { 1. } else { -1. };
        for dy in [-0.2, 0.2] {
            let p = |x: f32, y| self.point(s * x, y, 0.05);
            let mut arm = [p(-0.2, 1.15 + dy), p(0.2, 1.15), p(0.11, 1.15), p(-0.29, 1.15 + dy)];
            if dy * s < 0. {
                arm.reverse();
            }
            let [a, b, c, d] = arm;
            white.face([a, b, c]);
            white.face([a, c, d]);
        }
    }
}

pub(super) fn bends(plan: &Plan, ground: &Ground) -> Vec<Vec<Placement>> {
    let mut groups = Vec::new();
    // Anchor boards by bend so moving the start does not move the signs.
    for (x, y, right) in [
        (34., 597., true),
        (956., 597., true),
        (938., 157., true),
        (832., 208., false),
        (727., 321., true),
        (884., 347., false),
        (662., 202., false),
        (347., 41., true),
    ] {
        let (station, _) = rbr_btb_writer::road::project(&plan.lap, [x, -y, 0.]);
        let mut group = Vec::new();
        let mut place = |key, x: f64, z: f64, s| {
            if plan.grass.contains(&Point::new(x, -z)) {
                let ([a, b, _], _) = plan.lap.sample(s - 28.);
                let board = Board::new(ground, x, z, a - x, b - z);
                let [u, v] = board.front;
                group.push((key, x as f32, -z as f32, u.atan2(-v).to_degrees()));
            }
        };
        // The small plate on the winding-road sign specifies 40 metres.
        if x == 938. || x == 727. {
            let s = station - 40. * super::UNITS_PER_METRE;
            let ([x, z, _], [u, v, _]) = plan.lap.sample(s);
            place("be_bends", x + v * 9., z - u * 9., s);
        }
        for s in [station - 10., station, station + 10.] {
            let ([x, z, _], [u, v, _]) = plan.lap.sample(s);
            let offset = if y > 550. { 13. } else { 8. };
            let side = if right { offset } else { -offset };
            let (x, z) = (x - v * side, z + u * side);
            place(if right { "be_chevron_right" } else { "be_chevron_left" }, x, z, s);
        }
        groups.push(group);
    }
    groups
}

pub fn draw(fallback: &[Vec<Placement>], ground: &Ground, white: &mut Mesh, orange: &mut Mesh) -> [Mesh; 3] {
    let [mut steel, mut red, mut ink] = [Mesh::default(), Mesh::default(), Mesh::default()];
    for &(key, x, y, angle) in fallback.iter().flatten() {
        if key != "be_bends" {
            let (u, v) = f64::from(angle).to_radians().sin_cos();
            Board::new(ground, x.into(), -f64::from(y), u, -v).chevron(
                key == "be_chevron_right",
                &mut steel,
                white,
                &mut red,
            );
        }
    }
    for (x, y) in [(285., 470.), (410., 470.), (570., 470.), (395., 515.)] {
        for side in [-7., 7.] {
            let sign = Board::new(ground, x, -y + side, -1., 0.);
            sign.post(&mut steel, 0., 1.24);
            sign.panel(&mut steel, 0.3, 0.85, 1.25, -0.04);
            sign.panel(orange, 0.3, 0.85, 1.25, 0.04);
            sign.panel(&mut ink, 0.035, 1., 1.21, 0.045);
            sign.panel(&mut ink, 0.03, 0.9, 0.96, 0.045);
        }
    }
    // Zero is the brake line. Count metres into the stopping zone.
    for y in [559., 603.] {
        for metres in (0..=200).step_by(50) {
            let offset = f64::from(super::lanes::HALF) + 2.5;
            for side in [-offset, offset] {
                let board = Board::new(ground, super::lanes::brake_station(metres), -y + side, -1., 0.);
                let colour = if metres == 0 || metres == 200 { &mut red } else { &mut ink };
                board.distance(metres as u32, &mut steel, white, colour);
            }
        }
    }
    [steel, red, ink]
}

// Halfway between the 50 m paint marks. Black panels face both approaches.
// Keep the two turnarounds free and use the existing paint and ink batches.
pub fn delineators(ground: &Ground, white: &mut Mesh, ink: &mut Mesh) {
    for y in [559., 603.] {
        for metres in (-275..=225).step_by(50) {
            for side in [-1., 1.] {
                let z = -y + side * (f64::from(super::lanes::HALF) + 1.65);
                let board = Board::new(ground, super::lanes::brake_station(metres), z, -1., 0.);
                super::service::box_at(white, board.point(0., -0.08, 0.), [0.13, 1.03, 0.08]);
                for face in [-1., 1.] {
                    board.panel(ink, 0.065, 0.62, 0.87, face * 0.042);
                    board.panel(white, 0.026, 0.69, 0.81, face * 0.044);
                }
            }
        }
    }
}

#[test]
fn signs_clear_the_driving_surface() {
    let plan = super::plan::build();
    let grass = Mesh::flat(&plan.grass);
    let ground = Ground::new(&grass);
    let groups = bends(&plan, &ground);
    assert_eq!(groups.iter().flatten().filter(|p| p.0 == "be_bends").count(), 2);
    let [steel, red, ink] = draw(&groups, &ground, &mut Mesh::default(), &mut Mesh::default());
    // Eight triples of chevrons plus four copies of the red 0 and 200 boards.
    assert_eq!(red.positions.len(), 8 * 3 * 6 + 4 * (6 + 17) * 6);
    // Caution marks and the 50, 100 and 150 boards.
    assert_eq!(ink.positions.len(), 4 * 2 * 12 + 4 * (11 + 14 + 13) * 6);
    let [mut posts, mut bands] = std::array::from_fn(|_| Mesh::default());
    delineators(&ground, &mut posts, &mut bands);
    assert!(!posts.positions.is_empty());
    for &[x, _, z] in steel.positions.iter().chain(&posts.positions).chain(&bands.positions) {
        assert!(plan.grass.contains(&Point::new(x as f64, -z as f64)), "sign at {x}, {z}");
    }
}

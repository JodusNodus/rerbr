//! Outside rail of the inner drift loop. Leave the infield open and stop
//! each run short of the adjoining roads, including the mixed lap.
use super::{plan::Plan, verges::Ground, Mesh, M};
use geo::{Area, Buffer, Contains, Point, Polygon};
use rbr_btb_writer::road::Line;

type P = [f32; 3];

struct Station {
    foot: P,
    inward: [f32; 2],
}

impl Station {
    fn point(&self, depth: f32, height: f32) -> P {
        let [x, h, z] = self.foot;
        let [u, v] = self.inward;
        [x + M * depth * u, h + M * height, z + M * depth * v]
    }
}

fn quad(m: &mut Mesh, [a, b, c, d]: [P; 4]) {
    m.face([a, b, c]);
    m.face([a, c, d]);
}

// A 2.4 m grass shoulder beyond the 8 plan-unit half width. Sample equal
// lengths on the offset itself so the tight return has the same post spacing.
fn runs(plan: &Plan, ground: &Ground) -> Vec<Vec<Station>> {
    let area = Polygon::new(plan.drift.clone(), vec![]).buffer(8. + 2.4 * super::UNITS_PER_METRE);
    let outside = &area.0[0];
    let mut points = outside.exterior().0.iter().map(|p| [p.x, p.y, 0.]).collect::<Vec<_>>();
    if outside.signed_area() < 0. {
        points.reverse();
    }
    let line = Line::new(points, vec![]);
    let count = (line.length() / (2. * super::UNITS_PER_METRE)).ceil() as usize;
    let step = line.length() / count as f64;
    let turf = plan.grass.buffer(-2.65);
    let sample = |s: f64| line.sample(s.rem_euclid(line.length())).0;
    let clear = |s: f64| {
        let [x, y, _] = sample(s);
        turf.contains(&Point::new(x, y))
    };
    // Start in an opening so the closing seam never splits a run.
    let gap = (0..count).find(|i| !clear(*i as f64 * step)).expect("drift loop has access roads");
    let mut runs = Vec::new();
    let mut run = Vec::new();
    for i in gap..=gap + count {
        let s = i as f64 * step;
        if ![s - step * 0.5, s, s + step * 0.5].into_iter().all(clear) {
            if run.len() >= 4 {
                runs.push(std::mem::take(&mut run));
            }
            run.clear();
            continue;
        }
        let [x, y, _] = sample(s);
        let [a, b, _] = sample(s - step);
        let [c, d, _] = sample(s + step);
        let length = (c - a).hypot(d - b);
        let (x, z) = (x as f32, -(y as f32));
        run.push(Station {
            foot: [x, ground.at(x, z).expect("guardrail on grass"), z],
            inward: [((b - d) / length) as f32, ((a - c) / length) as f32],
        });
    }
    runs
}

pub(super) fn rails(plan: &Plan, ground: &Ground, steel: &mut Mesh, amber: &mut Mesh) -> (Mesh, Mesh) {
    // Folded W-beam like the catalogue's be_rail, swept through shared
    // sections so the joints stay closed even around the hairpin.
    let profile = [
        (-0.04, 0.47),
        (0.06, 0.51),
        (0.06, 0.56),
        (-0.03, 0.63),
        (-0.03, 0.65),
        (0.06, 0.72),
        (0.06, 0.77),
        (-0.04, 0.81),
    ];
    let mut beam = Mesh::default();
    let mut wall = Mesh::default();
    for run in runs(plan, ground) {
        for pair in run.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            for section in profile.windows(2) {
                let [(d, h), (e, k)] = [section[0], section[1]];
                let face = [a.point(d, h), a.point(e, k), b.point(e, k), b.point(d, h)];
                quad(&mut beam, face);
                quad(&mut beam, [face[3], face[2], face[1], face[0]]);
            }
            // A continuous solid envelope, with no internal caps or exposed
            // post corners for a sliding car to snag on.
            for [(d, h), (e, k)] in
                [[(0.06, -0.1), (0.06, 0.81)], [(0.06, 0.81), (-0.19, 0.81)], [(-0.19, 0.81), (-0.19, -0.1)]]
            {
                quad(&mut wall, [a.point(d, h), a.point(e, k), b.point(e, k), b.point(d, h)]);
            }
        }
        for (i, p) in run.iter().enumerate() {
            let end = i == 0 || i + 1 == run.len();
            super::service::box_at(steel, p.point(-0.12, -0.08), [0.12, 0.86, 0.12]);
            if end || i % 6 == 0 {
                super::service::box_at(amber, p.point(-0.12, 0.78), [0.12, 0.09, 0.12]);
            }
            if end {
                let mut cap = [p.point(0.06, -0.1), p.point(0.06, 0.81), p.point(-0.19, 0.81), p.point(-0.19, -0.1)];
                if i == 0 {
                    cap.reverse();
                }
                quad(&mut wall, cap);
            }
        }
    }
    (beam, wall)
}

#[test]
fn drift_rail_follows_the_outside_and_leaves_every_junction_open() {
    let plan = super::plan::build();
    let grass = Mesh::flat(&plan.grass);
    let ground = Ground::new(&grass);
    let runs = runs(&plan, &ground);
    let spans: usize = runs.iter().map(|r| r.len() - 1).sum();
    let (_, wall) = rails(&plan, &ground, &mut Mesh::default(), &mut Mesh::default());
    assert_eq!(wall.positions.len() / 3, 6 * spans + 4 * runs.len());
    let clear = plan.grass.buffer(-1.5);
    for &[x, _, z] in &wall.positions {
        assert!(clear.contains(&Point::new(x as f64, -z as f64)));
    }
    let inside = Polygon::new(plan.drift, vec![]);
    for run in &runs {
        for station in run {
            let [x, _, z] = station.point(9., 0.);
            assert!(inside.contains(&Point::new(x as f64, -z as f64)));
        }
    }
    assert_eq!(runs.len(), 5);
    assert!(spans > 120);
}

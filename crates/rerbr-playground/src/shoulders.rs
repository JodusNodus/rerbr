//! Build up roads relative to the surrounding land. The road datum stays
//! fixed so paint, grip transitions and the measured profiles stay together.
use super::{
    gravel::Tin,
    terrain::{ease, field},
    Mesh, M,
};
use geo::{BooleanOps, Buffer, Contains, Densify, Euclidean, MultiPolygon, Point, Simplify};
use rstar::{primitives::Line, PointDistance, RTree};
use spade::{Point2, Triangulation};

fn edges(area: &MultiPolygon) -> RTree<Line<[f64; 2]>> {
    RTree::bulk_load(
        area.iter()
            .flat_map(|p| p.rings())
            .flat_map(|r| r.lines())
            .filter(|s| s.start != s.end)
            .map(|s| Line::new([s.start.x, s.start.y], [s.end.x, s.end.y]))
            .collect(),
    )
}

// Add rows following the edge rather than letting a long grass triangle
// carry the shoulder slope all the way across an infield.
pub fn infield(area: &MultiPolygon) -> Result<Mesh, String> {
    let mut tin = Tin::new();
    for ring in area.iter().flat_map(|p| p.rings()) {
        let mut points = Vec::new();
        for line in ring.lines() {
            let a = line.start;
            // Keep the quarry seam and ends of the jump banks on their own grids.
            if (line.dx() == 0. && a.x == 610. && line.end.y.max(a.y) <= 450.)
                || (line.dy() == 0. && a.y == 450. && line.end.x.min(a.x) >= 610.)
                || (line.dx() == 0. && (a.x == 310. || a.x == 710.) && (455.0..=485.).contains(&a.y))
            {
                points.push(Point2::new(a.x, a.y));
            } else {
                let samples = Euclidean.densify(&line, 5.);
                points.extend(samples.0.iter().take(samples.0.len() - 1).map(|p| Point2::new(p.x, p.y)));
            }
        }
        tin.add_constraint_edges(points, true).map_err(|e| e.to_string())?;
    }
    for i in (0..=450).step_by(2) {
        tin.insert(Point2::new(610., i as f64)).map_err(|e| e.to_string())?;
    }
    for i in (610..=1000).step_by(2) {
        tin.insert(Point2::new(i as f64, 450.)).map_err(|e| e.to_string())?;
    }
    for x in [310., 710.] {
        for dy in [7., 9., 11., 13.] {
            for sign in [-1., 1.] {
                tin.insert(Point2::new(x, 470. + sign * dy)).map_err(|e| e.to_string())?;
            }
        }
    }
    for offset in [0.6, 2.4, 4.6] {
        let inner = area.buffer(-offset);
        for ring in inner.iter().flat_map(|p| p.rings()) {
            for p in Euclidean.densify(&ring.simplify(0.10), 5.).0 {
                tin.insert(Point2::new(p.x, p.y)).map_err(|e| e.to_string())?;
            }
        }
    }
    for x in (10..1000).step_by(10) {
        for y in (10..650).step_by(10) {
            if area.contains(&Point::new(x as f64, y as f64)) {
                tin.insert(Point2::new(x as f64, y as f64)).map_err(|e| e.to_string())?;
            }
        }
    }
    let mut mesh = Mesh::default();
    for face in tin.inner_faces() {
        let p = face.center();
        if area.contains(&Point::new(p.x, p.y)) {
            mesh.face(face.positions().map(|p| [p.x as f32, 0., -p.y as f32]));
        }
    }
    Ok(mesh)
}

fn fall(paved: f64, loose: f64, x: f64, y: f64) -> f32 {
    // At a mixed junction use the shallower of the two slopes. No
    // vertical step even where two different shoulder widths meet.
    let firm = 0.37 * ease(paved / 0.6) + 0.63 * ease(paved / 2.5);
    let gravel = ease(loose / (4.2 + 0.75 * field(x, y, 11., 100)));
    let border = ease(x.min(1000. - x).min(y).min(650. - y) / 10.);
    0.14 * M * (firm.min(gravel) * border) as f32
}

pub fn shape(turf: &mut Mesh, tarmac: &MultiPolygon, gravel: &MultiPolygon) {
    let sealed = edges(tarmac);
    let dirt = edges(gravel);
    let mut shaped = Mesh::default();
    for (i, tri) in turf.positions.chunks_exact(3).enumerate() {
        let points = [0, 1, 2].map(|j| {
            let [x, h, z] = tri[j];
            let p = [x as f64, -z as f64];
            let distance = |tree: &RTree<Line<[f64; 2]>>| tree.nearest_neighbor(&p).unwrap().distance_2(&p).sqrt();
            let (firm, loose) = (distance(&sealed), distance(&dirt));
            let scatter = field(p[0], p[1], 3.5, 102);
            let grit = (0.82 * ease(1. - firm / (1.05 + 0.38 * scatter))).max(ease(1. - loose / (2.2 + 0.9 * scatter)));
            turf.edge[3 * i + j] = turf.edge[3 * i + j].max(grit as f32);
            [x, h - fall(firm, loose, p[0], p[1]), z]
        });
        shaped.face(points);
    }
    assert_eq!(shaped.positions.len(), turf.positions.len());
    turf.positions = shaped.positions;
    turf.normals = shaped.normals;
}

#[test]
fn road_edges_meet_the_grass_then_fall_away() {
    let plan = super::plan::build();
    let (grass, _) = plan.quarry.meshes(&plan.grass, &plan.gravel, &plan.tarmac).unwrap();
    let ground = super::verges::Ground::new(&grass);
    // Opposite sides of the same median. Distances and drops in metres.
    for x in [125., 345., 548., 812.] {
        let drop = |y: f32| -ground.at(x, -y).unwrap() / M;
        let paved = |d| drop(603. - super::lanes::HALF as f32 - d * M);
        let loose = |d| drop(559. + super::lanes::HALF as f32 + d * M);
        assert!(paved(0.001).abs() < 0.001 && loose(0.001).abs() < 0.001);
        assert!(paved(0.4) > 0.045 && paved(0.4) > loose(0.4) + 0.02);
        for d in 1..=35 {
            let at = d as f32 * 0.1;
            for (prev, next) in [(paved(at - 0.099), paved(at)), (loose(at - 0.099), loose(at))] {
                assert!((-0.002..0.023).contains(&(next - prev)), "{x} {at} {prev} to {next}");
            }
        }
        assert!((paved(2.) - 0.14).abs() < 0.002 && (loose(3.5) - 0.14).abs() < 0.002);
    }
}

//! Playground (rerbr) uses SVG units east and south. Read the centre lines from the same
//! SVG we review, before the presentation group's page translation.
use geo::{BooleanOps, Buffer, Coord, Densify, Euclidean, LineString, MapCoords, MultiPolygon, Point, Rect};
use rbr_btb_writer::road::Line;
use svgtypes::{SimplePathSegment as Segment, SimplifyingPathParser};

type Area = MultiPolygon<f64>;
pub struct Plan {
    pub tarmac: Area,
    pub gravel: Area,
    pub grass: Area,
    pub lap: Line,
    pub clipping: Vec<Line>,
    pub quarry: super::terrain::Quarry,
}

pub(super) fn paths(d: &str) -> Vec<LineString> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    for segment in SimplifyingPathParser::from(d) {
        let segment = segment.expect("valid SVG path");
        if let Segment::MoveTo { x, y } = segment {
            if !line.is_empty() {
                lines.push(LineString(std::mem::take(&mut line)));
            }
            line.push(Coord { x, y });
            continue;
        }
        let a = *line.last().expect("path starts with move");
        let (b, c, end) = match segment {
            Segment::CurveTo { x1, y1, x2, y2, x, y } => {
                (Coord { x: x1, y: y1 }, Coord { x: x2, y: y2 }, Coord { x, y })
            }
            Segment::Quadratic { x1, y1, x, y } => {
                let q = Coord { x: x1, y: y1 };
                let end = Coord { x, y };
                ((a + q * 2.) / 3., (end + q * 2.) / 3., end)
            }
            Segment::LineTo { x, y } => {
                line.push(Coord { x, y });
                continue;
            }
            _ => panic!("expected open centre line"),
        };
        // Cubic Bézier, including degree-elevated quadratics.
        for i in 1..=32 {
            let t = i as f64 / 32.;
            let u = 1. - t;
            line.push(a * (u * u * u) + b * (3. * u * u * t) + c * (3. * u * t * t) + end * (t * t * t));
        }
    }
    lines.push(LineString(line));
    lines
}

pub fn build() -> Plan {
    let doc = roxmltree::Document::parse(include_str!("../../../notes/playground.svg")).unwrap();
    let read = |id: &str| {
        let node = doc.descendants().find(|n| n.attribute("id") == Some(id)).unwrap();
        paths(node.attribute("d").unwrap())
    };
    let mut west = doc
        .descendants()
        .find(|n| n.attribute("id") == Some("west"))
        .unwrap()
        .children()
        .filter_map(|n| n.attribute("d"))
        .flat_map(paths)
        .collect::<Vec<_>>();
    west.insert(1, read("bend").remove(0));
    let roads = |names: &[&str], radius: f64| {
        names.iter().flat_map(|id| read(id)).fold(MultiPolygon::empty(), |area, l| area.union(&l.buffer(radius)))
    };
    let apron = Rect::new((378., 158.), (541., 321.)).to_polygon().buffer(26.);
    let mut paved = apron
        .union(&Point::new(140., 340.).buffer(85.))
        .union(&roads(&["slide"], 8.))
        .union(&roads(&["links"], 5.25))
        .union(&roads(&["turns"], 9.));
    for part in &west {
        paved = paved.union(&part.buffer(5.25));
    }
    // A single owner per patch of ground, including all junctions.
    // Disturb the quarry boundary before cutting out the turf. Both materials
    // share one outline, leaving the measured lanes and forks untouched.
    let east = Euclidean.densify(&roads(&["east"], 5.25), 1.4).map_coords(|p| {
        use super::terrain::{ease, field};
        let gain = ease((p.x - 620.) / 30.) * ease((445. - p.y) / 20.);
        let shift = |salt| gain * (0.95 * field(p.x, p.y, 8., salt) + 0.31 * field(p.x, p.y, 2.3, salt + 1));
        Coord { x: p.x + shift(51), y: p.y + shift(53) }
    });
    let gravel = roads(&["access", "rough", "jump", "feed"], 6.)
        .union(&roads(&["loose"], 5.25))
        .union(&east)
        .union(&roads(&["gravel-strip"], 9.))
        .union(&Point::new(140., 130.).buffer(85.));
    let tarmac = paved.difference(&gravel);
    let grass = Rect::new((0., 0.), (1000., 650.)).to_polygon().difference(&paved.union(&gravel));

    // Circuit practice starts in the apron and rejoins the mixed lap at
    // the north gate. Return through the first bend of the drift line.
    let mut route = paths("M460 240C550 240 531 196 573 150L591.9 122Q600 110 614 110");
    let mut east = read("east");
    let quarry = super::terrain::Quarry::new(&east[0], read("loose").into_iter().chain(read("feed")));
    east[0].0[0] = Coord { x: 614., y: 110. };
    route.extend(east);
    route.extend(west.into_iter().take(2));
    route.extend(paths("M433 63C480 106 464 152 404 169C354 183 378 240 460 240"));
    let mut points: Vec<_> = route.into_iter().flat_map(|l| l.0).map(|p| [p.x, -p.y, 0.]).collect();
    points.dedup();
    let raw = Line::new(points, vec![]);
    let count = (raw.length() / 2.5).round() as usize;
    let points = (0..=count)
        .map(|i| {
            let [x, y, _] = raw.sample(raw.length() * i as f64 / count as f64).0;
            [x, y, quarry.height(x, -y)]
        })
        .collect();
    let clipping = read("clipping")
        .into_iter()
        .map(|path| {
            let points = path.0.into_iter().map(|p| [p.x, p.y, 0.]).collect();
            Line::new(points, vec![])
        })
        .collect();
    Plan { clipping, tarmac, gravel, grass, quarry, lap: Line::new(points, vec![10.5; count + 1]) }
}

#[test]
fn mixed_lap_and_test_areas() {
    use geo::{Area, Contains};
    let p = build();
    let covered = p.grass.unsigned_area() + p.tarmac.unsigned_area() + p.gravel.unsigned_area();
    assert!((covered - 650000.).abs() < 0.1);
    for i in 100..=900 {
        assert!(p.tarmac.contains(&Point::new(i as f64, 603.)));
        assert!(p.gravel.contains(&Point::new(i as f64, 559.)));
    }
    for (x, y) in [(140., 340.), (460., 240.)] {
        assert!(p.tarmac.contains(&Point::new(x, y)));
    }
    assert!(p.gravel.contains(&Point::new(140., 130.)));
    // Clear of junctions, the tarmac return is seven metres across.
    for side in [-1., 1.] {
        let at = |d| p.tarmac.contains(&Point::new(550., 390. + side * d * super::UNITS_PER_METRE));
        assert!(at(3.49) && !at(3.51));
    }
    assert_eq!(p.lap.points.first(), p.lap.points.last());
    for &[x, y, _] in &p.lap.points {
        assert!(!p.grass.contains(&Point::new(x, -y)), "lap leaves road at {x}, {}", -y);
    }
}

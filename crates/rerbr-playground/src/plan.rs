//! Playground (rerbr) uses SVG units east and south. Read the centre lines from the same
//! SVG we review, before the presentation group's page translation.
use geo::{BooleanOps, Buffer, Coord, Densify, Euclidean, LineString, MapCoords, MultiPolygon, Point, Rect};
use rbr_btb_writer::road::Line;
use svgtypes::{SimplePathSegment as Segment, SimplifyingPathParser};

pub const PAD: f64 = 56.;

type Area = MultiPolygon<f64>;
pub struct Plan {
    pub tarmac: Area,
    pub gravel: Area,
    pub grass: Area,
    pub lap: Line,
    pub drift: LineString,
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
    // Follow the same ordered references as the Mixed Lap overlay.
    let route = doc
        .descendants()
        .find(|n| n.attribute("id") == Some("lap"))
        .unwrap()
        .children()
        .filter(|n| n.is_element())
        .flat_map(|node| {
            let href = node.attribute(("http://www.w3.org/1999/xlink", "href")).unwrap();
            read(href.strip_prefix('#').unwrap())
        });
    let roads = |names: &[&str], radius: f64| {
        names.iter().flat_map(|id| read(id)).fold(MultiPolygon::empty(), |area, l| area.union(&l.buffer(radius)))
    };
    let half = f64::from(super::lanes::HALF);
    let paved = Point::new(140., 340.)
        .buffer(PAD)
        .union(&roads(&["entry", "sweep", "switch", "bowl"], 8.))
        .union(&roads(&["links", "cross", "start", "home", "bend", "west-bend", "north", "return"], 5.25))
        .union(&roads(&["turns"], half));
    // A single owner per patch of ground, including all junctions.
    // Disturb the quarry boundary before cutting out the turf. Both materials
    // share one outline, leaving the measured lanes and forks untouched.
    let east = Euclidean.densify(&roads(&["east"], 5.25), 1.4).map_coords(|p| {
        use super::terrain::{ease, field};
        let gain = ease((p.x - 620.) / 30.) * ease((445. - p.y) / 20.);
        let shift = |salt| gain * (0.95 * field(p.x, p.y, 8., salt) + 0.31 * field(p.x, p.y, 2.3, salt + 1));
        Coord { x: p.x + shift(51), y: p.y + shift(53) }
    });
    // Disturb only the loose perimeter, well outside the 30 m reference ring.
    let loose_pad = Euclidean.densify(&Point::new(140., 130.).buffer(PAD), 1.4).map_coords(|p| {
        let shift = |salt| {
            1.55 * super::terrain::field(p.x, p.y, 7., salt) + 0.48 * super::terrain::field(p.x, p.y, 2.4, salt + 1)
        };
        Coord { x: p.x + shift(94), y: p.y + shift(96) }
    });
    let gravel = roads(&["access", "rough", "jump", "feed", "drop", "exit"], half)
        .union(&roads(&["loose", "wood"], 5.25))
        .union(&east)
        .union(&roads(&["gravel-strip"], half))
        .union(&loose_pad);
    let tarmac = paved.difference(&gravel);
    let grass = Rect::new((0., 0.), (1000., 650.)).to_polygon().difference(&paved.union(&gravel));

    let quarry = super::terrain::Quarry::new(&read("east")[0], ["loose", "feed", "wood"].into_iter().flat_map(read));
    let mut points = Vec::new();
    for line in route {
        if let Some(last) = points.last() {
            assert_eq!(last, &line.0[0], "disconnected mixed loop");
        }
        points.extend(line.0);
    }
    let mut points: Vec<_> = points.into_iter().map(|p| [p.x, -p.y, 0.]).collect();
    points.dedup();
    let raw = Line::new(points, vec![]);
    let count = (raw.length() / 2.5).round() as usize;
    let points = (0..=count)
        .map(|i| {
            let [x, y, _] = raw.sample(raw.length() * i as f64 / count as f64).0;
            let h = if (y + 470.).abs() < 0.01 { super::lanes::jumps(x as f32) as f64 } else { quarry.height(x, -y) };
            [x, y, h]
        })
        .collect();
    let clipping = read("clipping")
        .into_iter()
        .map(|path| {
            let points = path.0.into_iter().map(|p| [p.x, p.y, 0.]).collect();
            Line::new(points, vec![])
        })
        .collect();
    let mut drift = read("sweep").remove(0);
    drift.0.extend(read("switch").remove(0).0.into_iter().skip(1));
    Plan { drift, clipping, tarmac, gravel, grass, quarry, lap: Line::new(points, vec![10.5; count + 1]) }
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
    for (road, y) in [(&p.tarmac, 603.), (&p.gravel, 559.)] {
        for x in [125., 425., 725., 875.] {
            for sign in [-1., 1.] {
                let at = |d| Point::new(x, y + sign * d * super::UNITS_PER_METRE);
                assert!(road.contains(&at(3.99)) && p.grass.contains(&at(4.01)));
            }
        }
    }
    assert!(p.tarmac.contains(&Point::new(140., 340.)));
    assert!(p.grass.contains(&Point::new(460., 240.)));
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

#[test]
fn mixed_route_closes_westbound_and_follows_the_jump_heights() {
    let p = build();
    let line = &p.lap;
    assert_eq!(line.points[0], [875., -603., 0.]);
    for pair in [line.points.first_chunk::<2>().unwrap(), line.points.last_chunk::<2>().unwrap()] {
        assert!(pair[0][0] > pair[1][0]);
        assert_eq!(pair[0][1], pair[1][1]);
    }
    let mut previous = 0.;
    for (x, y, h) in [
        (140., 130., 0.),
        (600., 110., 0.),
        (600., 390., 0.),
        (140., 378., 0.),
        (330., 470., 0.6),
        (465., 470., 1.5),
        (635., 470., 3.),
    ] {
        let (s, d) = rbr_btb_writer::road::project(line, [x, -y, 0.]);
        assert!(s > previous && d < 0.25, "missed {x},{y}");
        assert!((line.sample(s).0[2] / super::UNITS_PER_METRE - h).abs() < 0.03);
        previous = s;
    }
}

#[test]
fn smaller_pads_keep_both_measuring_rings_on_their_own_surface() {
    use geo::Contains;
    let p = build();
    // Keep the entire sealed drift line paved at both gravel connectors.
    for y in [276., 409.] {
        assert!(p.tarmac.contains(&Point::new(140., y)));
    }
    for (y, area) in [(130., &p.gravel), (340., &p.tarmac)] {
        for r in [22.5, 45.] {
            for i in 0..360 {
                let t = (i as f64).to_radians();
                assert!(area.contains(&Point::new(140. + r * t.cos(), y + r * t.sin())));
            }
        }
    }
}

#[test]
fn inner_drift_loop_closes_on_pavement_around_grass() {
    use geo::Contains;
    let plan = build();
    let doc = roxmltree::Document::parse(include_str!("../../../notes/playground.svg")).unwrap();
    let line = |id| {
        let node = doc.descendants().find(|n| n.attribute("id") == Some(id)).unwrap();
        paths(node.attribute("d").unwrap()).remove(0)
    };
    let sweep = line("sweep");
    let switch = line("switch");
    assert_eq!(sweep.0.last(), switch.0.first());
    assert_eq!(switch.0.last(), sweep.0.first());
    for path in [&sweep, &switch] {
        // Leave at least five metres on each side for sliding.
        assert!(plan.tarmac.contains(&path.buffer(5. * super::UNITS_PER_METRE)));
    }
    for x in 320..=525 {
        assert!(plan.grass.contains(&Point::new(x as f64, 250.)));
    }
}

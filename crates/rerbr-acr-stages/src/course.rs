//! The course of a variant: its centre line and width, the start, the finish, the sectors between them and the
//! codriver's calls, from the objects the game times the stage with. Evidence: `notes/acr.md`, "Course".
use crate::content::Content;
use crate::frame::{point, then, world};
use crate::level::{Chain, Levels, Loaded};
use crate::package::{Object, Package};
use crate::props::{Props, Value};
use crate::table;
use rbr_btb_writer::road::{project, Line};
use std::sync::Arc;

/// A call of the codriver.
#[derive(Clone, Debug)]
pub struct Call {
    /// Metres past the start gate, before it negative: the stage's own line begins somewhere else than [`Course::line`].
    pub at: f64,
    /// What is said (`Left3`, `Tightens`), in the game's own words.
    pub tokens: Vec<Arc<str>>,
    /// It runs into the next one.
    pub into: bool,
}

pub struct Course {
    /// The centre line in the stage's world, in driving order, with the road's width.
    pub line: Line,
    /// Metres along the line.
    pub start: f64,
    pub finish: f64,
    /// The sectors' ends between them.
    pub splits: Vec<f64>,
    pub calls: Vec<Call>,
}

/// The widest step between two points of the line, metres: the game's points stand up to 20 m apart, on a curve.
const STEP: f64 = 2.5;

/// The points of the spline component `at` in the level, on its curve.
fn spline(level: &Loaded, at: usize) -> Result<Vec<[f64; 3]>, String> {
    let data = level.package.data(at)?;
    let (p, _) = level.package.props(at, &data)?;
    let place = then(&Chain::new(&level.package).component(at)?, &level.at);
    let position = p.structure("SplineCurves").and_then(|c| c.structure("Position"));
    let points: Vec<[[f64; 3]; 3]> = position
        .map_or(&[][..], |c| c.items("Points"))
        .iter()
        .filter_map(Value::structure)
        .map(|p| ["OutVal", "ArriveTangent", "LeaveTangent"].map(|name| p.vector(name, [0.; 3])))
        .collect();
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let ([a, _, leave], [b, arrive, _]) = (pair[0], pair[1]);
        let apart = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt() / 100.;
        let steps = (apart / STEP).ceil().max(1.);
        out.extend((0..steps as usize).map(|i| {
            let t = i as f64 / steps;
            let (t2, t3) = (t * t, t * t * t);
            let on = |k: usize| {
                (2. * t3 - 3. * t2 + 1.) * a[k]
                    + (t3 - 2. * t2 + t) * leave[k]
                    + (3. * t2 - 2. * t3) * b[k]
                    + (t3 - t2) * arrive[k]
            };
            world(point(&place, [on(0), on(1), on(2)]))
        }));
    }
    out.extend(points.last().map(|p| world(point(&place, p[0]))));
    Ok(out)
}

/// The variant's actors `found` in its levels: those of its own cells before what every variant has, where a stage built
/// on one of the game's keeps that one's.
fn first<'l, 'a, T>(
    levels: &'l Levels<'a>,
    found: impl Fn(&'l Loaded<'a>) -> Result<Option<T>, String>,
) -> Result<Option<T>, String> {
    for own in [true, false] {
        for level in levels.loaded.iter().filter(|l| l.own == own) {
            if let Some(found) = found(level)? {
                return Ok(Some(found));
            }
        }
    }
    Ok(None)
}

/// The sectors' gates in the order they are driven.
fn sectors(level: &Loaded) -> Result<Option<Vec<[f64; 3]>>, String> {
    let package = &level.package;
    let mut out = Vec::new();
    for at in level.of("RaceSector") {
        let data = package.data(at)?;
        let (p, _) = package.props(at, &data)?;
        if let Some(Object::Export(trigger)) = p.object("Trigger") {
            let m = then(&Chain::new(package).component(*trigger)?, &level.at);
            out.push((p.number("Index", 0.) as i64, world([m[3][0], m[3][1], m[3][2]])));
        }
    }
    out.sort_by_key(|(index, _)| *index);
    Ok((!out.is_empty()).then(|| out.into_iter().map(|(_, p)| p).collect()))
}

/// The calls of the level's pacenote table, which counts along the centre line: `start` is the start gate's place on it.
fn calls(content: &Content, level: &Loaded, start: f64) -> Result<Option<Vec<Call>>, String> {
    let package = &level.package;
    let Some(at) = level.first("PacenoteSetupActor") else { return Ok(None) };
    let data = package.data(at)?;
    let (p, _) = package.props(at, &data)?;
    let Some(path) = p.object("PacenoteTable").and_then(Object::package).filter(|p| content.has(p)) else {
        return Ok(None);
    };
    let mut out = Vec::new();
    table::rows(&Package::open(content, path)?, "PacenoteSplineEntry", |_, row: Props| {
        let tokens = row.structure("TokenList").map_or(&[][..], |l| l.items("Tokens"));
        out.push(Call {
            at: row.number("SplineDistanceM", 0.) - start,
            tokens: tokens.iter().map(|t| t.text().into()).collect(),
            into: row.bool("LinkToNext", false),
        });
        Ok(())
    })?;
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(Some(out))
}

/// The course of the variant that `levels` loads.
pub fn read(content: &Content, levels: &Levels) -> Result<Course, String> {
    let lines = first(levels, |level| {
        let named = |name: &str| level.of("DMSplineComponent").find(|at| &*level.package.exports()[*at].name == name);
        let Some(centre) = named("CenterSpline") else { return Ok(None) };
        let centre = spline(level, centre)?;
        let side = |name| named(name).map(|at| spline(level, at)).transpose();
        let sides = [side("LeftBorderSpline")?, side("RightBorderSpline")?];
        Ok((centre.len() > 1).then_some((centre, sides)))
    })?;
    let (centre, sides) = lines.ok_or("the stage has no course line")?;
    let sides: Vec<Line> = sides
        .into_iter()
        .flatten()
        .filter(|points| points.len() > 1)
        .map(|points| Line::new(points.clone(), vec![0.; points.len()]))
        .collect();
    let widths = centre
        .iter()
        .map(|p| if sides.len() == 2 { sides.iter().map(|side| project(side, *p).1).sum() } else { WIDTH })
        .collect();
    let line = Line::new(centre, widths);
    let along = |p: [f64; 3]| project(&line, p).0;
    // The first sector's gate is the start line and the last one's the finish: their distances are the lengths the game
    // lists. The triggers around them start and end what is shown before and after the stage.
    let gates: Vec<f64> = first(levels, sectors)?.unwrap_or_default().into_iter().map(along).collect();
    let [start, splits @ .., finish] = &gates[..] else { return Err("the stage has no start and finish".into()) };
    if finish <= start {
        return Err(format!("the finish ({finish:.0} m) lies before the start ({start:.0} m)"));
    }
    let (start, finish, splits) = (*start, *finish, splits.to_vec());
    let calls = first(levels, |level| calls(content, level, start))?.unwrap_or_default();
    Ok(Course { line, start, finish, splits, calls })
}

/// The road's width where the course has no borders, metres.
const WIDTH: f64 = 5.;

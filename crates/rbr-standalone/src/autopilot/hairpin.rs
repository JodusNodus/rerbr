//! Hairpins (ours): the turns of the driveline a car at full lock may not follow, and the speed the plan takes them at.
//!
//! A rally car's turning circle at walking pace is 8-12 m in radius, and an understeering one runs wider: a driveline
//! turn of radius under [`RADIUS`] through [`MIN_TURN`] rad can be more than full lock gives. The plan took RSF 504's
//! (3992 m) and 615's (2926 m) at the curve limit of their radius, about 6 m/s; the car arrived at full lock on the
//! low grip of the verge, ran wide and could not stop in the 3.5-4.5 m between the line and the stage's edge (its
//! brake walls hold a car there), and the stuck recovery could not get it out. The plan now carries [`SPEED`] through
//! a hairpin, so that a car that runs wide stops in a metre and the three-point turn (`WIDE_OFF`) has room.

use super::*;

/// A driveline radius (m) under which a stretch is tight, read over `2 * WINDOW` m, and the least turn (rad) of the
/// tight stretches and their easing in and out (`EXTEND` m each side) that makes one a hairpin: a winding road's
/// bends are tight over a few metres and turn little.
pub const RADIUS: f32 = 8.0;
const WINDOW: f32 = 3.0;
const EXTEND: f32 = 8.0;
pub const MIN_TURN: f32 = 1.4;
/// Tight stretches closer than this (m) are one turn.
const MERGE: f32 = 12.0;
/// The plan's speed in a hairpin (m/s), from `ENTRY` m before it to `AFTER` m after.
pub const SPEED: f32 = 3.5;
const ENTRY: f32 = 3.0;
const AFTER: f32 = 6.0;

/// A hairpin: the driveline distances it spans (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hairpin {
    pub from: f32,
    pub to: f32,
}

/// Whether `at` (m along the driveline) is in a hairpin's zone.
pub fn within(hairpins: &[Hairpin], at: f32) -> bool {
    hairpins.iter().any(|h| at >= h.from - ENTRY && at <= h.to + AFTER)
}

/// The hairpins of a driveline.
pub fn find(track: &[DriveLineRecord], values: &[f32]) -> Vec<Hairpin> {
    let total = values.last().copied().unwrap_or(0.0);
    let heading = |d: f32| sub(point(track, parameter(values, d + 1.0)), point(track, parameter(values, d - 1.0)));
    let tight = |d: f32| angle(heading(d - WINDOW), heading(d + WINDOW)).abs() * RADIUS > 2.0 * WINDOW;
    let mut stretches: Vec<(f32, f32)> = Vec::new();
    let mut d = WINDOW + 1.0;
    while d < total - WINDOW - 1.0 {
        if tight(d) {
            match stretches.last_mut() {
                Some(last) if d - last.1 <= MERGE => last.1 = d,
                _ => stretches.push((d, d)),
            }
        }
        d += 1.0;
    }
    stretches
        .into_iter()
        .filter(|&(from, to)| {
            let (a, b) = ((from - WINDOW - EXTEND).max(1.0), (to + WINDOW + EXTEND).min(total - 2.0));
            angle(heading(a), heading(b)).abs() >= MIN_TURN
        })
        .map(|(from, to)| Hairpin { from, to })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A driveline of 1 m records: a straight along +x, a half circle of radius `r` to the left, a straight back.
    fn u_turn(r: f32) -> (Vec<DriveLineRecord>, Vec<f32>) {
        let mut points: Vec<[f32; 2]> = (0..40).map(|i| [i as f32, 0.0]).collect();
        let arc = (std::f32::consts::PI * r).ceil() as usize;
        for k in 1..=arc {
            let a = k as f32 / arc as f32 * std::f32::consts::PI;
            points.push([39.0 + r * a.sin(), r - r * a.cos()]);
        }
        let last = points[points.len() - 1];
        points.extend((1..40).map(|i| [last[0] - i as f32, last[1]]));
        let record = |k: usize| {
            let (a, b) = (points[k.saturating_sub(1)], points[(k + 1).min(points.len() - 1)]);
            DriveLineRecord {
                vectors: [
                    Vec3 { x: points[k][0], y: points[k][1], z: 0.0 },
                    Vec3 { x: (b[0] - a[0]) / 2.0, y: (b[1] - a[1]) / 2.0, z: 0.0 },
                ],
                value: k as f32,
                unknown_u16: [0; 2],
            }
        };
        let track: Vec<_> = (0..points.len()).map(record).collect();
        let values = (0..points.len()).map(|k| k as f32).collect();
        (track, values)
    }

    #[test]
    fn a_tight_u_turn_is_a_hairpin_and_a_wide_one_is_not() {
        let (track, values) = u_turn(6.0);
        let found = find(&track, &values);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].from > 38.0 && found[0].to < 62.0, "{found:?}");
        assert!(within(&found, found[0].from) && !within(&found, 20.0));
        let (track, values) = u_turn(14.0);
        assert!(find(&track, &values).is_empty());
    }
}

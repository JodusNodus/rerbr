//! Road-scale relief in SVG units. Both the tyre contacts and the visible
//! surface use these vertices. The measured strips have their own profiles.
use super::{
    banks::hash,
    terrain::{ease, field},
};
use rbr_btb_writer::road::{self, Line};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

pub type Tin = ConstrainedDelaunayTriangulation<Point2<f64>>;

// Positive to the right of the line. The grooves meander together, but
// wear and corrugations differ across the two wheel paths.
#[derive(Clone, Copy, Default)]
pub struct Surface {
    pub rise: f64,
    pub wear: f32,
    pub edge: f32,
}

impl Surface {
    pub fn fade(self, gain: f64) -> Self {
        Self { rise: self.rise * gain, wear: self.wear * gain as f32, edge: self.edge * gain as f32 }
    }
}

// Each side has its own broken stretches. Leave room inside each interval
// for the whole hollow and its lip so adjacent intervals meet at zero.
fn washout(s: f64, across: f64) -> (f64, f64) {
    let cell = (s / 14.).floor() as i64;
    let rand = |salt| hash(cell, if across < 0. { -1 } else { 1 }, salt);
    let along = s - (cell as f64 * 14. + 3. + 8. * rand(80));
    if along.abs() >= 3. || rand(81) < 0.34 {
        return (0., 0.);
    }
    let offset = 0.84 + 2.85 * rand(82).powi(2);
    let side = across.abs() - offset - along * (rand(83) - 0.5) * 0.32;
    let radius = (along / (0.95 + 1.15 * rand(84))).hypot(side / (0.48 + 0.48 * rand(85)));
    let fade = ease(across.abs() / 0.55);
    let bowl = fade * ease(1. - radius);
    let lip = fade * ease(1. - (radius - 0.96).abs() / 0.42);
    (0.013 * lip - (0.025 + 0.038 * rand(86)) * bowl, bowl)
}

fn relief(s: f64, across: f64) -> Surface {
    let edge = 1. - ease((across.abs() - 3.8) / 1.7);
    let centre = 0.34 * field(s, 0., 23., 38) + 0.12 * field(s, 0., 8., 39);
    let worn = 0.5 + 0.5 * field(s, 0., 14., 40);
    let groove = |side: f64| {
        let local = field(s, side * 12., 6., 41);
        let width = 0.47 + 0.12 * local + 0.13 * worn;
        let offset = centre + side * (0.79 + 0.06 * local) * super::UNITS_PER_METRE;
        (0.015 + 0.027 * worn + 0.009 * local) * (-((across - offset) / width).powi(2)).exp()
    };
    let ruts = groove(-1.) + groove(1.);
    let crown = (0.068 + 0.018 * field(s, 0., 19., 42)) * (1. - (across / 5.5).powi(2));
    let roll = 0.029 * field(s, across, 5., 43) + 0.015 * field(s, across, 2.6, 44);
    let patch = (0.005 + 0.017 * worn) * field(s, across, 1.55, 45);
    let (hollow, exposed) = washout(s, across);
    let stain = ease((field(s, across, 3.6, 46) + 0.13) * 1.2);
    let wear = ruts / 0.044 + 0.39 * stain + 0.92 * exposed;
    Surface { edge: 0., rise: edge * (crown - ruts + roll + patch + hollow), wear: wear.min(1.) as f32 }
}

pub fn sample(line: &Line, x: f64, y: f64) -> Surface {
    let (s, d) = road::project(line, [x, y, 0.]);
    if d >= 10. {
        return Surface::default();
    }
    let (p, v) = line.sample(s);
    let side = (y - p[1]) * v[0] - (x - p[0]) * v[1];
    let mut surface = relief(s, d.copysign(side));
    // Estimate the turn over a car's approach, smoothing the polyline
    // corners. A second wheel pair cuts inside and fades on the exits.
    if d < 5. {
        let (a, _) = line.sample(s - 14.);
        let (b, _) = line.sample(s + 14.);
        let bend = ((p[0] - a[0]) * (b[1] - p[1]) - (p[1] - a[1]) * (b[0] - p[0])) / 196.;
        let strength = ease((bend.abs() - 0.09) / 0.37);
        if strength > 0. {
            let offset = 1.65 + 0.85 * strength + 0.28 * field(s, 0., 11., 87);
            let wheel = (side - offset.copysign(bend)).abs() - 0.79 * super::UNITS_PER_METRE;
            let polish = strength
                * ease((5. - d) / 1.2)
                * (0.79 + 0.21 * field(s, side, 4., 88))
                * (-(wheel / 0.57).powi(2)).exp();
            surface.rise -= 0.018 * super::UNITS_PER_METRE * polish;
            surface.wear = surface.wear.max(polish as f32);
        }
    }
    if d > 3. {
        let width = 2.55 + 1.26 * field(x, y, 7., 8) + 0.82 * field(x, y, 1.8, 9);
        surface.edge = ease(1. - ((d - 5.25).abs() - 0.15).max(0.) / width) as f32;
    }
    surface.fade(ease(s / 12.) * ease((line.length() - s) / 12.))
}

// Keep the fine spacing local to the worn part of the road. Chord normals
// stop adjacent rows fanning out at the joins in the SVG polyline.
pub fn refine(tin: &mut Tin, line: &Line) -> Result<(), String> {
    for i in 1..(line.length() * 2.) as usize {
        let s = i as f64 * 0.5;
        // Double the sampling density at washouts.
        let broken = (-8..=8).any(|j| washout(s, j as f64 * 0.5).1 >= 0.05);
        if i % 2 != 0 && !broken {
            continue;
        }
        let (p, _) = line.sample(s);
        let (a, _) = line.sample(s - 2.);
        let (b, _) = line.sample(s + 2.);
        let theta = (b[1] - a[1]).atan2(b[0] - a[0]);
        let row = [-4.6, -3.3, -2.2, -1.55, -1.16, -0.8, -0.4, 0., 0.4, 0.8, 1.16, 1.55, 2.2, 3.3, 4.6];
        let extra = [-3.95, -2.75, 2.75, 3.95];
        for offset in row.into_iter().chain(extra.into_iter().filter(|_| broken)) {
            let x = p[0] - offset * theta.sin();
            let y = p[1] + offset * theta.cos();
            if y < 450. {
                tin.insert(Point2::new(x, y)).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grooves_are_deeper_and_darker_than_the_centre() {
        let mut depth = [0.; 2];
        let mut wear = [0.; 2];
        let mut split = 0.;
        for i in 0..1800 {
            let at = |y| relief(i as f64, y);
            let centre = at(0.);
            let wheels = [at(-1.2), at(1.2)];
            for (j, wheel) in wheels.iter().enumerate() {
                depth[j] += centre.rise - wheel.rise;
                wear[j] += wheel.wear - centre.wear;
            }
            split += (wheels[0].rise - wheels[1].rise).abs();
            assert_eq!(at(5.5).rise, 0.);
            assert_eq!(at(-5.5).rise, 0.);
        }
        for j in 0..2 {
            assert!((0.012..0.035).contains(&(depth[j] / 1800.)));
            assert!(wear[j] / 1800. > 0.25);
        }
        assert!(split / 1800. > 0.004);
    }

    #[test]
    fn loose_stones_span_the_seam_and_leave_the_wheel_paths_clear() {
        let road = Line::new(vec![[0., 0., 0.], [200., 0., 0.]], vec![]);
        let mut range = (1_f32, 0_f32);
        for x in 15..185 {
            for sign in [-1., 1.] {
                let at = |d| sample(&road, x as f64, sign * d).edge;
                assert_eq!(at(2.), 0.);
                assert_eq!(at(5.25), 1.);
                assert_eq!(at(10.), 0.);
                range = (range.0.min(at(6.25)), range.1.max(at(6.25)));
            }
        }
        assert!(range.1 - range.0 > 0.45);
    }

    #[test]
    fn washouts_are_localised_with_a_shallow_lip_and_no_steps_between_cells() {
        let mut deep = 0;
        let mut rim = 0;
        for i in 0..1800 {
            let s = i as f64;
            for j in -8..=8 {
                let t = j as f64 * 0.5;
                let (rise, exposed) = washout(s, t);
                assert!((-0.063..=0.013).contains(&rise));
                if i % 14 == 0 || j == 0 {
                    assert_eq!((rise, exposed), (0., 0.));
                }
                if rise < -0.024 {
                    assert!(relief(s, t).wear > 0.33);
                    deep += 1;
                }
                if rise > 0.008 {
                    rim += 1;
                }
            }
        }
        assert!((50..900).contains(&deep));
        assert!(rim > deep);
    }

    #[test]
    fn cut_follows_the_inside_of_each_turn() {
        for sign in [-1., 1.] {
            let line = Line::new(vec![[-30., 0., 0.], [3., 0., 0.], [21., sign * 24., 0.]], vec![]);
            for d in [3.65, -3.65] {
                let base = relief(30., sign * d);
                let cut = sample(&line, 0., sign * d);
                if d > 0. {
                    assert!(cut.rise < base.rise - 0.006);
                    assert!(cut.wear >= base.wear);
                } else {
                    assert_eq!(cut.rise, base.rise);
                }
            }
        }
    }

    #[test]
    fn ramps_out_at_both_ends() {
        let road = Line::new(vec![[0., 0., 0.], [80., 0., 0.]], vec![]);
        for x in [-1., 0., 80., 81.] {
            assert_eq!(sample(&road, x, 0.).rise, 0.);
        }
        assert!(sample(&road, 40., 0.).rise > 0.02);
    }
}

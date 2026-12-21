//! Road-scale relief in metres. Both the tyre contacts and the visible
//! surface use these vertices. The measured strips have their own profiles.
use super::terrain::ease;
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

fn relief(s: f64, across: f64) -> Surface {
    let edge = 1. - ease((across.abs() - 3.8) / 1.7);
    let centre = 0.16 * (0.059 * s).sin() + 0.09 * (0.143 * s).sin();
    let t = across - centre;
    let wear = 0.5 + 0.29 * (s * 0.083).sin() + 0.21 * (s * 0.191).cos();
    let groove = |offset: f64| (-((t - offset) / 0.55).powi(2)).exp();
    let ruts = (0.014 + 0.022 * wear) * (groove(-0.8) + (0.9 + 0.2 * (s * 0.16).sin()) * groove(0.8));
    let crown = 0.068 * (1. - (across / 5.5).powi(2));
    let roll = 0.016 * (s * 0.34).sin() + 0.011 * (s * 0.61 + across * 0.64).sin();
    let patch = wear * (0.009 * (s * 1.35 + across * 1.17).cos() + 0.006 * (s * 1.9 - across * 1.5).sin());
    Surface { edge: 0., rise: edge * (crown - ruts + roll + patch), wear: (ruts / 0.04).min(1.) as f32 }
}

pub fn sample(line: &Line, x: f64, y: f64) -> Surface {
    let (s, d) = road::project(line, [x, y, 0.]);
    if d >= 10. {
        return Surface::default();
    }
    let (p, v) = line.sample(s);
    let side = (y - p[1]) * v[0] - (x - p[0]) * v[1];
    let mut surface = relief(s, d.copysign(side));
    if d > 3. {
        let width = 2.15 + 0.93 * super::terrain::field(x, y, 7., 8) + 0.67 * super::terrain::field(x, y, 1.8, 9);
        surface.edge = ease(1. - ((d - 6.).abs() - 0.15).max(0.) / width) as f32;
    }
    surface.fade(ease(s / 12.) * ease((line.length() - s) / 12.))
}

// Keep the fine spacing local to the worn part of the road. Chord normals
// stop adjacent rows fanning out at the joins in the SVG polyline.
pub fn refine(tin: &mut Tin, line: &Line) -> Result<(), String> {
    for i in 1..line.length() as usize {
        let s = i as f64;
        let (p, _) = line.sample(s);
        let (a, _) = line.sample(s - 2.);
        let (b, _) = line.sample(s + 2.);
        let theta = (b[1] - a[1]).atan2(b[0] - a[0]);
        for offset in [-4.6, -3.3, -2.2, -1.55, -1.16, -0.8, -0.4, 0., 0.4, 0.8, 1.16, 1.55, 2.2, 3.3, 4.6] {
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
            let wheels = [at(-0.8), at(0.8)];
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
                assert_eq!(at(6.), 1.);
                assert_eq!(at(10.), 0.);
                range = (range.0.min(at(7.)), range.1.max(at(7.)));
            }
        }
        assert!(range.1 - range.0 > 0.45);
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

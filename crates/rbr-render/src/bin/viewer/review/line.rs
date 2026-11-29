//! The stage's driveline as the review's rail: the camera positions along it and the `--camera` strings.

use glam::Vec3;
use rbr_render::camera::FreeFly;
use std::path::Path;

/// The camera's height over the line, metres.
pub const EYE: f64 = 1.2;
/// How far the camera looks down, degrees.
pub const DOWN: f64 = 2.0;
/// The distance either side of a point that gives the heading, metres.
const AHEAD: f64 = 8.0;

/// The driveline: points (x, y, z, s) of the physics frame, `s` the full stage's route distance.
pub struct Line {
    points: Vec<[f64; 4]>,
}

impl Line {
    /// `driveline.ini`'s K lines (x, y, z, ... s in the seventh value), `offset` (tm-build.json's `s_offset`) added to s.
    pub fn parse(text: &str, offset: f64) -> Result<Line, String> {
        let mut points = Vec::new();
        for line in text.lines() {
            let Some((key, values)) = line.split_once('=') else { continue };
            if !key.starts_with('K') || !key[1..].bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let v: Vec<f64> = values.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            if v.len() >= 7 {
                points.push([v[0], v[1], v[2], v[6] + offset]);
            }
        }
        if points.len() < 2 {
            return Err("fewer than two K lines".to_owned());
        }
        Ok(Line { points })
    }

    /// The line of a track folder: `driveline.ini` and the `s_offset` of `tm-build.json` (0 without).
    pub fn load(folder: &Path) -> Result<Line, String> {
        let path = folder.join("driveline.ini");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let offset = std::fs::read_to_string(folder.join("tm-build.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|j| j.get("s_offset")?.as_f64())
            .unwrap_or(0.0);
        Line::parse(&text, offset).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The first and last s.
    pub fn range(&self) -> (f64, f64) {
        (self.points[0][3], self.points[self.points.len() - 1][3])
    }

    pub fn clamp(&self, s: f64) -> f64 {
        let (a, b) = self.range();
        s.clamp(a, b)
    }

    /// `s` moved by `delta`, held within the line.
    pub fn step(&self, s: f64, delta: f64) -> f64 {
        self.clamp(s + delta)
    }

    /// The point (physics frame) at `s`, interpolated, the ends held (as numpy's interp).
    pub fn at(&self, s: f64) -> [f64; 3] {
        let s = self.clamp(s);
        let i = self.points.partition_point(|p| p[3] <= s).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let t = if b[3] > a[3] { (s - a[3]) / (b[3] - a[3]) } else { 0.0 };
        [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
    }

    /// The driver's camera at `s`: [`EYE`] up, along the line, [`DOWN`] degrees down (viewer world, as `shots.py`).
    pub fn pose(&self, s: f64) -> FreeFly {
        let s = self.clamp(s);
        let (p, a, b) = (self.at(s), self.at(s - AHEAD), self.at(s + AHEAD));
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let yaw = d[0].atan2(d[1]);
        let slope = d[2].atan2(d[0].hypot(d[1]));
        let pitch = slope - DOWN.to_radians();
        FreeFly {
            position: Vec3::new(p[0] as f32, (p[2] + EYE) as f32, p[1] as f32),
            yaw: yaw as f32,
            pitch: pitch as f32,
        }
    }

    /// The s of the line point nearest the viewer-world point `p` (flat distance).
    pub fn nearest(&self, p: Vec3) -> f64 {
        let (x, y) = (f64::from(p.x), f64::from(p.z));
        let best = self.points.iter().min_by(|a, b| {
            let d = |q: &&[f64; 4]| (q[0] - x).powi(2) + (q[1] - y).powi(2);
            d(a).total_cmp(&d(b))
        });
        best.map_or(self.points[0][3], |q| q[3])
    }
}

/// The `--camera` string of a camera: eye then forward, `EX,EY,EZ,FX,FY,FZ`.
pub fn camera_string(camera: &FreeFly) -> String {
    let (p, f) = (camera.position, camera.forward());
    format!("{:.3},{:.3},{:.3},{:.5},{:.5},{:.5}", p.x, p.y, p.z, f.x, f.y, f.z)
}

/// The camera of a `--camera` string.
pub fn parse_camera(text: &str) -> Option<FreeFly> {
    let v: Vec<f32> = text.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    let [ex, ey, ez, fx, fy, fz] = v[..] else { return None };
    Some(FreeFly::looking_along(Vec3::new(ex, ey, ez), Vec3::new(fx, fy, fz)))
}

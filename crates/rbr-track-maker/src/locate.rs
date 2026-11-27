//! `rbr-track-maker locate`: a video pixel to a map position and back, for placing hand edits from onboard frames.
//!
//! The camera sits on the driveline at a distance, `--height` above the road (default 1.3 m), looking along the driveline's
//! heading (over +-10 m, as `scripts/video-compare.py` does) plus `--yaw` degrees (clockwise) and its slope plus `--pitch`
//! degrees up (default 16.5), with a horizontal field of view `--fov` (default 100) over the picture's width. The ray is
//! marched over the LiDAR surface (every class but power lines: ground, vegetation tops, roofs, poles), a 0.5 m height grid
//! of the highest return per cell, holes filled from their neighbours. Without LiDAR under the ray (or without `--lidar`)
//! the road's plane through the eye's foot stands in for it and the hit says `plane`.
//!
//! Frames: the stage's `tm-build.json` `origin` (`e0`, `n0`) maps stage metres to the map (`e = e0 + x`, `n = n0 + y`);
//! the stage distance is the driveline's `s` minus `start_m` (50). `--s` is a driveline s (the route distance of
//! `alignment.json` agrees with it to 1-2 m at the start and drifts to about 37 m at 12.9 km), `--d` a stage distance,
//! `--t` a video second through `--alignment`.
use crate::lidar;
use std::path::{Path, PathBuf};

const CELL: f64 = 0.5;
const STEP: f64 = 0.25;

/// A camera pose in map metres: eye (e, n, z), forward and right unit vectors (e, n, up), and the lens.
pub struct Camera {
    pub eye: [f64; 3],
    pub fwd: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    /// Pixels from the picture's centre to its edge at 45 degrees (f in pixels).
    pub focal: f64,
    pub size: [f64; 2],
}

impl Camera {
    /// The pose at a driveline point `(x, y, z)` heading `yaw` (compass, radians clockwise from north) with `slope`.
    pub fn new(origin: [f64; 2], point: [f64; 3], yaw: f64, slope: f64, opt: &Lens) -> Camera {
        let el = slope + opt.pitch.to_radians();
        let fwd = [yaw.sin() * el.cos(), yaw.cos() * el.cos(), el.sin()];
        let right = [yaw.cos(), -yaw.sin(), 0.];
        let up = cross(right, fwd);
        let focal = opt.size[0] / 2. / (opt.fov.to_radians() / 2.).tan();
        Camera {
            eye: [origin[0] + point[0], origin[1] + point[1], point[2] + opt.height],
            fwd,
            right,
            up,
            focal,
            size: opt.size,
        }
    }

    /// The ray through pixel `(x, y)`: a unit direction (e, n, up).
    pub fn ray(&self, x: f64, y: f64) -> [f64; 3] {
        let (a, b) = ((x - self.size[0] / 2.) / self.focal, (self.size[1] / 2. - y) / self.focal);
        let d: [f64; 3] = std::array::from_fn(|i| self.fwd[i] + a * self.right[i] + b * self.up[i]);
        let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        d.map(|v| v / l)
    }

    /// The pixel a map point `(e, n, z)` shows at, and its distance along the view axis; `None` behind the camera.
    pub fn pixel(&self, p: [f64; 3]) -> Option<([f64; 2], f64)> {
        let v: [f64; 3] = std::array::from_fn(|i| p[i] - self.eye[i]);
        let depth = dot(v, self.fwd);
        if depth <= 0.01 {
            return None;
        }
        let x = self.size[0] / 2. + self.focal * dot(v, self.right) / depth;
        let y = self.size[1] / 2. - self.focal * dot(v, self.up) / depth;
        Some(([x, y], depth))
    }
}

pub struct Lens {
    pub height: f64,
    pub pitch: f64,
    pub fov: f64,
    pub size: [f64; 2],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The driveline: rows of `x, y, z, dx, dy, dz, s`.
pub fn read_driveline(text: &str) -> Vec<[f64; 7]> {
    text.lines()
        .filter(|l| l.starts_with('K') && l.contains('='))
        .filter_map(|l| {
            let v: Vec<f64> = l.split_once('=')?.1.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            (v.len() >= 7).then(|| std::array::from_fn(|i| v[i]))
        })
        .collect()
}

fn at(d: &[[f64; 7]], s: f64, col: usize) -> f64 {
    let i = d.partition_point(|r| r[6] < s).clamp(1, d.len() - 1);
    let (a, b) = (&d[i - 1], &d[i]);
    let t = if b[6] > a[6] { ((s - a[6]) / (b[6] - a[6])).clamp(0., 1.) } else { 0. };
    a[col] + (b[col] - a[col]) * t
}

/// The camera at driveline distance `s`, `yaw_offset` degrees off the driveline's heading.
pub fn camera_at(origin: [f64; 2], d: &[[f64; 7]], s: f64, yaw_offset: f64, lens: &Lens) -> Camera {
    let point: [f64; 3] = std::array::from_fn(|i| at(d, s, i));
    let (a, b): ([f64; 3], [f64; 3]) =
        (std::array::from_fn(|i| at(d, s - 10., i)), std::array::from_fn(|i| at(d, s + 10., i)));
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let yaw = dx.atan2(dy) + yaw_offset.to_radians();
    Camera::new(origin, point, yaw, dz.atan2(dx.hypot(dy)), lens)
}

/// The highest LiDAR return per 0.5 m cell near the eye.
pub struct Surface {
    cell: f64,
    e0: f64,
    n0: f64,
    w: usize,
    h: usize,
    z: Vec<f32>,
}

impl Surface {
    pub fn read(dir: &Path, centre: [f64; 2], reach: f64) -> Result<Surface, String> {
        Self::read_cell(dir, centre, reach, CELL)
    }

    /// The same with the height grid's cell size given (`dsm` writes a coarse one for a whole stage).
    pub fn read_cell(dir: &Path, centre: [f64; 2], reach: f64, cell: f64) -> Result<Surface, String> {
        let area = [centre[0] - reach, centre[1] - reach, centre[0] + reach, centre[1] + reach];
        let (w, h) = (((area[2] - area[0]) / cell) as usize + 1, ((area[3] - area[1]) / cell) as usize + 1);
        let mut s = Surface { cell, e0: area[0], n0: area[1], w, h, z: vec![f32::NAN; w * h] };
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "laz" || x == "las"))
            .collect();
        files.sort();
        for tile in files {
            let t = lidar::bounds(&tile)?;
            if t[2] < area[0] || t[0] > area[2] || t[3] < area[1] || t[1] > area[3] {
                continue;
            }
            for p in lidar::read(&tile, area, |p| p.class != lidar::POWER_LINE)? {
                let i = s.index(p.e, p.n).expect("inside the area");
                if s.z[i].is_nan() || s.z[i] < p.z {
                    s.z[i] = p.z;
                }
            }
        }
        s.fill();
        Ok(s)
    }

    fn index(&self, e: f64, n: f64) -> Option<usize> {
        let (x, y) = ((e - self.e0) / self.cell, (n - self.n0) / self.cell);
        (x >= 0. && y >= 0. && (x as usize) < self.w && (y as usize) < self.h).then(|| y as usize * self.w + x as usize)
    }

    /// Fills the empty cells from their filled neighbours (a few passes of the mean of the eight).
    fn fill(&mut self) {
        for _ in 0..12 {
            let old = self.z.clone();
            if !old.iter().any(|v| v.is_nan()) {
                break;
            }
            for y in 0..self.h {
                for x in 0..self.w {
                    if !old[y * self.w + x].is_nan() {
                        continue;
                    }
                    let (mut sum, mut n) = (0., 0);
                    for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if nx >= 0 && ny >= 0 && (nx as usize) < self.w && (ny as usize) < self.h {
                            let v = old[ny as usize * self.w + nx as usize];
                            if !v.is_nan() {
                                sum += v;
                                n += 1;
                            }
                        }
                    }
                    if n > 0 {
                        self.z[y * self.w + x] = sum / n as f32;
                    }
                }
            }
        }
    }

    /// The surface height at a map point; `None` outside the area or where no return reaches.
    pub fn height(&self, e: f64, n: f64) -> Option<f64> {
        let v = self.z[self.index(e, n)?];
        (!v.is_nan()).then_some(f64::from(v))
    }
}

/// A ray's hit: map position, distance from the eye along the ray, and whether LiDAR or the road plane gave it.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub e: f64,
    pub n: f64,
    pub z: f64,
    pub dist: f64,
    pub lidar: bool,
}

/// Marches the pixel's ray to the first point at or under the surface (or the road plane `plane_z`, if no surface).
pub fn cast(cam: &Camera, surface: Option<&Surface>, plane_z: f64, x: f64, y: f64, reach: f64) -> Option<Hit> {
    let d = cam.ray(x, y);
    let pos = |t: f64| -> [f64; 3] { std::array::from_fn(|i| cam.eye[i] + d[i] * t) };
    let mut t = 0.3;
    let mut prev = 0.;
    while t <= reach {
        let p = pos(t);
        let (surf, lid) = match surface.and_then(|s| s.height(p[0], p[1])) {
            Some(z) => (z, true),
            None => (plane_z, false),
        };
        if p[2] <= surf {
            let (mut lo, mut hi) = (prev, t);
            for _ in 0..12 {
                let m = (lo + hi) / 2.;
                let q = pos(m);
                let s = surface.and_then(|s| s.height(q[0], q[1])).unwrap_or(plane_z);
                if q[2] <= s {
                    hi = m;
                } else {
                    lo = m;
                }
            }
            let q = pos(hi);
            return Some(Hit { e: q[0], n: q[1], z: q[2], dist: hi, lidar: lid });
        }
        prev = t;
        t += STEP;
    }
    None
}

/// Linear interpolation of video second to route distance in an `alignment.json` `map` (`[[t, s], ...]`).
pub fn alignment_s(json: &serde_json::Value, t: f64) -> Result<f64, String> {
    let m: Vec<[f64; 2]> = json["map"]
        .as_array()
        .ok_or("alignment: no map")?
        .iter()
        .filter_map(|r| Some([r[0].as_f64()?, r[1].as_f64()?]))
        .collect();
    if m.len() < 2 {
        return Err("alignment: empty map".into());
    }
    let i = m.partition_point(|r| r[0] < t).clamp(1, m.len() - 1);
    let (a, b) = (m[i - 1], m[i]);
    Ok(a[1] + (b[1] - a[1]) * ((t - a[0]) / (b[0] - a[0])).clamp(0., 1.))
}

pub const HELP: &str = "rbr-track-maker locate --stage DIR (--s M | --d M | --t SEC --alignment FILE) (--pixel X,Y... | --map E,N[,Z]...)
    [--lidar DIR] [--what --objects FILE] [--yaw DEG] [--height M] [--pitch DEG] [--fov DEG] [--size WxH] [--reach M] [--json]

Turns a video pixel into a map position (ray cast against the LiDAR surface) and back. DIR is a built stage folder
(tm-build.json origin, driveline.ini). --s is a driveline s, --d a stage distance (s - 50), --t a video second through
--alignment (reference/alignment.json). Defaults: eye 1.3 m over the road, pitch 16.5 up, horizontal FOV 100, size 1280x720,
reach 150 m, yaw offset 0. Without --lidar the road plane is hit. --pixel and --map repeat. --what (with --objects FILE, written by
`build --objects`) also names the generated building whose footprint prism (footprint and height) the pixel's ray enters, which
pixels above the horizon need as they have no ground hit, else the building and tree nearest the hit.";

pub fn command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut args = args.into_iter();
    let (mut stage, mut lidar_dir, mut alignment) = (None::<PathBuf>, None::<PathBuf>, None::<PathBuf>);
    let (mut s, mut d, mut t) = (None::<f64>, None::<f64>, None::<f64>);
    let mut lens = Lens { height: 1.3, pitch: 16.5, fov: 100., size: [1280., 720.] };
    let (mut yaw, mut reach, mut json) = (0., 150., false);
    let (mut what, mut objects) = (false, None::<PathBuf>);
    let (mut pixels, mut points) = (Vec::<[f64; 2]>::new(), Vec::<[f64; 3]>::new());
    let num = |v: Option<String>, what: &str| -> Result<f64, String> {
        v.ok_or(format!("{what} needs a value"))?.parse::<f64>().map_err(|e| format!("{what}: {e}"))
    };
    let list = |v: Option<String>, what: &str| -> Result<Vec<f64>, String> {
        v.ok_or(format!("{what} needs a value"))?
            .split(',')
            .map(|x| x.trim().parse::<f64>().map_err(|e| format!("{what}: {e}")))
            .collect()
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--stage" => stage = args.next().map(PathBuf::from),
            "--lidar" => lidar_dir = args.next().map(PathBuf::from),
            "--alignment" => alignment = args.next().map(PathBuf::from),
            "--s" => s = Some(num(args.next(), "--s")?),
            "--d" => d = Some(num(args.next(), "--d")?),
            "--t" => t = Some(num(args.next(), "--t")?),
            "--yaw" => yaw = num(args.next(), "--yaw")?,
            "--height" => lens.height = num(args.next(), "--height")?,
            "--pitch" => lens.pitch = num(args.next(), "--pitch")?,
            "--fov" => lens.fov = num(args.next(), "--fov")?,
            "--reach" => reach = num(args.next(), "--reach")?,
            "--json" => json = true,
            "--what" => what = true,
            "--objects" => objects = args.next().map(PathBuf::from),
            "--size" => {
                let v = args.next().ok_or("--size needs WxH")?;
                let (w, h) = v.split_once('x').ok_or("--size is WxH")?;
                lens.size = [w.parse().map_err(|_| "--size is WxH")?, h.parse().map_err(|_| "--size is WxH")?];
            }
            "--pixel" => match list(args.next(), "--pixel")?[..] {
                [x, y] => pixels.push([x, y]),
                _ => return Err("--pixel is X,Y".into()),
            },
            "--map" => match list(args.next(), "--map")?[..] {
                [e, n] => points.push([e, n, f64::NAN]),
                [e, n, z] => points.push([e, n, z]),
                _ => return Err("--map is E,N[,Z]".into()),
            },
            other => return Err(format!("locate: unknown argument {other}; see locate --help")),
        }
    }
    let stage = stage.ok_or("locate: --stage DIR")?;
    let build: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(stage.join("tm-build.json")).map_err(|e| format!("tm-build.json: {e}"))?,
    )
    .map_err(|e| format!("tm-build.json: {e}"))?;
    let origin = [
        build["origin"][0].as_f64().ok_or("tm-build.json: no origin")?,
        build["origin"][1].as_f64().ok_or("tm-build.json: no origin")?,
    ];
    let start = build["start_m"].as_f64().unwrap_or(50.);
    let line = read_driveline(
        &std::fs::read_to_string(stage.join("driveline.ini")).map_err(|e| format!("driveline.ini: {e}"))?,
    );
    if line.len() < 2 {
        return Err("driveline.ini: no points".into());
    }
    let s = match (s, d, t) {
        (Some(s), None, None) => s,
        (None, Some(d), None) => d + start,
        (None, None, Some(t)) => {
            let p = alignment.ok_or("--t needs --alignment FILE")?;
            let j = serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)
                .map_err(|e| format!("{}: {e}", p.display()))?;
            alignment_s(&j, t)?
        }
        _ => return Err("locate: exactly one of --s, --d, --t".into()),
    };
    let cam = camera_at(origin, &line, s, yaw, &lens);
    let plane = at(&line, s, 2);
    let surface = match &lidar_dir {
        Some(dir) => Some(Surface::read(dir, [cam.eye[0], cam.eye[1]], reach + 10.)?),
        None => None,
    };
    let mut out = Vec::new();
    let named = match (what, &objects) {
        (true, Some(p)) => Some(crate::labels::Objects::load(p)?),
        (true, None) => return Err("locate: --what needs --objects FILE (build --objects)".into()),
        _ => None,
    };
    for [x, y] in pixels {
        let hit = cast(&cam, surface.as_ref(), plane, x, y, reach);
        let what = named.as_ref().map(|o| crate::labels::what(&cam, o, [x, y], hit.map(|h| [h.e, h.n]), reach));
        if let (Some(w), false) = (&what, json) {
            println!("pixel {x:.0},{y:.0} what: {w}");
        }
        match hit {
            Some(h) => {
                if !json {
                    println!(
                        "pixel {x:.0},{y:.0} -> e {:.2} n {:.2} z {:.2} dist {:.1} m ({})",
                        h.e,
                        h.n,
                        h.z,
                        h.dist,
                        if h.lidar { "lidar" } else { "plane" }
                    );
                }
                out.push(serde_json::json!({"pixel": [x, y], "e": h.e, "n": h.n, "z": h.z, "dist": h.dist,
                    "source": if h.lidar { "lidar" } else { "plane" }, "what": what}));
            }
            None => {
                if !json {
                    println!("pixel {x:.0},{y:.0} -> no hit within {reach} m");
                }
                out.push(serde_json::json!({"pixel": [x, y], "hit": false, "what": what}));
            }
        }
    }
    for [e, n, z] in points {
        let z = if z.is_nan() { surface.as_ref().and_then(|s| s.height(e, n)).unwrap_or(plane) } else { z };
        match cam.pixel([e, n, z]) {
            Some(([x, y], depth)) => {
                let inside = x >= 0. && y >= 0. && x < lens.size[0] && y < lens.size[1];
                if !json {
                    println!(
                        "map {e:.2},{n:.2},{z:.2} -> pixel {x:.0},{y:.0} depth {depth:.1} m{}",
                        if inside { "" } else { " (outside the picture)" }
                    );
                }
                out.push(serde_json::json!({"map": [e, n, z], "pixel": [x, y], "depth": depth, "inside": inside}));
            }
            None => {
                if !json {
                    println!("map {e:.2},{n:.2},{z:.2} -> behind the camera");
                }
                out.push(serde_json::json!({"map": [e, n, z], "behind": true}));
            }
        }
    }
    if json {
        let eye = cam.eye;
        let v = serde_json::json!({"s": s, "d": s - start, "eye": eye, "results": out});
        println!("{}", serde_json::to_string_pretty(&v).expect("json"));
    }
    Ok(())
}

const DSM_HELP: &str = "rbr-track-maker dsm --lidar DIR --centre E,N --reach M --cell M --out FILE

Writes the LiDAR surface (the highest return per cell, every class but power lines, holes filled) of the square of half-side
REACH around the map point CENTRE as FILE (little-endian f32, row-major from the south-west corner, rows running north, NaN
where nothing reaches) and FILE.json (`e0`, `n0`, `w`, `h`, `cell`), for scripts/video-align.py's skyline matching.";

/// `rbr-track-maker dsm`: the LiDAR surface raster of an area, for scripts.
pub fn dsm_command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut args = args.into_iter();
    let (mut lidar_dir, mut centre, mut reach, mut cell, mut out) = (None::<PathBuf>, None::<Vec<f64>>, None::<f64>, None::<f64>, None::<PathBuf>);
    let num = |v: Option<String>| v.ok_or("a value is missing".to_string())?.parse::<f64>().map_err(|e| e.to_string());
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                println!("{DSM_HELP}");
                return Ok(());
            }
            "--lidar" => lidar_dir = args.next().map(PathBuf::from),
            "--centre" => {
                centre = Some(
                    args.next().ok_or("--centre needs E,N")?.split(',').map(|x| x.trim().parse::<f64>().map_err(|e| e.to_string())).collect::<Result<_, _>>()?,
                )
            }
            "--reach" => reach = Some(num(args.next())?),
            "--cell" => cell = Some(num(args.next())?),
            "--out" => out = args.next().map(PathBuf::from),
            other => return Err(format!("dsm: unknown argument {other}; see dsm --help")),
        }
    }
    let (dir, out) = (lidar_dir.ok_or("dsm: --lidar DIR")?, out.ok_or("dsm: --out FILE")?);
    let c = centre.filter(|c| c.len() == 2).ok_or("dsm: --centre E,N")?;
    let (reach, cell) = (reach.ok_or("dsm: --reach M")?, cell.ok_or("dsm: --cell M")?);
    let s = Surface::read_cell(&dir, [c[0], c[1]], reach, cell)?;
    let bytes: Vec<u8> = s.z.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(&out, bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    let header = serde_json::json!({"e0": s.e0, "n0": s.n0, "w": s.w, "h": s.h, "cell": s.cell});
    let meta = PathBuf::from(format!("{}.json", out.display()));
    std::fs::write(&meta, header.to_string()).map_err(|e| format!("{}: {e}", meta.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens() -> Lens {
        Lens { height: 1.3, pitch: 0., fov: 90., size: [1000., 600.] }
    }

    #[test]
    fn pixel_and_ray_are_inverse_and_the_centre_looks_ahead() {
        // Heading north, level: the centre ray runs north; 90 degrees of horizontal FOV put x = 1000 at 45 degrees right.
        let cam = Camera::new([100., 200.], [0., 0., 10.], 0., 0., &lens());
        let c = cam.ray(500., 300.);
        assert!(c[0].abs() < 1e-12 && (c[1] - 1.).abs() < 1e-12 && c[2].abs() < 1e-12);
        let r = cam.ray(1000., 300.);
        assert!((r[0] - 0.5f64.sqrt()).abs() < 1e-9 && (r[1] - 0.5f64.sqrt()).abs() < 1e-9);
        let d = cam.ray(730., 410.);
        let p: [f64; 3] = std::array::from_fn(|i| cam.eye[i] + d[i] * 40.);
        let ([x, y], depth) = cam.pixel(p).unwrap();
        assert!((x - 730.).abs() < 1e-6 && (y - 410.).abs() < 1e-6 && depth > 0.);
        assert!(cam.pixel([100., 150., 11.3]).is_none());
    }

    #[test]
    fn a_ray_down_the_road_plane_hits_at_the_eye_height_over_the_slope() {
        // Pitch 0, 1.3 m eye: the pixel 100 px under the centre (f = 500) hits the plane at 1.3 * 500 / 100 = 6.5 m depth.
        let cam = Camera::new([0., 0.], [0., 0., 0.], 0., 0., &lens());
        let h = cast(&cam, None, 0., 500., 400., 100.).unwrap();
        assert!(!h.lidar && (h.n - 6.5).abs() < 0.01 && h.e.abs() < 1e-6 && h.z.abs() < 0.01);
        assert!(cast(&cam, None, 0., 500., 300., 100.).is_none());
    }

    #[test]
    fn a_surface_step_is_hit_before_the_plane() {
        let mut s = Surface { cell: CELL, e0: -10., n0: -10., w: 40, h: 80, z: vec![0.; 40 * 80] };
        for y in 0..80 {
            for x in 0..40 {
                // A 3 m wall from n = 4 m on.
                if s.n0 + y as f64 * CELL >= 4. {
                    s.z[y * 40 + x] = 3.;
                }
            }
        }
        let cam = Camera::new([0., 0.], [0., 0., 0.], 0., 0., &lens());
        let h = cast(&cam, Some(&s), 0., 500., 300., 100.).unwrap();
        // The level centre ray meets the wall's face at n = 4.
        assert!(h.lidar && (h.n - 4.).abs() < 0.3 && (h.z - 1.3).abs() < 0.05);
    }

    #[test]
    fn the_driveline_and_the_alignment_read() {
        let d = read_driveline("[CHECKPOINTS]\nK0=0,0,5,0,1,0,0,0\nK1=0,10,6,0,1,0,10,0\n");
        assert_eq!(d.len(), 2);
        assert!((at(&d, 5., 2) - 5.5).abs() < 1e-12);
        let cam = camera_at([100., 200.], &d, 5., 0., &lens());
        assert!((cam.eye[0] - 100.).abs() < 1e-9 && (cam.eye[1] - 205.).abs() < 1e-9);
        let j = serde_json::json!({"map": [[0., 10.], [2., 30.]]});
        assert!((alignment_s(&j, 1.).unwrap() - 20.).abs() < 1e-12);
    }
}

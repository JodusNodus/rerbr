//! One stretch of real-world road and the ground around it as a BTB stage folder, through `rbr_btb_writer`. The input is
//! a centre line and a terrain height function in the stage's metric frame (x east, y north, z up; Belgian Lambert 2008
//! in practice, so coordinates are large: heights and positions stay `f64` until a mesh is written about the course's
//! origin).
//!
//! The ground is a regular lattice sampled from the terrain: 1 m cells within the collision corridor, 4 m cells out to
//! the ground's half width. The two resolutions meet in small cracks (T junctions on the corridor's edge), in the drawn
//! ground only: collision is the fine cells alone. The road is `remesh::build` over the fine ground: its faces replace
//! the ground faces they cover (`Surface::replaces`) and the ground faces they only touch have their corners settled
//! onto it (`Surface::settled`), so no step is left at the band's edge. The terrain is natural, so every kept face is
//! settled, not only road-material ones as for a converted level.
use rbr_btb_writer::assembly::{collision_meshes, mesh, snap_to_ground, timing_keys, Builder, Course};
use rbr_btb_writer::bank::TextureZip;
use rbr_btb_writer::control::Control;
use rbr_btb_writer::corridor::ground_near;
use rbr_btb_writer::geometry::{Grid, Triangle, FAR_REACH, SCENERY_CELL};
use rbr_btb_writer::objects::Objects;
use rbr_btb_writer::road::Line;
use rbr_btb_writer::stage::{check_cells, check_distances, publish, Destination};
use rbr_btb_writer::{ini, materials, pacenotes, remesh, surfaces, textures};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The provenance marker a build leaves in its stage's folder: what it was made from. `--replace` needs it.
pub const BUILD_FILE: &str = "tm-build.json";

/// Where the car stands: the start grid's first slot, 3.7 m behind the start line.
const GRID_BEHIND: f64 = 3.7;
/// The lattice's coarse cell, metres; a fine cell is 1 m (the lattice itself).
const COARSE: i64 = 4;
/// Metres a texture repeats: the drawn UVs are the world's metres over this.
const UV_PERIOD: f64 = 4.;
/// Flat colours of the road and the ground, until textures come.
const ROAD_COLOUR: [f32; 4] = [0.32, 0.32, 0.33, 1.];
const GROUND_COLOUR: [f32; 4] = [0.30, 0.38, 0.20, 1.];

/// What a stage is made from.
pub struct Input<'a> {
    /// The road's centre line in the stage frame with its width per point; z is ignored (taken from `ground`).
    pub line: Line,
    /// Arc lengths on `line` of the start and finish (the stage keeps 50 m before and 40 m after, [`Course`]).
    pub start: f64,
    pub finish: f64,
    /// Terrain height at (x, y), `None` outside the data.
    pub ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
    pub title: String,
    /// What it was made from, for the provenance file.
    pub source: String,
    pub country: Option<&'static str>,
    /// Latitude and longitude of the venue, degrees.
    pub place: Option<[f64; 2]>,
}

pub struct Options {
    pub out: PathBuf,
    pub name: String,
    pub replace: bool,
    pub control: Control,
    /// Half width of the modelled ground either side of the line, metres.
    pub ground_half_width: f64,
    /// Half width of the 1 m ground that is also collision, metres.
    pub collision_half_width: f64,
    /// RBR surface ids of the road and of the ground.
    pub road_surface: u8,
    pub ground_surface: u8,
}

impl Options {
    /// Defaults: no replacing, messages discarded and never cancelled, 150 m of ground either side, 60 m of it collision, tarmac (37) road on grass (113).
    pub fn new(out: PathBuf, name: String) -> Self {
        Self {
            out,
            name,
            replace: false,
            control: Control::new(|_| {}, std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))),
            ground_half_width: 150.,
            collision_half_width: 60.,
            road_surface: 37,
            ground_surface: 113,
        }
    }
}

#[derive(Debug)]
pub struct Report {
    pub folder: PathBuf,
    pub length: f64,
    pub physics: &'static str,
    pub drawn_triangles: usize,
    pub collision_triangles: usize,
    pub max_cell_vertices: usize,
}

/// Writes the stage to `options.out/options.name` through a staging folder: a failed or cancelled build leaves nothing,
/// a replaced one is swapped in whole.
pub fn build(input: &Input, options: &Options) -> Result<Report, String> {
    let name = Path::new(&options.name);
    if options.name.is_empty() || name.components().count() != 1 || name.file_name().is_none() {
        return Err("the stage name must be one folder name".into());
    }
    check_distances(options.ground_half_width, options.collision_half_width, 1000.)?;
    if options.collision_half_width > options.ground_half_width {
        return Err("the collision half width is over the ground's".into());
    }
    let (n, length) = (input.line.points.len(), input.line.length());
    if n < 2 || input.line.width.len() != n {
        return Err("the line needs two points and a width per point".into());
    }
    if !(0. ..=length).contains(&input.start) || !(input.start < input.finish && input.finish <= length) {
        return Err(format!("start {} and finish {} must lie on the line (0..{length})", input.start, input.finish));
    }
    let to = Destination {
        out: &options.out,
        name: &options.name,
        replace: options.replace,
        marker: BUILD_FILE,
        prefix: "tm",
        replaces: "this builder made",
    };
    let (report, folder) = publish(&to, |staging| write(input, options, staging))?;
    Ok(Report { folder, ..report })
}

/// The coarse lattice cells whose centre lies within `radius` of `line`, in order.
fn cells(line: &Line, radius: f64) -> Vec<(i64, i64)> {
    let reach = (radius / COARSE as f64).ceil() as i64;
    let mut set = HashSet::new();
    let mut s = 0.0_f64;
    loop {
        let p = line.sample(s.min(line.length())).0;
        let (ci, cj) = ((p[0] / COARSE as f64).floor() as i64, (p[1] / COARSE as f64).floor() as i64);
        for i in ci - reach..=ci + reach {
            for j in cj - reach..=cj + reach {
                let centre = |c: i64| (c as f64 + 0.5) * COARSE as f64;
                if (centre(i) - p[0]).hypot(centre(j) - p[1]) <= radius {
                    set.insert((i, j));
                }
            }
        }
        if s >= line.length() {
            break;
        }
        s += COARSE as f64 * 0.5;
    }
    let mut cells: Vec<_> = set.into_iter().collect();
    cells.sort_unstable();
    cells
}

/// The terrain sampled at whole metres, each point once.
struct Lattice<'a> {
    ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync),
    heights: HashMap<(i64, i64), Option<f64>>,
}

impl Lattice<'_> {
    fn height(&mut self, i: i64, j: i64) -> Option<f64> {
        *self.heights.entry((i, j)).or_insert_with(|| (self.ground)(i as f64, j as f64))
    }

    /// The upward unit normal at `(i, j)` from the heights `step` metres either side (one-sided at a missing one).
    fn normal(&mut self, i: i64, j: i64, step: i64) -> [f32; 3] {
        let centre = self.height(i, j);
        let mut slope = |di: i64, dj: i64| match (self.height(i - di, j - dj), centre, self.height(i + di, j + dj)) {
            (Some(a), _, Some(b)) => (b - a) / (2 * step) as f64,
            (Some(a), Some(c), None) => (c - a) / step as f64,
            (None, Some(c), Some(b)) => (b - c) / step as f64,
            _ => 0.,
        };
        let (dx, dy) = (slope(step, 0), slope(0, step));
        let l = (dx * dx + dy * dy + 1.).sqrt();
        [(-dx / l) as f32, (-dy / l) as f32, (1. / l) as f32]
    }
}

/// The ground's triangles, clockwise seen from above (the BTB mesh's winding): `(fine, coarse)`, each cell left out
/// where a corner has no terrain. Planar UVs in world metres over [`UV_PERIOD`] about `anchor`.
fn ground_triangles(
    line: &Line,
    ground: &(dyn Fn(f64, f64) -> Option<f64> + Sync),
    half_width: f64,
    collision_half_width: f64,
    surface: u8,
    anchor: [f64; 2],
) -> (Vec<Triangle>, Vec<Triangle>) {
    let fine: HashSet<_> = cells(line, collision_half_width).into_iter().collect();
    let all = cells(line, half_width);
    let mut lattice = Lattice { ground, heights: HashMap::new() };
    let (mut near, mut far) = (Vec::new(), Vec::new());
    for (ci, cj) in all {
        let (step, out) = if fine.contains(&(ci, cj)) { (1, &mut near) } else { (COARSE, &mut far) };
        for a in 0..COARSE / step {
            for b in 0..COARSE / step {
                let (i0, j0) = (ci * COARSE + a * step, cj * COARSE + b * step);
                let corner = |lattice: &mut Lattice, di: i64, dj: i64| {
                    let (i, j) = (i0 + di * step, j0 + dj * step);
                    let z = lattice.height(i, j)?;
                    let uv = [((i as f64 - anchor[0]) / UV_PERIOD) as f32, ((j as f64 - anchor[1]) / UV_PERIOD) as f32];
                    Some(([i as f64, j as f64, z], uv, lattice.normal(i, j, step)))
                };
                let [Some(p00), Some(p01), Some(p10), Some(p11)] =
                    [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(di, dj)| corner(&mut lattice, di, dj))
                else {
                    continue;
                };
                for c in [[p00, p01, p10], [p10, p01, p11]] {
                    out.push(Triangle {
                        pos: c.map(|v| v.0),
                        uv: c.map(|v| v.1),
                        normal: c.map(|v| v.2),
                        material: Some(u32::from(surface)),
                    });
                }
            }
        }
    }
    (near, far)
}

/// Segments of a line binned in plan, to ask how far a point is from the road and how wide the road is there.
struct Roadside<'a> {
    line: &'a Line,
    bins: HashMap<(i64, i64), Vec<usize>>,
}

impl<'a> Roadside<'a> {
    const BIN: f64 = 8.;

    fn new(line: &'a Line) -> Self {
        let bin = |v: f64| (v / Self::BIN).floor() as i64;
        let mut bins: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, w) in line.points.windows(2).enumerate() {
            for x in bin(w[0][0].min(w[1][0]))..=bin(w[0][0].max(w[1][0])) {
                for y in bin(w[0][1].min(w[1][1]))..=bin(w[0][1].max(w[1][1])) {
                    bins.entry((x, y)).or_default().push(i);
                }
            }
        }
        Self { line, bins }
    }

    /// Whether `p` lies on the road: within half the width of the segment nearest to it.
    fn on_road(&self, p: [f64; 2]) -> bool {
        let bin = |v: f64| (v / Self::BIN).floor() as i64;
        let (bx, by) = (bin(p[0]), bin(p[1]));
        let mut best = (f64::MAX, 0.);
        for x in bx - 1..=bx + 1 {
            for y in by - 1..=by + 1 {
                for &i in self.bins.get(&(x, y)).into_iter().flatten() {
                    let (a, b) = (self.line.points[i], self.line.points[i + 1]);
                    let v = [b[0] - a[0], b[1] - a[1]];
                    let den = v[0] * v[0] + v[1] * v[1];
                    let t = if den > 1e-9 {
                        (((p[0] - a[0]) * v[0] + (p[1] - a[1]) * v[1]) / den).clamp(0., 1.)
                    } else {
                        0.
                    };
                    let d = (p[0] - a[0] - t * v[0]).hypot(p[1] - a[1] - t * v[1]);
                    if d < best.0 {
                        best = (d, self.line.width[i] * (1. - t) + self.line.width[i + 1] * t);
                    }
                }
            }
        }
        best.0 <= best.1 * 0.5
    }
}

/// The settings: the sun and the renderer's own air, north the stage's +z.
const SETTINGS_INI: &str =
    "[SETTINGS]\nsunDirection=-0.843359,-0.503774,0.186968\n\n[ReRbrAir]\nmist=0\nnorth=0, 0, 1\n";

fn write(input: &Input, options: &Options, folder: &Path) -> Result<Report, String> {
    let control = &options.control;
    let Course { mut line, start, finish, from, origin } = Course::new(&input.line, input.start, input.finish, false);
    for (i, p) in line.points.iter_mut().enumerate() {
        p[2] = (input.ground)(p[0], p[1])
            .ok_or_else(|| format!("no terrain under the line at {:.0} m", line.at[i] + from))?;
    }
    let anchor = origin.map(|v| (v / UV_PERIOD).round() * UV_PERIOD);
    let (road_id, ground_id) = (u32::from(options.road_surface), u32::from(options.ground_surface));

    let (mut fine, coarse) = ground_triangles(
        &line,
        input.ground,
        options.ground_half_width,
        options.collision_half_width,
        options.ground_surface,
        anchor,
    );
    if fine.is_empty() {
        return Err("no terrain near the line".into());
    }
    control.check()?;

    // The road: the band over the fine ground, its faces on the road where the line's width reaches and on the ground
    // beyond; the ground faces it covers go and those it touches settle onto it.
    control.say(&format!("{} fine and {} coarse ground triangles; re-meshing the road", fine.len(), coarse.len()));
    let surface = remesh::build(&line, &Grid::new(fine.iter().collect(), 4.));
    let side = Roadside::new(&line);
    let mut ground: Vec<Triangle> = Vec::with_capacity(fine.len());
    for mut t in fine.drain(..) {
        if surface.replaces(&t) {
            continue;
        }
        for p in &mut t.pos {
            if let Some(z) = surface.settled(*p) {
                p[2] = z;
            }
        }
        ground.push(t);
    }
    let road: Vec<Triangle> = surface
        .triangles
        .iter()
        .map(|t| {
            let mut t = *t;
            let c = [0, 1].map(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.);
            t.material = Some(if side.on_road(c) { road_id } else { ground_id });
            let n = t.normal().map(|v| v as f32);
            t.normal = [if n[2] < 0. { n.map(|v| -v) } else { n }; 3];
            t.uv = t.pos.map(|p| [0, 1].map(|k| ((p[k] - anchor[k]) / UV_PERIOD) as f32));
            t
        })
        .collect();
    drop(surface);
    if road.is_empty() {
        return Err("the road band found no ground to follow".into());
    }
    control.say(&format!("{} road triangles replace {} ground triangles", road.len(), ground.len()));
    control.check()?;

    // Collision: the fine ground and the road. The driveline's heights, the physics and the spawn come from it.
    let collision: Vec<&Triangle> = ground.iter().chain(&road).collect();
    let grid = Grid::new(collision.clone(), 4.);
    let (missing, along) = snap_to_ground(&mut line, &grid);
    if missing > line.points.len() / 100 {
        return Err(format!("{missing}/{} driveline points have no collision within 3 m", line.points.len()));
    }
    let physics = surfaces::physics(along);
    let (spawn, heading) = {
        let (p, tangent) = line.sample((start - GRID_BEHIND).max(0.));
        let (z, _) = ground_near(&grid, p).ok_or("no ground under the start position")?;
        ([p[0], p[1], z], tangent)
    };
    drop(grid);

    let mut objects = Objects::new(&folder.join("Objects.zip"), "tm")?;
    let mut bank = TextureZip::new(&folder.join("Textures.zip"))?;
    let (mut sections, mut names) = (String::new(), Vec::new());

    // Drawn: the road and the ground (the fine ground too, then the coarse), by material and scenery cell.
    let mut tiles = BTreeMap::<(usize, (i64, i64)), Builder>::new();
    let drawn = [(0, road.iter()), (1, ground.iter()), (1, coarse.iter())];
    for (material, triangles) in drawn {
        for t in triangles {
            let cell =
                |k: usize| (((t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3. - origin[k]) / SCENERY_CELL).floor() as i64;
            // A road face that fell off the road's width is ground to the eye as it is to the wheels.
            let material = if material == 0 && t.material != Some(road_id) { 1 } else { material };
            tiles.entry((material, (cell(0), cell(1)))).or_default().add(t, None, origin, true);
        }
    }
    let mut drawn_triangles = 0;
    for (m, colour) in [ROAD_COLOUR, GROUND_COLOUR].into_iter().enumerate() {
        let texture = bank.put(textures::flat(colour), "dds")?;
        let name = format!("tm\\{m}");
        materials::section(&mut sections, &name, &texture, false);
        names.push(name);
    }
    for ((material, _), builder) in &tiles {
        control.check()?;
        let entries = format!("LODIn=0\nLODOut={FAR_REACH}\nVisible=1\nShadowCaster=1\nCollisionModel=-1\n");
        mesh(&mut objects, builder, &names[*material], "identity", &entries)?;
        drawn_triangles += builder.triangles.len();
    }
    drop(tiles);
    control.say(&format!("{drawn_triangles} drawn triangles"));

    let (collision_triangles, ids, maps) =
        collision_meshes(&collision, origin, &mut objects, &mut bank, &mut sections, &mut names, surfaces::weathers)?;
    let textures = bank.count;
    bank.finish()?;

    let write = |file: &str, text: String| ini::write(folder, file, text);
    write("objectlist.ini", objects.finish()?)?;
    write("materials.ini", ini::materials_ini(&names, &sections))?;
    write("mat.ini", ini::mat_ini(ids.len(), &maps))?;
    let length = input.finish - input.start;
    let info = ini::TrackInfo {
        name: &input.title,
        physics,
        author: "OpenStreetMap contributors, SPW",
        version: "rbr-track-maker local build",
        length_km: length / 1000.,
        comment: &format!("Built locally from {}", input.source),
        splashscreen: None,
        country: input.country,
        place: input.place,
        circuit: false,
    };
    write("track.ini", info.ini())?;
    write("settings.ini", SETTINGS_INI.into())?;
    let at: Vec<f64> = (0..line.points.len()).map(|i| i as f64 * 2.5).collect();
    write("driveline.ini", ini::driveline_ini(&line.points, &at, origin, false))?;
    let mut notes = timing_keys(start, finish, line.length(), &[], false);
    let called = pacenotes::notes(&line.points, &line.at, start, finish);
    notes.extend(called.iter().map(|n| (n.tag, n.flags, n.distance)));
    write("pacenotes.ini", ini::pacenotes_ini(&mut notes))?;
    write("spawn.ini", ini::spawn_ini(spawn, heading, origin))?;
    let provenance = serde_json::json!({
        "source": input.source, "origin": origin, "physics": physics, "length_m": length,
        "start_m": start, "finish_m": finish, "ground_half_width_m": options.ground_half_width,
        "collision_half_width_m": options.collision_half_width,
        "road_surface": options.road_surface, "ground_surface": options.ground_surface,
        "drawn_triangles": drawn_triangles, "collision_triangles": collision_triangles,
        "road_triangles": road.len(), "textures": textures, "pacenotes": called.len(),
        "missing_ground_points": missing,
    });
    ini::write_provenance(folder, BUILD_FILE, &provenance)?;
    control.say("validating BTB collision cells");
    let stats = check_cells(folder)?;
    control.say(&format!("{} cells, largest {}/65536 vertices", stats.cells, stats.max_vertices));
    Ok(Report {
        folder: folder.to_owned(),
        length,
        physics,
        drawn_triangles,
        collision_triangles,
        max_cell_vertices: stats.max_vertices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicBool, Arc};

    const X0: f64 = 700_000.;
    const Y0: f64 = 600_000.;
    const RADIUS: f64 = 12.;

    fn plane(x: f64, y: f64) -> Option<f64> {
        Some(100. + 0.05 * (x - 0.) + 0.02 * (y - 0.) - 0.05 * X0 - 0.02 * Y0)
    }

    /// Two straights of 281 m joined by a 180° hairpin, 600 m in all, at (700000, 600000), 5 m wide.
    fn hairpin() -> Line {
        let straight = (600. - std::f64::consts::PI * RADIUS) / 2.;
        let mut points = Vec::new();
        let mut s = 0.;
        while s < straight {
            points.push([X0 + s, Y0, 0.]);
            s += 2.;
        }
        for k in 0..=36 {
            let a = -std::f64::consts::FRAC_PI_2 + f64::from(k) * std::f64::consts::PI / 36.;
            points.push([X0 + straight + RADIUS * a.cos(), Y0 + RADIUS + RADIUS * a.sin(), 0.]);
        }
        let mut s = 0.;
        while s < straight {
            points.push([X0 + straight - s, Y0 + 2. * RADIUS, 0.]);
            s += 2.;
        }
        let n = points.len();
        Line::new(points, vec![5.; n])
    }

    fn options(name: &str) -> Options {
        let out = std::env::temp_dir().join(format!("rbr-track-maker-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        Options {
            control: Control::new(|_| {}, Arc::new(AtomicBool::new(false))),
            ground_half_width: 90.,
            collision_half_width: 30.,
            ..Options::new(out, "TM_test".into())
        }
    }

    fn input<'a>(ground: &'a (dyn Fn(f64, f64) -> Option<f64> + Sync)) -> Input<'a> {
        let line = hairpin();
        let finish = line.length() - 60.;
        Input {
            line,
            start: 60.,
            finish,
            ground,
            title: "Test".into(),
            source: "a synthetic plane".into(),
            country: Some("BE"),
            place: Some([50.4, 5.75]),
        }
    }

    #[test]
    fn a_tilted_plane_with_a_hairpin_writes_a_stage_whose_cells_check() {
        let options = options("plane");
        let input = input(&plane);
        let report = build(&input, &options).unwrap();
        assert_eq!(report.physics, "tarmac");
        assert!(report.drawn_triangles > 0 && report.max_cell_vertices > 0);
        let read = |file: &str| std::fs::read_to_string(report.folder.join(file)).unwrap();
        // The provenance's origin, and the driveline on the plane to the centimetre.
        let provenance: serde_json::Value = serde_json::from_str(&read(BUILD_FILE)).unwrap();
        let origin: Vec<f64> = provenance["origin"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let keys: Vec<Vec<f64>> = read("driveline.ini")
            .lines()
            .filter(|l| l.starts_with('K'))
            .map(|l| l.split('=').nth(1).unwrap().split(',').map(|v| v.trim().parse().unwrap()).collect())
            .collect();
        assert!(keys.len() > 200);
        for k in &keys {
            let z = plane(k[0] + origin[0], k[1] + origin[1]).unwrap();
            assert!((k[2] - z).abs() < 0.05, "{} vs {z}", k[2]);
        }
        // Both surfaces are in collision.
        let mat = read("mat.ini");
        assert!(mat.contains("data0=37 37") && mat.contains("113"), "{mat}");
        let notes = read("pacenotes.ini");
        assert!(notes.contains("type=21\nflag=0\ndistance=50.0000"), "{notes}");
        assert!(notes.contains("type=22\nflag=0\ndistance="));
        assert!(read("track.ini").contains("countrycode=BE\n"));
        // A second build only replaces with `replace`.
        assert!(build(&input, &options).is_err());
        assert!(build(&input, &Options { replace: true, ..options }).is_ok());
        let _ = std::fs::remove_dir_all(report.folder.parent().unwrap());
    }

    #[test]
    fn the_ground_stays_within_its_half_width_and_skips_missing_terrain() {
        let line = hairpin();
        let near = |p: [f64; 3]| {
            (0..=600).any(|s| {
                let q = line.sample(f64::from(s)).0;
                (p[0] - q[0]).hypot(p[1] - q[1]) <= 90. + 6.
            })
        };
        let (fine, coarse) = ground_triangles(&line, &plane, 90., 30., 113, [X0, Y0]);
        assert!(!fine.is_empty() && !coarse.is_empty());
        assert!(fine.iter().chain(&coarse).flat_map(|t| t.pos).all(near));
        // Winding clockwise from above, normals up.
        assert!(fine.iter().all(|t| t.normal()[2] < 0.) && fine.iter().all(|t| t.normal[0][2] > 0.));
        // A patch of missing terrain beside the road leaves cells out.
        let hole = |x: f64, y: f64| {
            (!((X0 + 100. ..X0 + 120.).contains(&x) && (Y0 + 10. ..Y0 + 20.).contains(&y)))
                .then(|| plane(x, y))
                .flatten()
        };
        let (holed, _) = ground_triangles(&line, &hole, 90., 30., 113, [X0, Y0]);
        assert!(holed.len() < fine.len());
        let missing = |t: &Triangle| {
            t.pos.iter().any(|p| (X0 + 100. ..X0 + 120.).contains(&p[0]) && (Y0 + 10. ..Y0 + 20.).contains(&p[1]))
        };
        assert!(!holed.iter().any(missing));
        // The whole build copes as long as the road has ground.
        let options = options("hole");
        let report = build(&input(&hole), &options).unwrap();
        assert!(report.collision_triangles > 0);
        let _ = std::fs::remove_dir_all(&options.out);
        // A road without ground fails and leaves nothing.
        let none = |_: f64, _: f64| None;
        let options = self::options("none");
        assert!(build(&input(&none), &options).is_err());
        assert!(!options.out.join(&options.name).exists());
        let _ = std::fs::remove_dir_all(&options.out);
    }
}

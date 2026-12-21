//! Build the Playground (rerbr) greybox as a self-contained BTB circuit.
mod banks;
mod gravel;
mod landscape;
mod lanes;
mod plan;
mod signs;
mod surface;
mod terrain;
mod trees;

use geo::{Area, MultiPolygon, TriangulateEarcut};
use rbr_btb_writer::{bank::TextureZip, ini, materials, mesh, objects::Objects, stage};
use std::fmt::Write;
use std::path::Path;

#[derive(Default)]
struct Mesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    wear: Vec<f32>,
    uvs: Vec<[f32; 2]>,
}

impl Mesh {
    fn face(&mut self, points: [[f32; 3]; 3]) {
        let [a, b, c] = points;
        let delta = |p: [f32; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
        let [x, y, z] = delta(b);
        let [u, v, w] = delta(c);
        let n = [y * w - z * v, z * u - x * w, x * v - y * u];
        let length = n[0].hypot(n[1]).hypot(n[2]);
        if length > 1e-6 {
            self.positions.extend(points);
            self.normals.extend([n.map(|v| v / length); 3]);
        }
    }

    // A region child with fewer than nine faces disappears from BTB
    // collision (notes/btb.md). Tile the level areas so neither the
    // apron nor long narrow strips between test lanes get dropped.
    fn flat(area: &MultiPolygon) -> Self {
        use geo::{BooleanOps, Rect};
        let mut mesh = Self::default();
        for x in (0..1000).step_by(20) {
            let strip = area.intersection(&Rect::new((x as f64, 0.), ((x + 20) as f64, 650.)).to_polygon());
            for y in (0..650).step_by(20) {
                let tile = strip
                    .intersection(&Rect::new((x as f64, y as f64), ((x + 20) as f64, (y + 20) as f64)).to_polygon());
                for triangle in tile.iter().flat_map(|p| p.earcut_triangles_iter()) {
                    let mut points = triangle.to_array();
                    if triangle.signed_area() < 0. {
                        points.swap(1, 2);
                    }
                    mesh.face(points.map(|p| [p.x as f32, 0., -p.y as f32]));
                }
            }
        }
        mesh
    }

    fn write(&self, objects: &mut Objects, material: &str, collision: bool) -> Result<(), String> {
        // Keep individual objects inside the 16-bit vertex range.
        const CHUNK: usize = 60_000;
        for (i, (positions, normals)) in self.positions.chunks(CHUNK).zip(self.normals.chunks(CHUNK)).enumerate() {
            let planar;
            let uvs = if self.uvs.is_empty() {
                planar = positions.iter().map(|p| [p[0] / 10., p[2] / 10.]).collect::<Vec<_>>();
                &planar[..]
            } else {
                &self.uvs[i * CHUNK..i * CHUNK + positions.len()]
            };
            let triangles = (0..positions.len() as u32).step_by(3).map(|i| [i, i + 1, i + 2]).collect::<Vec<_>>();
            // BTB layer weights use UV sets 2 and 3. UV0 stays unchanged for collision.
            let (mut weights, mut unused, mut extra) = (Vec::new(), Vec::new(), Vec::new());
            if !self.wear.is_empty() {
                weights.extend(self.wear[i * CHUNK..i * CHUNK + positions.len()].iter().map(|&w| [w, 0.]));
                unused.resize(positions.len(), [0.; 2]);
                extra.extend([weights.as_slice(), unused.as_slice()]);
            }
            let bytes = mesh::write(&mesh::XMesh {
                positions,
                normals,
                uvs,
                uvs2: (!extra.is_empty()).then_some(uvs),
                more: &extra,
                triangles: &triangles,
                material,
            });
            let model = if collision { 0 } else { -1 };
            objects.add(
                &bytes,
                "identity",
                &format!("LODIn=0\nVisible=1\nShadowCaster=0\nCollisionModel={model}\n"),
            )?;
        }
        Ok(())
    }
}

fn build(folder: &Path, course: lanes::Course, cache: Option<&Path>) -> Result<(stage::CellStats, usize), String> {
    let plan = plan::build();
    let mut objects = Objects::new(&folder.join("Objects.zip"), "yard")?;
    let mut bank = TextureZip::new(&folder.join("Textures.zip"))?;
    let mut forest = cache.map(|dir| trees::Forest::load(dir, &mut bank)).transpose()?;
    let mut sections = String::new();
    let mut names = vec![];
    let mut maps = String::new();
    let (mut grass, gravel) = plan.quarry.meshes(&plan.grass, &plan.gravel)?;
    let [mut pine, fir, spruce] = landscape::basin(&mut grass, forest.as_mut());
    banks::smooth(&mut grass);
    let [stone, scrub, leaf, bark, tufts] = banks::plant(&plan.grass, &grass, &mut pine, forest.as_mut());
    let mut white = lanes::paint();
    let mut posts = lanes::posts(&mut white);
    let [steel, red, ink] = signs::draw(&plan, &mut white, &mut posts);
    let layers = [
        ("tarmac", 37, [84, 86, 88], Mesh::flat(&plan.tarmac)),
        ("gravel", 17, [176, 139, 95], gravel),
        ("grass", 97, [102, 124, 70], grass),
        ("paint", 0, [228, 219, 182], white),
        ("marker", 0, [247, 83, 18], posts),
        ("steel", 0, [139, 145, 147], steel),
        ("red", 0, [215, 37, 29], red),
        ("ink", 0, [24, 24, 21], ink),
        ("stone", 0, [126, 118, 101], stone),
        ("scrub", 0, [73, 91, 44], scrub),
        ("leaf", 0, [110, 125, 53], leaf),
        ("bark", 0, [90, 71, 54], bark),
        ("tufts", 0, [150, 152, 74], tufts),
        ("pine", 0, [40, 75, 47], pine),
        ("fir", 0, [54, 87, 56], fir),
        ("spruce", 0, [43, 74, 63], spruce),
    ];
    let expected = layers.iter().filter(|l| l.1 != 0).map(|l| l.3.positions.len() / 3).sum::<usize>();
    for (index, (name, id, rgb, geometry)) in layers.into_iter().enumerate() {
        if geometry.positions.is_empty() && id == 0 {
            continue;
        }
        let name = format!("yard\\{name}");
        let (size, mut pixels) = surface::tile(id, rgb);
        let texture = bank.put(rbr_formats::dds::rgba8_file(size, size, &pixels), "dds")?;
        let mut extras = materials::Extras::default();
        if !geometry.wear.is_empty() {
            let white = bank.put(rbr_btb_writer::textures::flat([1.; 4]), "dds")?;
            for texel in pixels.chunks_exact_mut(4) {
                for value in &mut texel[..3] {
                    *value = (*value as f32 * 0.72) as u8;
                }
            }
            let packed = bank.put(rbr_formats::dds::rgba8_file(size, size, &pixels), "dds")?;
            extras.layers = Some(materials::Layers {
                diffuse: white,
                mask: String::new(),
                details: [texture.clone(), packed, texture.clone(), texture.clone()],
                scale: [[1.; 2]; 4],
                magic: 1.,
                world: None,
                uv: true,
                blend: None,
                height: None,
            });
        }
        materials::section_with(&mut sections, &name, &texture, false, &extras);
        geometry.write(&mut objects, &name, id != 0)?;
        names.push(name);
        if id != 0 {
            writeln!(maps, "[MAP{index}]\ntexture={texture}").unwrap();
            for (key, surface) in [("data", id), ("damp", id + 1), ("wet", id + 2)] {
                let row = vec![surface.to_string(); 16].join(" ");
                for i in 0..16 {
                    writeln!(maps, "{key}{i}={row}").unwrap();
                }
            }
        }
    }
    if let Some(forest) = forest {
        forest.write(&mut objects, &mut sections, &mut names)?;
    }
    bank.finish()?;
    ini::write(folder, "objectlist.ini", objects.finish()?)?;
    ini::write(folder, "materials.ini", ini::materials_ini(&names, &sections))?;
    ini::write(folder, "mat.ini", ini::mat_ini(3, &maps))?;
    let circuit = matches!(course, lanes::Course::Mixed);
    let (lap, finish) = course.route(plan.lap);
    let info = ini::TrackInfo {
        name: "Playground (rerbr)",
        physics: "tarmac",
        author: "ReRBR",
        version: "0.4",
        length_km: finish / 1000.,
        comment: "Wooded practice circuit",
        splashscreen: None,
        country: None,
        place: None,
        circuit,
    };
    ini::write(folder, "track.ini", info.ini())?;
    ini::write(folder, "settings.ini", "[SETTINGS]\nsunDirection=-0.843359,-0.503774,0.186968\n")?;
    ini::write(folder, "driveline.ini", ini::driveline_ini(&lap.points, &lap.at, [0.; 2], circuit))?;
    ini::write(
        folder,
        "pacenotes.ini",
        ini::stage_notes(circuit, (0., finish, lap.length()), std::iter::empty(), &[]),
    )?;
    let (pos, dir) = lap.sample(0.);
    ini::write(folder, "spawn.ini", ini::spawn_ini(pos, dir, [0.; 2]))?;
    ini::write(folder, "kiln-yard.txt", "Generated by rerbr-playground\n")?;
    Ok((stage::check_cells(folder)?, expected))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let out = args.next().ok_or(
        "usage: rerbr-playground OUT [--course mixed|jumps|washboard] [--tree-cache DIR] [--replace] [--prepare]",
    )?;
    let (mut replace, mut prepare) = (false, false);
    let mut cache = trees::local_cache();
    let mut course = lanes::Course::Mixed;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--course") => {
                course = match args.next().as_deref().and_then(|s| s.to_str()) {
                    Some("mixed") => lanes::Course::Mixed,
                    Some("jumps") => lanes::Course::Jumps,
                    Some("washboard") => lanes::Course::Washboard,
                    _ => return Err("expected mixed, jumps or washboard".into()),
                }
            }
            Some("--tree-cache") => cache = Some(args.next().ok_or("missing tree cache directory")?.into()),
            Some("--replace") => replace = true,
            Some("--prepare") => prepare = true,
            _ => return Err(format!("unknown option {arg:?}")),
        }
    }
    match &cache {
        Some(dir) => println!("Using Spa tree bakes from {}", dir.display()),
        None => println!("Using procedural trees (no Spa tree cache found)"),
    }
    let to = stage::Destination {
        out: Path::new(&out),
        name: "Kiln_Yard",
        replace,
        marker: "kiln-yard.txt",
        prefix: "yard",
        replaces: "generated by rerbr-playground",
    };
    let ((stats, expected), path) = stage::publish(&to, |folder| build(folder, course, cache.as_deref()))?;
    if prepare {
        let stage = stage::prepare(&path, &to.out.join("Kiln_Yard-stage"), None)?;
        let bytes = std::fs::read(format!("{stage}.col")).map_err(|e| e.to_string())?;
        let col = rbr_formats::col::parse(&bytes).map_err(|e| e.to_string())?;
        let actual = col.cells.iter().map(|c| c.tree.triangles.len()).sum::<usize>();
        if actual != expected {
            return Err(format!("BTB exported {actual} of {expected} collision faces"));
        }
        println!("Stage: {stage} ({actual} collision faces)");
        rbr_btb_writer::probe::run(&to.out.join("Kiln_Yard-stage"))?;
    }
    println!("{} ({} collision cells, {} vertices max)", path.display(), stats.cells, stats.max_vertices);
    Ok(())
}

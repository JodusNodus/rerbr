//! Build the Playground (rerbr) greybox as a self-contained BTB circuit.
mod banks;
mod drift;
mod gravel;
mod landscape;
mod lanes;
mod november;
mod plan;
mod props;
mod quarry;
mod scenery;
mod service;
mod shoulders;
mod signs;
mod strips;
mod surface;
mod terrain;
mod trees;
mod verges;
mod wear;
mod woodland;

use geo::{Area, MultiPolygon, TriangulateEarcut};
use rbr_btb_writer::{bank::TextureZip, ini, materials, mesh, objects::Objects, stage};
use std::fmt::Write;
use std::path::Path;

// Keep the authored SVG, terrain and all object anchors in one coordinate
// system. Convert uniformly at export so slopes and normals are unchanged.
const UNITS_PER_METRE: f64 = 1.5;
const M: f32 = UNITS_PER_METRE as f32;

#[derive(Default)]
struct Mesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    wear: Vec<f32>,
    edge: Vec<f32>,
    dry: Vec<f32>,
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
    // drift circuit nor long narrow strips between test lanes get dropped.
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
        let model = if collision { 0 } else { -1 };
        self.object(objects, material, &format!("LODIn=0\nVisible=1\nShadowCaster=0\nCollisionModel={model}\n"))
    }

    fn object(&self, objects: &mut Objects, material: &str, entries: &str) -> Result<(), String> {
        // Keep individual objects inside the 16-bit vertex range.
        const CHUNK: usize = 60_000;
        for (i, (positions, normals)) in self.positions.chunks(CHUNK).zip(self.normals.chunks(CHUNK)).enumerate() {
            let positions = positions.iter().map(|p| p.map(|x| x / M)).collect::<Vec<_>>();
            let planar;
            let uvs = if self.uvs.is_empty() {
                planar = positions.iter().map(|p| [p[0] / 10., p[2] / 10.]).collect::<Vec<_>>();
                &planar[..]
            } else {
                &self.uvs[i * CHUNK..i * CHUNK + positions.len()]
            };
            let triangles = (0..positions.len() as u32).step_by(3).map(|i| [i, i + 1, i + 2]).collect::<Vec<_>>();
            // BTB layer weights use UV sets 2 and 3. UV0 stays unchanged for collision.
            let (mut weights, mut dry, mut extra) = (Vec::new(), Vec::new(), Vec::new());
            if !self.wear.is_empty() {
                weights.extend(
                    self.wear[i * CHUNK..i * CHUNK + positions.len()]
                        .iter()
                        .enumerate()
                        .map(|(j, &w)| [w, self.edge.get(i * CHUNK + j).copied().unwrap_or_default()]),
                );
                if self.dry.is_empty() {
                    dry.resize(positions.len(), [0.; 2]);
                } else {
                    dry.extend(self.dry[i * CHUNK..i * CHUNK + positions.len()].iter().map(|&w| [w, 0.]));
                }
                extra.extend([weights.as_slice(), dry.as_slice()]);
            }
            let bytes = mesh::write(&mesh::XMesh {
                positions: &positions,
                normals,
                uvs,
                uvs2: (!extra.is_empty()).then_some(uvs),
                more: &extra,
                triangles: &triangles,
                material,
            });
            objects.add(&bytes, "identity", entries)?;
        }
        Ok(())
    }
}

fn build(folder: &Path, course: lanes::Course, cache: Option<&Path>) -> Result<(stage::CellStats, usize), String> {
    let plan = plan::build();
    let mut objects = Objects::new(&folder.join("Objects.zip"), "yard")?;
    let mut bank = TextureZip::new(&folder.join("Textures.zip"))?;
    let mut forest = trees::Forest::load(cache)?;
    let mut woodland = woodland::Woodland::load()?;
    let mut sections = String::new();
    let mut names = vec![];
    let mut maps = String::new();
    let (mut grass, gravel) = plan.quarry.meshes(&plan.grass, &plan.gravel, &plan.tarmac)?;
    landscape::basin(&mut grass);
    let ground = verges::Ground::new(&grass);
    let kit = service::draw(&ground);
    let library = props::library();
    let mut bends = signs::bends(&plan, &ground);
    if let Some(dir) = &library {
        println!("Using roadside props from {}", dir.display());
        let sites = props::sites(dir, &mut bends);
        props::write(dir, &sites, &ground, &mut bank, &mut objects, &mut sections, &mut names)?;
    }
    let mut white = lanes::paint();
    let mut posts = lanes::posts(&ground, &mut white);
    let [mut steel, red, mut ink] = signs::draw(&bends, &ground, &mut white, &mut posts);
    verges::write(&ground, &plan.grass, &mut bank, &mut objects, &mut sections, &mut names)?;
    strips::write(&ground, &plan.grass, &mut bank, &mut objects, &mut sections, &mut names)?;
    signs::delineators(&ground, &mut white, &mut ink);
    let mut amber = lanes::clipping(&plan);
    let (beam, wall) = drift::rails(&plan, &ground, &mut steel, &mut amber);
    banks::smooth(&mut grass);
    let mut floor = surface::Floor::default();
    let [stone, scrub, leaf, bark, pine] =
        banks::plant(&plan, &grass, forest.as_mut(), woodland.as_mut(), library.is_some(), &mut floor);
    let [flint, shale] = wear::stones(&gravel);
    let [concrete, rubber, chalk, iron, yellow] = quarry::draw(&grass);
    let layers = [
        ("tarmac", 37, [84, 86, 88], Mesh::flat(&plan.tarmac)),
        ("gravel", 17, [174, 170, 160], gravel),
        ("grass", 97, [104, 107, 73], grass),
        ("guardrail", 0, [122, 127, 126], beam),
        ("paint", 0, [228, 219, 182], white),
        ("amber", 0, [247, 183, 45], amber),
        ("marker", 0, [247, 83, 18], posts),
        ("steel", 0, [139, 145, 147], steel),
        ("red", 0, [215, 37, 29], red),
        ("ink", 0, [24, 24, 21], ink),
        ("flint", 0, [188, 186, 178], flint),
        ("shale", 0, [105, 109, 112], shale),
        ("stone", 0, [126, 118, 101], stone),
        ("scrub", 0, [91, 76, 48], scrub),
        ("leaf", 0, [114, 84, 55], leaf),
        ("bark", 0, [90, 71, 54], bark),
        ("pine", 0, [41, 63, 49], pine),
        ("concrete", 0, [156, 151, 136], concrete),
        ("tyres", 0, [39, 37, 35], rubber),
        ("chalk", 0, [159, 151, 128], chalk),
        ("iron", 0, [107, 62, 38], iron),
        ("ochre", 0, [207, 145, 42], yellow),
        ("canvas", 0, [25, 55, 78], kit.navy),
        ("safety", 0, [241, 83, 16], kit.orange),
        ("cotton", 0, [228, 223, 204], kit.white),
        ("frame", 0, [159, 161, 156], kit.steel),
        ("cases", 0, [30, 30, 33], kit.rubber),
    ];
    let expected =
        wall.positions.len() / 3 + layers.iter().filter(|l| l.1 != 0).map(|l| l.3.positions.len() / 3).sum::<usize>();
    let ground = surface::catalogue();
    let grit = surface::grit(&mut bank, ground.as_deref())?;
    for (index, (name, id, rgb, mut geometry)) in layers.into_iter().enumerate() {
        if geometry.positions.is_empty() && id == 0 {
            continue;
        }
        let rock = ground.as_deref().filter(|dir| name == "stone" && dir.join("Rock022/diff.jpg").is_file());
        let (texture, mut extras) = if name == "concrete" {
            (bank.put(rbr_image::encode(false, 512, 128, quarry::concrete()), "dds")?, materials::Extras::default())
        } else if let Some(dir) = rock {
            let pixels = surface::scan(dir, "Rock022", rgb)?;
            (bank.put(rbr_image::encode(false, 1024, 1024, pixels), "dds")?, materials::Extras::default())
        } else {
            surface::material(&mut bank, ground.as_deref(), &grit, id, rgb, &mut geometry, &floor)?
        };
        let name = format!("yard\\{name}");
        materials::section_with(&mut sections, &name, &texture, false, &extras);
        if id == 97 {
            let [long, bare] = surface::cover(geometry);
            long.write(&mut objects, &name, true)?;
            let short = format!("{name}_short");
            extras.grass = rbr_btb::scene::Grass::None;
            materials::section_with(&mut sections, &short, &texture, false, &extras);
            bare.write(&mut objects, &short, true)?;
            names.push(short);
        } else if matches!(name.as_str(), "yard\\flint" | "yard\\shale") {
            scenery::write(&geometry, &mut objects, &name, scenery::Kind::Chip)?;
        } else {
            geometry.write(&mut objects, &name, id != 0)?;
        }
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
    if let Some(woodland) = woodland {
        woodland.write(&mut bank, &mut objects, &mut sections, &mut names)?;
    }
    if let Some(forest) = forest {
        forest.write(&mut bank, &mut objects, &mut sections, &mut names)?;
    }
    wear::pavement(&plan.tarmac, &floor, &mut bank, &mut objects, &mut sections, &mut names)?;
    wall.object(&mut objects, r"yard\tarmac", "Visible=0\nCollisionOnly=1\nCollisionModel=0\nShadowCaster=0\n")?;
    let vista = String::from(r"yard\vista");
    let map = bank.put(rbr_image::encode(false, 1024, 1024, landscape::vista_map()), "dds")?;
    materials::section(&mut sections, &vista, &map, false);
    landscape::vista().write(&mut objects, &vista, false)?;
    names.push(vista);
    bank.finish()?;
    ini::write(folder, "objectlist.ini", objects.finish()?)?;
    ini::write(folder, "materials.ini", ini::materials_ini(&names, &sections))?;
    ini::write(folder, "mat.ini", ini::mat_ini(3, &maps))?;
    let circuit = matches!(course, lanes::Course::Mixed);
    let (lap, finish) = course.route(plan.lap);
    let info = ini::TrackInfo {
        name: "Playground (rerbr)",
        physics: "gravel",
        author: "ReRBR",
        version: "0.39",
        length_km: finish / 1000.,
        comment: match course {
            lanes::Course::Mixed => "Free roam on gravel and tarmac",
            lanes::Course::Verification => "Mixed verification loop",
            _ => "Suspension test lane",
        },
        splashscreen: None,
        country: None,
        place: None,
        circuit,
    };
    let mut track = info.ini();
    if circuit {
        track.push_str("free_roam=1\n");
    }
    ini::write(folder, "track.ini", track)?;
    ini::write(
        folder,
        "settings.ini",
        "[SETTINGS]\nsunDirection=-0.843359,-0.503774,0.186968\n\n[ReRbrGrass]\nwhole_track=1\nluminance=0.075,0.35\n",
    )?;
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
        "usage: rerbr-playground OUT [--course mixed|verification|jumps|washboard|smooth] [--tree-cache DIR] [--replace] [--prepare]",
    )?;
    let (mut replace, mut prepare) = (false, false);
    let mut cache = trees::local_cache();
    let mut course = lanes::Course::Mixed;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--course") => {
                course = match args.next().as_deref().and_then(|s| s.to_str()) {
                    Some("mixed") => lanes::Course::Mixed,
                    Some("verification") => lanes::Course::Verification,
                    Some("jumps") => lanes::Course::Jumps,
                    Some("smooth") => lanes::Course::Smooth,
                    Some("washboard") => lanes::Course::Washboard,
                    _ => return Err("expected mixed, verification, jumps, washboard or smooth".into()),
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
        None => println!("No Spa cache, using local tree models where available and procedural fallback"),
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

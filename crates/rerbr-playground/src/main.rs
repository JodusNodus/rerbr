//! Build the Playground (rerbr) greybox as a self-contained BTB circuit.
mod landscape;
mod lanes;
mod plan;
mod terrain;

use geo::{Area, MultiPolygon, TriangulateEarcut};
use rbr_btb_writer::{bank::TextureZip, ini, materials, mesh, objects::Objects, stage};
use std::fmt::Write;
use std::path::Path;

#[derive(Default)]
struct Mesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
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

    fn flat(area: &MultiPolygon) -> Self {
        let mut mesh = Self::default();
        for triangle in area.iter().flat_map(|p| p.earcut_triangles_iter()) {
            let mut points = triangle.to_array();
            if triangle.signed_area() < 0. {
                points.swap(1, 2);
            }
            mesh.face(points.map(|p| [p.x as f32, 0., -p.y as f32]));
        }
        mesh
    }

    fn write(&self, objects: &mut Objects, material: &str, collision: bool) -> Result<(), String> {
        // Keep individual objects inside the 16-bit vertex range.
        for (positions, normals) in self.positions.chunks(60000).zip(self.normals.chunks(60000)) {
            let uvs = positions.iter().map(|p| [p[0] / 10., p[2] / 10.]).collect::<Vec<_>>();
            let triangles = (0..positions.len() as u32).step_by(3).map(|i| [i, i + 1, i + 2]).collect::<Vec<_>>();
            let bytes = mesh::write(&mesh::XMesh {
                positions,
                normals,
                uvs: &uvs,
                uvs2: None,
                more: &[],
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

fn build(folder: &Path) -> Result<stage::CellStats, String> {
    let plan = plan::build();
    let mut objects = Objects::new(&folder.join("Objects.zip"), "yard")?;
    let mut bank = TextureZip::new(&folder.join("Textures.zip"))?;
    let mut sections = String::new();
    let mut names = vec![];
    let mut maps = String::new();
    let (mut grass, gravel) = plan.quarry.meshes(&plan.grass, &plan.gravel)?;
    let [pine, fir, spruce] = landscape::basin(&mut grass);
    let layers = [
        ("tarmac", 37, [84, 86, 88], Mesh::flat(&plan.tarmac)),
        ("gravel", 17, [176, 139, 95], gravel),
        ("grass", 97, [102, 124, 70], grass),
        ("paint", 0, [228, 219, 182], lanes::paint()),
        ("pine", 0, [40, 75, 47], pine),
        ("fir", 0, [54, 87, 56], fir),
        ("spruce", 0, [43, 74, 63], spruce),
    ];
    for (index, (name, id, rgb, geometry)) in layers.into_iter().enumerate() {
        let name = format!("yard\\{name}");
        let mut pixels = Vec::new();
        for i in 0..128u32 * 128 {
            let noise = ((i.wrapping_mul(2654435761) ^ (i.wrapping_mul(19349663) >> 8)) % 15) as i32 - 7;
            pixels.extend(rgb.map(|v| (v + noise) as u8));
            pixels.push(255);
        }
        let texture = bank.put(rbr_formats::dds::rgba8_file(128, 128, &pixels), "dds")?;
        materials::section(&mut sections, &name, &texture, false);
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
    bank.finish()?;
    ini::write(folder, "objectlist.ini", objects.finish()?)?;
    ini::write(folder, "materials.ini", ini::materials_ini(&names, &sections))?;
    ini::write(folder, "mat.ini", ini::mat_ini(3, &maps))?;
    let lap = plan.lap;
    let info = ini::TrackInfo {
        name: "Playground (rerbr)",
        physics: "tarmac",
        author: "ReRBR",
        version: "0.2",
        length_km: lap.length() / 1000.,
        comment: "Wooded practice circuit",
        splashscreen: None,
        country: None,
        place: None,
        circuit: true,
    };
    ini::write(folder, "track.ini", info.ini())?;
    ini::write(folder, "settings.ini", "[SETTINGS]\nsunDirection=-0.843359,-0.503774,0.186968\n")?;
    ini::write(folder, "driveline.ini", ini::driveline_ini(&lap.points, &lap.at, [0.; 2], true))?;
    ini::write(
        folder,
        "pacenotes.ini",
        ini::stage_notes(true, (0., lap.length(), lap.length()), std::iter::empty(), &[]),
    )?;
    let (pos, dir) = lap.sample(0.);
    ini::write(folder, "spawn.ini", ini::spawn_ini(pos, dir, [0.; 2]))?;
    ini::write(folder, "kiln-yard.txt", "Generated by rerbr-playground\n")?;
    stage::check_cells(folder)
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let out = args.next().ok_or("usage: rerbr-playground OUT [--replace] [--prepare]")?;
    let (mut replace, mut prepare) = (false, false);
    for arg in args {
        match arg.to_str() {
            Some("--replace") => replace = true,
            Some("--prepare") => prepare = true,
            _ => return Err(format!("unknown option {arg:?}")),
        }
    }
    let to = stage::Destination {
        out: Path::new(&out),
        name: "Kiln_Yard",
        replace,
        marker: "kiln-yard.txt",
        prefix: "yard",
        replaces: "generated by rerbr-playground",
    };
    let (stats, path) = stage::publish(&to, build)?;
    if prepare {
        let stage = stage::prepare(&path, &to.out.join("Kiln_Yard-stage"), None)?;
        println!("Stage: {stage}");
        rbr_btb_writer::probe::run(&to.out.join("Kiln_Yard-stage"))?;
    }
    println!("{} ({} collision cells, {} vertices max)", path.display(), stats.cells, stats.max_vertices);
    Ok(())
}

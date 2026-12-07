//! A survey of the people (spectators, marshals, photographers) that BTB stage
//! authors placed as scenery objects. It reads every track of an RSF install
//! and writes per-object, per-placement, per-stage and missed-candidate tables.

use rbr_btb::scene::{place_point, Scene};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

const WORDS: &[&str] = &[
    "people", "lidi", "specta", "espect", "crowd", "publico", "gente", "katsoj", "yleis", "kuvaaj", "inimes",
    "zuschau", "kibic", "divak", "marshal", "comisari", "fotograf", "guardia", "moteros", "parejita",
];

/// The role the material and texture names show.
fn role(text: &str) -> &'static str {
    if text.contains("marshal") || text.contains("comisari") || text.contains("guardia") {
        "marshal"
    } else if text.contains("kuvaaj") || text.contains("fotograf") {
        "photographer"
    } else {
        "spectator"
    }
}

/// The minimum and maximum mesh corner: `(min, max)`.
fn extents(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    if positions.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in positions {
        for c in 0..3 {
            min[c] = min[c].min(p[c]);
            max[c] = max[c].max(p[c]);
        }
    }
    (min, max)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: people_survey <rsf_root> <out_dir>");
        std::process::exit(1);
    }
    let out = Path::new(&args[2]);
    std::fs::create_dir_all(out).unwrap();
    let mut objects = BufWriter::new(File::create(out.join("objects.tsv")).unwrap());
    let mut spots = BufWriter::new(File::create(out.join("spots.tsv")).unwrap());
    let mut stages = BufWriter::new(File::create(out.join("stages.tsv")).unwrap());
    let mut missed = BufWriter::new(File::create(out.join("missed.tsv")).unwrap());
    writeln!(
        objects,
        "stage\tobject_index\tmesh\tmaterial\tdiffuse\trole\tshape\theight\twide\tthin\ttriangles\tplacements\theads_total"
    )
    .unwrap();
    writeln!(spots, "stage\tobject_index\trole\tshape\theads\tx\ty\tz").unwrap();
    writeln!(
        stages,
        "stage\tobjects_total\tpeople_objects\tplacements\theads_spectator\theads_marshal\theads_photographer\tflat_objects\tsolid_objects"
    )
    .unwrap();
    writeln!(missed, "stage\tmesh\tmaterial\tdiffuse\theight\twide\tplacements").unwrap();

    let (mut loaded, mut failed, mut with_people) = (0, 0, 0);
    let (mut placements_total, mut heads_spectator, mut heads_marshal, mut heads_photographer) = (0, 0, 0, 0);
    for track in rbr_btb::track::scan(Path::new(&args[1])) {
        let track = match track {
            Ok(track) => track,
            Err((folder, e)) => {
                eprintln!("{}: {e}", folder.display());
                failed += 1;
                continue;
            }
        };
        let scene: Scene = match Scene::load(&track.folder) {
            Ok(scene) => scene,
            Err(e) => {
                eprintln!("{}: {e}", track.name);
                failed += 1;
                continue;
            }
        };
        loaded += 1;
        let (mut people_objects, mut placements, mut flat, mut solid) = (0, 0, 0, 0);
        let (mut stage_spectator, mut stage_marshal, mut stage_photographer) = (0, 0, 0);
        for (index, object) in scene.objects.iter().enumerate() {
            if !object.visible {
                continue;
            }
            let mesh = &scene.meshes[object.mesh];
            let Some(material) = mesh.material.map(|m| &scene.materials[m]) else { continue };
            let diffuse = material.diffuse.as_deref().unwrap_or("");
            let text = format!("{} {diffuse}", material.name).to_lowercase();
            let (min, max) = extents(&mesh.positions);
            let size = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
            let height = size[1];
            let thin = size[0].min(size[1]).min(size[2]);
            let wide = size[0].max(size[2]);
            let triangles = mesh.indices.len() / 3;
            if !WORDS.iter().any(|word| text.contains(word)) {
                if (1.2..=2.3).contains(&height) && thin < 0.10 && wide < 6.0 && triangles <= 12 {
                    writeln!(
                        missed,
                        "{}\t{}\t{}\t{diffuse}\t{height:.2}\t{wide:.2}\t{}",
                        track.name,
                        mesh.name,
                        material.name,
                        object.placements.len()
                    )
                    .unwrap();
                }
                continue;
            }
            let role = role(&text);
            let shape = if thin < 0.10 { "flat" } else { "solid" };
            let heads = if shape == "flat" { ((wide / 0.6).round() as usize).max(1) } else { 1 };
            let count = object.placements.len();
            writeln!(
                objects,
                "{}\t{index}\t{}\t{}\t{diffuse}\t{role}\t{shape}\t{height:.2}\t{wide:.2}\t{thin:.2}\t{triangles}\t{count}\t{}",
                track.name,
                mesh.name,
                material.name,
                heads * count
            )
            .unwrap();
            let centre = [(min[0] + max[0]) / 2.0, min[1], (min[2] + max[2]) / 2.0];
            for placement in &object.placements {
                let p = place_point(placement, centre);
                writeln!(
                    spots,
                    "{}\t{index}\t{role}\t{shape}\t{heads}\t{:.2}\t{:.2}\t{:.2}",
                    track.name, p[0], p[1], p[2]
                )
                .unwrap();
            }
            people_objects += 1;
            placements += count;
            if shape == "flat" {
                flat += 1
            } else {
                solid += 1
            };
            match role {
                "marshal" => stage_marshal += heads * count,
                "photographer" => stage_photographer += heads * count,
                _ => stage_spectator += heads * count,
            }
        }
        if people_objects > 0 {
            with_people += 1;
        }
        placements_total += placements;
        heads_spectator += stage_spectator;
        heads_marshal += stage_marshal;
        heads_photographer += stage_photographer;
        writeln!(
            stages,
            "{}\t{}\t{people_objects}\t{placements}\t{stage_spectator}\t{stage_marshal}\t{stage_photographer}\t{flat}\t{solid}",
            track.name,
            scene.objects.len()
        )
        .unwrap();
    }
    println!("tracks loaded: {loaded}");
    println!("tracks failed: {failed}");
    println!("tracks with people: {with_people}");
    println!("placements: {placements_total}");
    println!("heads spectator: {heads_spectator}");
    println!("heads marshal: {heads_marshal}");
    println!("heads photographer: {heads_photographer}");
}

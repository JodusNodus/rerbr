//! The surface ids of a built stage's collision (`col::build` of its files), for checking the grip ladder.
//! `cargo run --release --example grip_report -- STAGE_DIR dump OUT.tsv` writes one line per triangle
//! (`x y z x y z x y z id`, the first material's id), sorted, duplicates across cells dropped;
//! `... across [STATIONS]` prints the id at offsets -4..4 m (0.5 m steps, left positive) from the driveline at that
//! many stations along it (default 10), the highest triangle under each point.
use rbr_btb::track::Track;
use rbr_formats::col;
use std::collections::{BTreeSet, HashMap};

type Face = ([[f32; 3]; 3], u8);

fn faces(dir: &str) -> (Vec<Face>, Track) {
    let track = Track::open(std::path::Path::new(dir)).expect("track");
    let col = col::parse(&rbr_btb::col::build(&track).expect("col build")).expect("col parse");
    let maps = track.surface_maps().expect("mat.ini");
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for c in &col.cells {
        for t in &c.tree.triangles {
            let [Some(a), Some(b), Some(d)] = t.vertices.map(|v| c.vertices.get(v as usize).copied()) else { continue };
            let id = maps.maps.get(usize::from(t.materials[0])).map_or(0, |m| m[0]);
            let key: Vec<u32> = [a, b, d].iter().flatten().map(|v| v.to_bits()).collect();
            if seen.insert((key, id)) {
                out.push(([a, b, d], id));
            }
        }
    }
    (out, track)
}

fn barycentric(c: [[f32; 3]; 3], x: f32, y: f32) -> Option<[f32; 3]> {
    let d = (c[1][1] - c[2][1]) * (c[0][0] - c[2][0]) + (c[2][0] - c[1][0]) * (c[0][1] - c[2][1]);
    if d.abs() < 1e-9 {
        return None;
    }
    let a = ((c[1][1] - c[2][1]) * (x - c[2][0]) + (c[2][0] - c[1][0]) * (y - c[2][1])) / d;
    let b = ((c[2][1] - c[0][1]) * (x - c[2][0]) + (c[0][0] - c[2][0]) * (y - c[2][1])) / d;
    let e = 1.0 - a - b;
    (a >= -1e-4 && b >= -1e-4 && e >= -1e-4).then_some([a, b, e])
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (faces, track) = faces(&args[0]);
    match args[1].as_str() {
        "dump" => {
            let mut lines: Vec<String> = faces
                .iter()
                .map(|(c, id)| {
                    let v: Vec<String> = c.iter().flatten().map(|f| format!("{f:.4}")).collect();
                    format!("{} {id}", v.join(" "))
                })
                .collect();
            lines.sort();
            std::fs::write(&args[2], lines.join("\n") + "\n").expect("write");
        }
        "across" => {
            let stations: usize = args.get(2).map_or(10, |s| s.parse().expect("stations"));
            let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
            for (i, (c, _)) in faces.iter().enumerate() {
                let lo = |k: usize| c.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
                let hi = |k: usize| c.iter().map(|p| p[k]).fold(f32::MIN, f32::max);
                for x in (lo(0) / 4.).floor() as i32..=(hi(0) / 4.).floor() as i32 {
                    for y in (lo(1) / 4.).floor() as i32..=(hi(1) / 4.).floor() as i32 {
                        cells.entry((x, y)).or_default().push(i);
                    }
                }
            }
            let line = track.driveline().expect("driveline").points;
            let offsets: Vec<f32> = (-8..=8).map(|k| k as f32 * 0.5).collect();
            print!("s");
            for o in &offsets {
                print!("\t{o:+.1}");
            }
            println!();
            for k in 0..stations {
                let p = &line[(k * 2 + 1) * line.len() / (stations * 2)];
                let (nx, ny) = (-p.tangent[1] as f32, p.tangent[0] as f32);
                let n = nx.hypot(ny).max(1e-6);
                print!("{:.0}", p.distance);
                for o in &offsets {
                    let (x, y) = (p.position[0] as f32 + nx / n * o, p.position[1] as f32 + ny / n * o);
                    let mut best: Option<(f32, u8)> = None;
                    for &i in cells.get(&((x / 4.).floor() as i32, (y / 4.).floor() as i32)).into_iter().flatten() {
                        let (c, id) = &faces[i];
                        let Some(w) = barycentric(*c, x, y) else { continue };
                        let h: f32 = (0..3).map(|j| w[j] * c[j][2]).sum();
                        if h <= p.position[2] as f32 + 1. && best.is_none_or(|b| h > b.0) {
                            best = Some((h, *id));
                        }
                    }
                    print!("\t{}", best.map_or("-".into(), |b| b.1.to_string()));
                }
                println!();
            }
        }
        _ => panic!("dump OUT | across [N]"),
    }
}

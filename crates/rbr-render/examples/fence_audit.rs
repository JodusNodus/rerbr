//! Temporary audit tool: list every `.fnc` texture name, dump retail fence textures as PNGs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rbr_formats::data::Data;
use rbr_formats::{dat, dds, fnc};

fn main() {
    let install = PathBuf::from(std::env::var("RBR_DATA").expect("RBR_DATA"));
    let rsf = std::env::var("RBR_RSF").map(PathBuf::from).ok();
    let out = PathBuf::from("/tmp/fence-textures");
    std::fs::create_dir_all(&out).unwrap();
    let tex_out = out.join("retail");
    std::fs::create_dir_all(&tex_out).unwrap();

    let data = Data::new(&install, None);
    let dat_path = data.resolve("Textures\\fence.dat").expect("fence.dat");
    let bytes = std::fs::read(&dat_path).unwrap();
    let entries = dat::parse(&bytes).unwrap();

    // Map: name -> whether found in fence.dat, and where used.
    let mut names: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut roots: Vec<(String, PathBuf)> = vec![("retail".into(), install.join("Maps"))];
    if let Some(rsf) = &rsf {
        for sub in ["Maps", "maps"] {
            let dir = rsf.join(sub);
            if dir.is_dir() {
                roots.push(("rsf".into(), dir));
            }
        }
    }
    for (label, root) in &roots {
        for entry in walkdir(root) {
            let path = entry;
            if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("fnc")) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let Ok(file) = fnc::parse(&bytes) else { continue };
            for raw in &file.textures {
                let name = String::from_utf8_lossy(raw.split(|&b| b == 0).next().unwrap_or(&[])).into_owned();
                let stage = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                names.entry(name).or_default().insert(format!("{label}:{stage}"));
            }
        }
    }

    let mut report = String::new();
    let mut found = 0;
    let mut missing = 0;
    for (name, stages) in &names {
        let file = format!("{name}.dds");
        let entry = entries.iter().find(|e| {
            !e.is_dir && e.path.rsplit(['/', '\\']).next().is_some_and(|n| n.eq_ignore_ascii_case(&file))
        });
        let tag = match entry {
            Some(e) => {
                let data = dat::file_data(&bytes, e);
                match data.and_then(|b| {
                    let d = dds::parse(b).ok()?;
                    let level = d.levels().into_iter().next()?;
                    let rgba = rbr_render::upscale::decompress(d.format, level.data, level.width, level.height);
                    rbr_render::upscale::write_png(&tex_out.join(format!("{name}.png")), level.width, level.height, &rgba)
                        .ok()?;
                    Some(format!("{}x{} {:?}", level.width, level.height, d.format))
                }) {
                    Some(info) => {
                        found += 1;
                        info
                    }
                    None => format!("(in dat but not decoded)"),
                }
            }
            None => {
                missing += 1;
                "(missing: stand-in)".to_owned()
            }
        };
        let mut list: Vec<&String> = stages.iter().collect();
        list.sort();
        let preview: Vec<String> = list.iter().take(6).map(|s| s.to_string()).collect();
        report.push_str(&format!(
            "{name:30} {tag:35} {} stages: {}{}\n",
            stages.len(),
            preview.join(", "),
            if stages.len() > 6 { ", ..." } else { "" }
        ));
    }
    report.push_str(&format!("\nTotal {} names: {found} in fence.dat, {missing} stand-in\n", names.len()));
    std::fs::write(out.join("names.txt"), &report).unwrap();
    print!("{report}");
}

fn walkdir(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}

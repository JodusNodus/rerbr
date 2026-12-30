//! An installed RSF car's engine params, read as NGP's car init holds them: `common.lsp` and `r_gravel.lsp` of
//! `$RBR_RSF/rsfdata/cars/<folder>` or its zip, its group from `cars.json` and its year from `cars_data.json`.

use rbr_engine::{Car, Params};
use rbr_formats::lsp::{self, Node};
use rbr_formats::rsf::Install;
use std::path::Path;

fn atoms(nodes: &[Node], out: &mut Vec<String>) {
    for n in nodes {
        match n {
            Node::Atom(a) => out.push(a.clone()),
            Node::Quoted(q) => out.push(q.clone()),
            Node::List(l) => atoms(l, out),
        }
    }
}

/// The installed RSF car folders.
#[allow(dead_code)]
pub fn folders(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root.join("rsfdata").join("cars"))
        .map(|d| d.filter_map(|e| e.ok()).filter(|e| e.path().join("common.lsp").exists()))
        .into_iter()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    v.sort();
    v
}

pub fn params(root: &Path, folder: &str) -> Result<Params, String> {
    let dir = root.join("rsfdata").join("cars").join(folder);
    let pack = rbr_formats::car_pack::Pack::open(&if dir.is_dir() { dir } else { dir.with_extension("zip") })?;
    let mut words = Vec::new();
    for f in ["common.lsp", "r_gravel.lsp"] {
        let text = pack.read(f).map_err(|e| format!("{folder}/{f}: {e}"))?;
        let nodes = lsp::parse(&String::from_utf8_lossy(&text)).map_err(|e| format!("{folder}/{f}: {e}"))?;
        atoms(&nodes, &mut words);
    }
    let get = |key: &str| -> Option<f32> {
        let i = words.iter().position(|w| w == key)?;
        words.get(i + 1)?.parse().ok()
    };
    let need = |key: &str| get(key).ok_or(format!("{folder}: no {key}"));
    let rad = std::f32::consts::PI / 30.0;
    let mut knots: Vec<(f32, f32)> = Vec::new();
    for i in 0..16 {
        let (Some(n), Some(t)) = (get(&format!("Tq_{i:02}_RPM_NGP")), get(&format!("Tq_{i:02}_NGP"))) else { continue };
        if (i == 0 || t > 0.0) && knots.last().is_none_or(|k| n * rad > k.0) {
            knots.push((n * rad, t));
        }
    }
    let install = Install::open(root)?;
    let car = install.find_pack(pack.path());
    Ok(Params {
        torque_knots: knots,
        max_torque: need("MaxTorque_NGP")?,
        rev_limit: need("RPMLimit")? * rad,
        idle_speed: need("IdleRPM_NGP")? * rad,
        brake_coefficient: need("BrakeCoefficient_NGP")? / 100.0,
        turbo: need("EngineType_NGP")? as u32 & 1 == 1,
        cylinder_volume: need("CylinderVolume_NGP")?,
        inlet_area: need("InletPipeArea_NGP")?,
        cable_throttle: None,
        runner_throttle_bore: None,
        electronic_throttle_bore: None,
        torque_cut: need("TorqueCut_NGP")?,
        inertia: need("EngineInertia")? + need("GearBoxInertiaIn")?,
        car: Car {
            folder: folder.to_owned(),
            group: car.and_then(|c| c.group.clone()),
            year: car.and_then(|c| c.year),
            ..Car::default()
        },
    })
}

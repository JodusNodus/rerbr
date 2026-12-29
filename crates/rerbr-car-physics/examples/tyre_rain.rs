//! Separate a road's wetness, standing water and speed on the reference tarmac rig.
//! No arguments prints the curves. With stage .col paths print the distribution
//! of the two water inputs along wheel tracks, independently of the material.
#[allow(dead_code)]
#[path = "../tests/common/rig.rs"]
mod rig;

use rbr_formats::{col, mat, trk};
use rerbr_tyre_model::brush;
use rerbr_water::Setting;
use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

const DEPTHS: [f32; 10] = [0.0, 0.1, 0.2, 0.5, 1.0, 2.0, 4.0, 6.0, 10.0, 20.0];

// These are diagnostic counterfactuals, not fitted constants. In the last
// group, decide what fraction of the dry-to-wet change has happened at
// damp, then join the three points. Water, slip and speed still see real W.
#[derive(Clone, Copy)]
enum Trial {
    Current,
    Uncorrected,
    Longitudinal(f64),
    Adhesion(f64),
    Film(f64),
    Cancel(f64),
    Transition(f64),
    RaiseWet,
}

fn road(name: &str, w: f32, mm: f32, trial: Trial) -> rig::Rig {
    let surface = rig::tarmac(w, mm);
    let mut ty = rerbr_tyre_model::catalogue::by_name(name).unwrap().clone();
    let wet = f64::from(w);
    let level = brush::damp_level(wet);
    // Both axes enter mu_axis linearly and stay above the stiffness knee.
    // Scale a copy of each row to isolate the shared damp correction.
    // Compare the original shared-loss trials on their original basis.
    if matches!(trial, Trial::Uncorrected | Trial::Cancel(_) | Trial::Transition(_)) {
        ty.grip.tarmac_damp_adhesion_gain = 0.0;
    }
    if let Trial::Longitudinal(gain) = trial {
        // Hold lateral adhesion at its catalogue level as we vary only
        // longitudinal adhesion. Both endpoint rows scale linearly.
        let side = ty.grip.tarmac_adhesion_factor(wet);
        ty.grip.tarmac_damp_adhesion_gain = gain;
        let correction = side / ty.grip.tarmac_adhesion_factor(wet);
        ty.grip.tarmac.dry.side *= correction;
        ty.grip.tarmac.wet.side *= correction;
    }
    let rows = &mut ty.grip.tarmac;
    match trial {
        Trial::Current | Trial::Uncorrected | Trial::Longitudinal(_) => {}
        Trial::Adhesion(gain) => ty.grip.tarmac_damp_adhesion_gain = gain,
        Trial::Film(loss) => ty.brush.thin_film_loss = loss,
        Trial::RaiseWet => rows.wet.side *= 1.01,
        Trial::Cancel(share) => {
            let scale = 1.0 + share * (1.0 / level - 1.0);
            rows.dry = rows.dry.times(scale);
            rows.wet = rows.wet.times(scale);
        }
        Trial::Transition(at_damp) if w > 0.0 && w < 1.0 => {
            let q = wet + (at_damp - brush::DAMP_W) * brush::damp_weight(wet);
            let target = rows.dry.towards(rows.wet, q);
            // Undo the material normalisation on this reference family only.
            let [dry, rain] = rerbr_tyre_model::grip::Ground::Tarmac.reference();
            let scale = f64::from(surface.friction[0]) * level;
            rows.dry = target.times(dry.friction / scale);
            rows.wet = target.times(rain.friction / scale);
        }
        Trial::Transition(_) => {}
    }
    let mut r = rig::fitted(&ty, 37, None, None);
    r.x.surface = surface;
    r
}

fn curves(name: &str, kmh: u32) {
    use Trial::*;
    for step in 0..=20 {
        let w = step as f32 / 20.0;
        for &mm in &DEPTHS {
            for (label, trial) in [
                ("current", Current),
                ("uncorrected", Uncorrected),
                ("lateral", Longitudinal(0.0)),
                ("x4", Longitudinal(0.04)),
                ("x6", Longitudinal(0.06)),
                ("x8", Longitudinal(0.08)),
                ("x10", Longitudinal(0.10)),
                ("both2", Adhesion(0.02)),
                ("both4", Adhesion(0.04)),
                ("both6", Adhesion(0.06)),
                ("film", Film(if name == "rally-tarmac-wet" { 0.0007 } else { 0.006 })),
                ("half", Cancel(0.5)),
                ("off", Cancel(1.0)),
                ("wet+1", RaiseWet),
                ("q60", Transition(0.6)),
                ("q70", Transition(0.7)),
                ("q80", Transition(0.8)),
                ("q90", Transition(0.9)),
                ("q100", Transition(1.0)),
            ] {
                if matches!(trial, RaiseWet) && name != "rally-tarmac-wet" {
                    continue;
                }
                if matches!(trial, Adhesion(_)) && name != "rally-tarmac-dry" {
                    continue;
                }
                if matches!(trial, Film(_)) {
                    if !name.starts_with("rally-") || !matches!(kmh, 69 | 98 | 138) {
                        continue;
                    }
                } else if mm != 0.0 && !matches!(trial, Current | RaiseWet | Uncorrected | Longitudinal(0.0)) {
                    continue;
                }
                if matches!(trial, Longitudinal(_)) && !name.ends_with("-wet") {
                    continue;
                }
                if matches!(kmh, 100 | 120) && mm != 0.0 {
                    continue;
                }
                let r = road(name, w, mm, trial).kmh(kmh as f32);
                for load in [2000, 4000, 6000] {
                    if load != 4000 && (mm != 0.0 || kmh != 69) {
                        continue;
                    }
                    let r = r.clone().load(load as f32);
                    println!(
                        "{name},{kmh},{load},{w},{mm},{label},{:.7},{:.7},{:.7},{:.7},{:.7}",
                        r.side(),
                        r.brake(),
                        r.locked(),
                        r.at(30.0, 0.0)[0],
                        r.at(6.0, -0.1)[0]
                    );
                }
            }
        }
    }
}

fn distribution(path: &Path) -> Result<(), Box<dyn Error>> {
    let col = col::parse(&std::fs::read(path)?).map_err(|e| format!("{e:?}"))?;
    let mat = mat::parse(&std::fs::read(path.with_extension("mat"))?).map_err(|e| format!("{e:?}"))?;
    let trk = trk::parse(&std::fs::read(path.with_extension("trk"))?).map_err(|e| format!("{e:?}"))?;
    let line = rerbr_water::driveline(&trk);
    for weather in ["damp", "wet"] {
        let map = rerbr_water::build(&col, &mat, Some(&trk), Setting::of_mat_words("normal", weather).unwrap());
        let mut bins = BTreeMap::new();
        // Equal lengths along the line carry equal weight, even where points are dense.
        for pair in line.windows(2) {
            let [x, y, z] = pair[0];
            let [dx, dy, dz] = std::array::from_fn(|i| pair[1][i] - pair[0][i]);
            let len = dx.hypot(dy);
            if len == 0.0 {
                continue;
            }
            let n = (len / 0.5).ceil() as usize;
            for k in 0..n {
                let t = (k as f32 + 0.5) / n as f32;
                for side in [-0.8, 0.8] {
                    let Some(w) = map.sample(x + t * dx - side * dy / len, y + t * dy + side * dx / len, z + t * dz)
                    else {
                        continue;
                    };
                    let wet = (w.wetness * 20.0).round() as u32;
                    let mm = w.depth * 1000.0;
                    let depth = DEPTHS.windows(2).position(|p| mm < (p[0] + p[1]) * 0.5).unwrap_or(DEPTHS.len() - 1);
                    *bins.entry((wet, depth)).or_insert(0.0_f64) += f64::from(len) / n as f64;
                }
            }
        }
        if bins.is_empty() {
            return Err(format!("no wet road samples for {}", path.display()).into());
        }
        for ((wet, depth), metres) in bins {
            println!(
                "{},{weather},{},{},{metres:.4}",
                path.file_stem().unwrap().to_string_lossy(),
                wet as f32 / 20.0,
                DEPTHS[depth]
            );
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let paths: Vec<_> = std::env::args().skip(1).collect();
    if paths.is_empty() {
        println!("tyre,kmh,load_n,wetness,extra_mm,trial,side,brake,locked,side_30,side_6_braking_10pct");
        std::thread::scope(|s| {
            for name in ["rally-tarmac-dry", "rally-tarmac-wet", "classic-tarmac", "classic-wet"] {
                for kmh in [49, 50, 60, 69, 98, 100, 120, 138] {
                    s.spawn(move || curves(name, kmh));
                }
            }
        });
    } else {
        println!("stage,weather,wetness,extra_mm,wheel_path_m");
        for path in paths {
            distribution(Path::new(&path))?
        }
    }
    Ok(())
}

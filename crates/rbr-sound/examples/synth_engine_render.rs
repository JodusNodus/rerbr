//! Offline render of the synthesised-engine prototype (`rbr_sound::synth_engine`) to a WAV, for the phase 4a
//! step-1 comparison: the same rpm/load trace through the synth and through the car's FMOD bank
//! (`rbr-sound --solo fmod --log`).
//!
//! ```sh
//! cargo run --release -p rbr-sound --example synth_engine_render -- --pack Ford_Fiesta_Rally2_ngp7 --out /tmp/engine-synth/fiesta-synth.wav
//! cargo run --release -p rbr-sound --example synth_engine_render -- --pack Ford_Fiesta_Rally2_ngp7 --trace /tmp/engine-synth/fiesta-trace.csv --out /tmp/engine-synth/fiesta-synth.wav
//! ```
//!
//! Needs `RBR_RSF` (the car files and the `rsfdata/cache/cars.json` metadata). The WAV holds no game assets:
//! every sample is synthesised from the params below. The cylinder counts mirror `rbr_engine::class::FACTS`
//! (the only per-folder engine facts the tree has); a folder missing there reads 4.

use std::path::PathBuf;

use rbr_formats::lsp::{self, Node};
use rbr_sound::synth_engine::{EngineParams, SynthEngine, RATE};

/// Step rate of a `--log` trace, Hz (7 ms steps).
const TRACE_HZ: f64 = 1.0 / 0.007;

/// Folders whose cylinder count the tree knows (`rbr_engine::class::FACTS`); everywhere else reads 4.
fn cylinders(folder: &str) -> u32 {
    let key = folder.strip_suffix("_ngp6").or_else(|| folder.strip_suffix("_ngp7")).unwrap_or(folder);
    match key {
        "Audi_quattro_A2_GrpB" => 5,
        "Porsche_911_SC_3.0_Grp4" | "Porsche_911_SC_RS_GrpB" => 6,
        "Ford_Fiesta_Rally3"
        | "Ford_Fiesta_Rally3_Evo"
        | "Ford_Fiesta_Rally4"
        | "Peugeot_208_Rally4"
        | "Toyota_GR_Yaris_Rally2" => 3,
        _ => 4,
    }
}

/// The number after the atom `key` in `items` or any sublist, the first found.
fn deep_value(items: &[Node], key: &str) -> Option<f32> {
    items
        .windows(2)
        .find_map(|w| match w {
            [Node::Atom(k), Node::Atom(v)] if k == key => v.parse().ok(),
            _ => None,
        })
        .or_else(|| {
            items.iter().find_map(|n| match n {
                Node::List(sub) => deep_value(sub, key),
                _ => None,
            })
        })
}

fn read_lsp(path: &std::path::Path) -> Result<Vec<Node>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    lsp::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn params_of(rsf: &std::path::Path, pack: &str) -> Result<(String, EngineParams, Option<String>), String> {
    let dir = rsf.join("rsfdata/cars").join(pack);
    let common = read_lsp(&dir.join("common.lsp"))?;
    let mut idle = 0.0f32;
    for surface in ["r_tarmac.lsp", "r_gravel.lsp", "r_snow.lsp"] {
        if let Ok(lsp) = read_lsp(&dir.join(surface)) {
            if let Some(v) = deep_value(&lsp, "IdleRPM_NGP") {
                idle = idle.max(v);
            }
        }
    }
    // The torque table's peak-torque rpm, for the report (not an input: the load response is the tilt).
    let mut peak = (0.0f32, 0.0f32);
    for k in 0..16 {
        if let (Some(rpm), Some(shape)) =
            (deep_value(&common, &format!("Tq_{k:02}_RPM_NGP")), deep_value(&common, &format!("Tq_{k:02}_NGP")))
        {
            if shape > peak.0 {
                peak = (shape, rpm);
            }
        }
    }
    let engine_type = deep_value(&common, "EngineType_NGP").unwrap_or(10.0) as u32;
    let params = EngineParams {
        cylinders: cylinders(pack),
        idle_rpm: if idle > 0.0 { idle } else { 1000.0 },
        max_rpm: deep_value(&common, "RPMLimit").unwrap_or(7500.0),
        turbo: engine_type & 1 == 1,
        displacement_l: 4.0 * deep_value(&common, "CylinderVolume_NGP").unwrap_or(0.0005) * 1000.0,
    };
    // The display name and the FMOD bank name from the RSF metadata cache (plain string search: no new
    // dependency for one lookup in an offline example).
    let cache = std::fs::read_to_string(rsf.join("rsfdata/cache/cars.json")).map_err(|e| format!("cars.json: {e}"))?;
    let (mut name, mut audio) = (pack.to_owned(), None);
    let found = cache.find(&format!("\"path\": \"{pack}\"")).or_else(|| cache.find(&format!("\"path\":\"{pack}\"")));
    if let Some(at) = found {
        // `cars.json` orders keys id, name, path, ..., audio: the name sits before the match, the bank after.
        let before = &cache[at.saturating_sub(400)..at];
        let entry = &cache[at..cache.len().min(at + 600)];
        let field = |key: &str| {
            entry.find(&format!("\"{key}\"")).and_then(|i| {
                let rest = entry[i + key.len() + 2..].trim_start_matches([' ', ':']);
                rest.strip_prefix('"').and_then(|rest| rest.find('"').map(|j| rest[..j].to_owned()))
            })
        };
        let name_of = |key: &str| {
            before.rfind(&format!("\"{key}\"")).and_then(|i| {
                let rest = before[i + key.len() + 2..].trim_start_matches([' ', ':']);
                rest.strip_prefix('"').and_then(|rest| rest.find('"').map(|j| rest[..j].to_owned()))
            })
        };
        if let Some(n) = name_of("name") {
            name = n;
        }
        audio = field("audio").filter(|a| !a.is_empty());
    }
    eprintln!("synth_engine_render: {name} ({pack}), peak torque shape at {peak:?} rpm");
    Ok((name, params, audio))
}

/// A recorded `--log` trace: (rpm, throttle) per step. `throttle` is the second-to-last column (SND1's
/// throttle word), `rpm` the second.
fn read_trace(path: &std::path::Path) -> Result<Vec<(f32, f32)>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut trace = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if i == 0 {
            continue;
        }
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() < 3 {
            continue;
        }
        let rpm: f32 = cols[1].parse().map_err(|e| format!("{} line {}: {e}", path.display(), i + 1))?;
        let throttle: f32 =
            cols[cols.len() - 2].parse().map_err(|e| format!("{} line {}: {e}", path.display(), i + 1))?;
        trace.push((rpm, throttle.clamp(0.0, 1.0)));
    }
    trace.is_empty().then(|| "empty trace".to_owned()).map_or(Ok(trace), Err)
}

/// A synthetic 40 s sweep: idle, ramp to the limit, hold, lift, idle, three blips.
fn sweep(params: EngineParams) -> Vec<(f32, f32)> {
    let at = |s: f64| (s * TRACE_HZ) as usize;
    let total = at(40.0);
    let mut trace = Vec::with_capacity(total);
    for i in 0..total {
        let s = i as f64 / TRACE_HZ;
        let (rpm, load) = if s < 5.0 {
            (params.idle_rpm, 0.05)
        } else if s < 20.0 {
            let k = ((s - 5.0) / 15.0) as f32;
            (params.idle_rpm + k * (params.max_rpm - params.idle_rpm), 0.9)
        } else if s < 23.0 {
            (params.max_rpm, 1.0)
        } else if s < 31.0 {
            let k = ((s - 23.0) / 8.0) as f32;
            (params.max_rpm - k * (params.max_rpm - params.idle_rpm), 0.0)
        } else if s < 35.0 {
            (params.idle_rpm, 0.05)
        } else {
            // Three 0.5 s blips a second apart.
            let k = (s - 35.0) % 1.5;
            if k < 0.5 {
                (params.idle_rpm + 0.7 * (params.max_rpm - params.idle_rpm), 1.0)
            } else {
                (params.idle_rpm, 0.05)
            }
        };
        trace.push((rpm, load));
    }
    trace
}

fn main() {
    if let Err(e) = run() {
        eprintln!("synth_engine_render: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (mut pack, mut out, mut trace) = (None, None, None);
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--pack" => pack = Some(it.next().ok_or("--pack needs a value")?),
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a value")?)),
            "--trace" => trace = Some(PathBuf::from(it.next().ok_or("--trace needs a value")?)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let (pack, out) = (pack.ok_or("--pack is required")?, out.ok_or("--out is required")?);
    let rsf = std::env::var_os("RBR_RSF").map(PathBuf::from).ok_or("RBR_RSF is not set")?;
    let (name, params, audio) = params_of(&rsf, &pack)?;
    eprintln!(
        "synth_engine_render: cylinders={} idle={} max={} turbo={} disp={:.2}l bank={}",
        params.cylinders,
        params.idle_rpm,
        params.max_rpm,
        params.turbo,
        params.displacement_l,
        audio.as_deref().unwrap_or("(none)")
    );
    let trace = match &trace {
        Some(path) => read_trace(path)?,
        None => sweep(params),
    };
    // The boost the live mixer will read from SND1 p[3]; here a first-order spool estimate from the throttle.
    let mut engine = SynthEngine::new(params, RATE, 7);
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(&out, spec).map_err(|e| e.to_string())?;
    let mut spool = 0.0f32;
    let k_spool = 1.0 - (-1.0 / (TRACE_HZ * 0.4) as f32).exp();
    let mut block = Vec::new();
    let started = std::time::Instant::now();
    let mut peak = 0.0f32;
    let mut sum = 0.0f64;
    let mut n = 0u64;
    for (step, &(rpm, load)) in trace.iter().enumerate() {
        spool += (load * (rpm / params.max_rpm).clamp(0.0, 1.0) - spool) * k_spool;
        let boost = if params.turbo { 1.0 + 1.2 * spool } else { 1.0 };
        // The binary's block edges: each step ends at its rounded sample, so the blocks keep to the drive's time.
        let want = ((step + 1) as f64 * f64::from(RATE) / TRACE_HZ).round() as usize - n as usize;
        block.resize(want, 0.0);
        engine.render(rpm, load, boost, &mut block);
        for &s in &block {
            peak = peak.max(s.abs());
            sum += f64::from(s * s);
            n += 1;
            wav.write_sample((s * 32767.0) as i16).map_err(|e| e.to_string())?;
            wav.write_sample((s * 32767.0) as i16).map_err(|e| e.to_string())?;
        }
    }
    wav.finalize().map_err(|e| e.to_string())?;
    eprintln!(
        "synth_engine_render: {name}: {} steps, {:.1}s, rms {:.3}, peak {:.3}, {:?} ({:.1}us per 7ms step)",
        trace.len(),
        n as f64 / f64::from(RATE),
        (sum / n as f64).sqrt(),
        peak,
        started.elapsed(),
        started.elapsed().as_micros() as f64 / trace.len() as f64
    );
    Ok(())
}

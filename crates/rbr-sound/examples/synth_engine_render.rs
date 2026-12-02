//! Offline render of the default engine bank (`rbr_sound::synth_engine`) to a WAV, for the bank comparison:
//! the same rpm/load trace through the loop bank and through the car's FMOD bank (`rbr-sound --solo fmod --log`).
//!
//! ```sh
//! cargo run --release -p rbr-sound --example synth_engine_render -- --pack Ford_Fiesta_Rally2_ngp7 --out /tmp/engine-banks/fiesta-bank.wav
//! cargo run --release -p rbr-sound --example synth_engine_render -- --pack Ford_Fiesta_Rally2_ngp7 --trace /tmp/engine-banks/fiesta-trace.csv --out /tmp/engine-banks/fiesta-bank.wav
//! ```
//!
//! Needs `RBR_RSF` (the car files). The WAV holds no game assets: the loops are rendered offline by MIT software
//! from our configs (`scripts/engine-banks/`), picked by the car's own data (`EngineParams::for_pack`).

use std::path::PathBuf;

use rbr_formats::car_pack::Pack;
use rbr_sound::synth_engine::{EngineParams, SynthEngine, RATE};

/// Step rate of a `--log` trace, Hz (7 ms steps).
const TRACE_HZ: f64 = 1.0 / 0.007;

fn params_of(rsf: &std::path::Path, name: &str) -> Result<EngineParams, String> {
    let dir = rsf.join("rsfdata/cars").join(name);
    let pack = Pack::open(&dir).or_else(|_| Pack::open(&dir.with_extension("zip")))?;
    EngineParams::for_pack(&pack, name, None, None)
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
    let params = params_of(&rsf, &pack)?;
    eprintln!("synth_engine_render: {pack}: {params:?}");
    let trace = match &trace {
        Some(path) => read_trace(path)?,
        None => sweep(params),
    };
    // The boost the live mixer passes on (the loops carry no turbo; the retail turbo voice plays).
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
        "synth_engine_render: {pack}: {} steps, {:.1}s, rms {:.3}, peak {:.3}, {:?} ({:.1}us per 7ms step)",
        trace.len(),
        n as f64 / f64::from(RATE),
        (sum / n as f64).sqrt(),
        peak,
        started.elapsed(),
        started.elapsed().as_micros() as f64 / trace.len() as f64
    );
    Ok(())
}

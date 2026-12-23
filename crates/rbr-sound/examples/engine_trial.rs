//! Renders engine sounds over one drive through the game's mixer, level-matched, to choose between them by ear:
//! `engine_trial OUT_DIR TRACE.csv NAME=SOURCE...`, writing `OUT_DIR/NAME-{inside,outside}.wav`.
//!
//! `TRACE.csv` has `t,rpm,throttle` rows (`scripts/engine-banks/trial/trace.py`). A SOURCE is `default` (the default
//! four-cylinder bank), an FMOD `.bank`, or a folder of `{ext,int}_{on,off}_RPM.wav` loops
//! (`scripts/engine-banks/trial/build.py`), laid out as a bank crossfaded over the rpm and the throttle.

use std::f32::consts::FRAC_PI_2;
use std::path::Path;

use rbr_formats::data::Data;
use rbr_formats::fmod;
use rbr_recording::sound::Inputs;
use rbr_sound::data::CarBank;
use rbr_sound::default_bank::{self, EngineParams};
use rbr_sound::fmod::FmodCar;
use rbr_sound::mixer::Mixer;
use rbr_sound::{Models, Scene, Sky};

const RATE: u32 = 44100;

/// Points of a curve rising (or falling) with equal power over `lo..=hi`.
fn ramp(lo: f32, hi: f32, rising: bool) -> Vec<[f32; 2]> {
    (0..=10)
        .map(|k| k as f32 / 10.0)
        .map(|t| [lo + (hi - lo) * t, ((if rising { t } else { 1.0 - t }) * FRAC_PI_2).sin()])
        .collect()
}

/// The folder's loops as a bank: a layer per loop, on two events.
fn loop_bank(dir: &Path) -> Result<fmod::Bank, String> {
    let mut found: Vec<(String, bool, f32, std::path::PathBuf)> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| {
            let path = e.ok()?.path();
            let stem = path.file_name()?.to_str()?.strip_suffix(".wav")?.to_owned();
            let mut parts = stem.split('_');
            let (view, load, rpm) = (parts.next()?.to_owned(), parts.next()?, parts.next()?.parse().ok()?);
            Some((view, load == "on", rpm, path))
        })
        .collect();
    found.sort_by(|a, b| a.2.total_cmp(&b.2));
    let (mut bytes, mut samples, mut events) = (Vec::new(), Vec::new(), Vec::new());
    for view in ["ext", "int"] {
        let mut layers = Vec::new();
        for on in [true, false] {
            let set: Vec<_> = found.iter().filter(|f| f.0 == view && f.1 == on).collect();
            for (i, (_, _, rpm, path)) in set.iter().enumerate() {
                let mut wav = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let start = bytes.len();
                for s in wav.samples::<i16>() {
                    bytes.extend_from_slice(&s.map_err(|e| e.to_string())?.to_le_bytes());
                }
                samples.push(fmod::Sample {
                    name: path.display().to_string(),
                    rate: RATE,
                    channels: 1,
                    frames: ((bytes.len() - start) / 2) as u32,
                    vorbis_crc: None,
                    codec: fmod::PCM16,
                    data: start..bytes.len(),
                });
                let lo = if i == 0 { 0.0 } else { set[i - 1].2 };
                let hi = set.get(i + 1).map_or(25_000.0, |n| n.2);
                let mut points = if i == 0 { vec![[0.0, 1.0]] } else { ramp(lo, *rpm, true) };
                if i + 1 < set.len() {
                    points.extend(ramp(*rpm, hi, false).into_iter().skip(1));
                }
                let gain = |param, points| fmod::Automation { param, property: fmod::Property::Gain, points };
                layers.push(fmod::Layer {
                    samples: vec![samples.len() - 1],
                    regions: vec![fmod::Region { param: 0, start: lo, end: hi }],
                    auto_pitch: Some(fmod::AutoPitch { param: 0, reference: *rpm, min: 0.0 }),
                    volume_db: 0.0,
                    semitones: 0.0,
                    loop_count: -1,
                    probability: 100.0,
                    // On load is all there by half the pedal, as an engine's draw is.
                    automations: vec![gain(0, points), gain(1, ramp(0.02, 0.55, on))],
                    bus: Some(0),
                });
            }
        }
        if layers.is_empty() {
            return Err(format!("{}: no {view} loops", dir.display()));
        }
        events.push(fmod::Event { name: format!("event:/engine_{view}"), layers, fluctuation_length: None });
    }
    let bus = fmod::Bus {
        name: "bus:/".into(),
        parent: None,
        volume_db: 0.0,
        automations: Vec::new(),
        pre: Vec::new(),
        post: Vec::new(),
    };
    let param = |name: &str, max| fmod::Param { name: name.into(), min: 0.0, max };
    Ok(fmod::Bank {
        bytes,
        samples,
        params: vec![param("rpms", 25_000.0), param("throttle", 1.0)],
        events,
        buses: vec![bus],
    })
}

fn car(source: &str) -> Result<FmodCar, String> {
    let path = Path::new(source);
    if source == "default" {
        let i4 = EngineParams { cylinders: 4, boxer: false, idle_rpm: 1100.0, max_rpm: 8000.0, turbo: false };
        FmodCar::new(&default_bank::bank(&i4))
    } else if path.is_dir() {
        FmodCar::new(&loop_bank(path)?)
    } else {
        FmodCar::load(path)
    }
}

fn render(bank: &CarBank, car: FmodCar, inside: bool, trace: &[[f32; 3]], out: &Path) -> Result<(), String> {
    let mut models = Models::new(bank, Sky::default(), Vec::new());
    models.codriver.muted = true;
    let mut mixer = Mixer::new(bank, RATE, 1.0);
    mixer.set_fmod(car.loop_waves(), car.waves.clone(), &car.buses);
    models.fmod = Some(car);
    let scene =
        if inside { Scene::default() } else { Scene { listener: [-6.0, 0.0, 2.0], inside: false, ..Scene::default() } };
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(out, spec).map_err(|e| format!("{}: {e}", out.display()))?;
    let step = f64::from(rbr_recording::STEP_SECONDS);
    let at = |k: usize| (k as f64 * step * f64::from(RATE)).round() as usize;
    let mut block = Vec::new();
    let mut row = 0;
    for k in 0..(f64::from(trace.last().ok_or("an empty trace")?[0]) / step) as usize {
        while row + 1 < trace.len() && f64::from(trace[row + 1][0]) <= k as f64 * step {
            row += 1;
        }
        let [_, rpm, throttle] = trace[row];
        let mut inputs = Inputs::default();
        inputs.sound.battery = 12.0;
        inputs.sound.engine[0] = (rpm / 9.549_296).to_bits();
        inputs.sound.engine[1] = throttle.to_bits();
        inputs.sound.engine[8..12].fill(1.0f32.to_bits());
        mixer.apply(&models.step(&inputs, &scene));
        block.resize(at(k + 1) - at(k), [0.0f32; 2]);
        mixer.render(&mut block);
        for &s in block.iter().flatten() {
            wav.write_sample((s * 32767.0).clamp(-32768.0, 32767.0) as i16).map_err(|e| e.to_string())?;
        }
    }
    wav.finalize().map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, trace, sources @ ..] = args.as_slice() else {
        return Err("usage: engine_trial OUT_DIR TRACE.csv NAME=SOURCE...".into());
    };
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let trace: Vec<[f32; 3]> = std::fs::read_to_string(trace)
        .map_err(|e| format!("{trace}: {e}"))?
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut v = l.split(',').map(|s| s.parse().ok());
            Some([v.next()??, v.next()??, v.next()??])
        })
        .collect();
    let data = Data::from_env().ok_or("RBR_DATA is not set")?;
    let bank = CarBank::load_with(&data, 6, true)?;
    std::thread::scope(|scope| {
        let runs: Vec<_> = sources
            .iter()
            .flat_map(|s| [(s, true), (s, false)])
            .map(|(s, inside)| {
                let (bank, trace) = (&bank, &trace);
                scope.spawn(move || {
                    let (name, source) = s.split_once('=').ok_or(format!("{s}: not NAME=SOURCE"))?;
                    let view = if inside { "inside" } else { "outside" };
                    let file = Path::new(out).join(format!("{name}-{view}.wav"));
                    render(bank, car(source)?, inside, trace, &file).map_err(|e| format!("{name}: {e}"))
                })
            })
            .collect();
        runs.into_iter().try_for_each(|r| r.join().map_err(|_| "a render panicked".to_owned())?)
    })
}

//! Renders engine sounds over one drive through the game's mixer, level-matched, to choose between them by ear:
//! `engine_loops OUT_DIR TRACE.csv NAME=SOURCE...`, writing `OUT_DIR/NAME-{inside,outside}.wav`.
//!
//! `TRACE.csv` has `t,rpm,throttle` rows (`scripts/engine-loops/trace.py`). A SOURCE is `default` (the default
//! four-cylinder bank), an FMOD `.bank`, or a car's `Engine/` folder (`rbr_sound::loop_bank`).

use std::path::Path;

use rbr_formats::data::Data;
use rbr_recording::sound::Inputs;
use rbr_sound::data::CarBank;
use rbr_sound::default_bank::{self, EngineParams};
use rbr_sound::fmod::FmodCar;
use rbr_sound::mixer::Mixer;
use rbr_sound::{Models, Scene, Sky};

const RATE: u32 = 44100;

fn car(source: &str) -> Result<FmodCar, String> {
    let path = Path::new(source);
    if source == "default" {
        let i4 = EngineParams { cylinders: 4, boxer: false, idle_rpm: 1100.0, max_rpm: 8000.0, turbo: false };
        FmodCar::new(&default_bank::bank(&i4))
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
        return Err("usage: engine_loops OUT_DIR TRACE.csv NAME=SOURCE...".into());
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

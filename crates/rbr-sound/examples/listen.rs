//! Dumps the 1.02 install's sounds and ours side by side, for the listening page (`scripts/sound-listen.sh`):
//! `listen OUT_DIR [CAR]`. Reads `RBR_DATA` (a Root with `audio.dat`) and `RBR_PATCH`.
//!
//! - `OUT/retail/ID-K.wav` and `OUT/ours/ID-K.wav`: each voice's samples, 1.02's own (`CarBank::install_only`) and
//!   ours (`CarBank::load_with` with our set), car `CAR`, default 6, mono 16-bit at their own rate. A voice the install has no sound
//!   for (`audio.dat` gives the same wave as ours) is dumped under `ours` only.
//! - `OUT/engine/NAME-VIEW-SCENE.wav`: the engine at 44.1 kHz, stereo: the install's `.eng` voice, and each of the
//!   default engine banks ours plays for a car without a bank of its own, over the same rpm and throttle, heard
//!   `inside` the car and `outside` (6 m behind and 2 m up).
//! - `OUT/manifest.tsv`: `group id title side index file`, one row per file, in listening order.

use std::io::Write as _;
use std::path::Path;

use rbr_formats::data::Data;
use rbr_recording::sound::Inputs;
use rbr_sound::data::{CarBank, Wave};
use rbr_sound::default_bank::{self, EngineParams};
use rbr_sound::fmod::FmodCar;
use rbr_sound::mixer::Mixer;
use rbr_sound::{Models, Scene, Sky};

const RATE: u32 = 44100;

/// One voice: its samples in the install and in our set (`retail` empty: the install has none).
struct Voice {
    group: &'static str,
    id: String,
    title: String,
    retail: Vec<Wave>,
    ours: Vec<Wave>,
}

/// Every voice the two banks hold, grouped as the page lists them.
fn voices(retail: &CarBank, ours: &CarBank) -> Vec<Voice> {
    let mut out = Vec::new();
    let mut add = |group, id: &str, title: &str, r: &[Wave], o: &[Wave]| {
        let retail = if r == o { Vec::new() } else { r.to_vec() };
        out.push(Voice { group, id: id.to_owned(), title: title.to_owned(), retail, ours: o.to_vec() });
    };
    let one = std::slice::from_ref;
    let glass = |bank: &CarBank| -> Vec<Wave> {
        let g = &bank.glass;
        one(&g.motor).iter().chain(&g.wet).chain(&g.dry).cloned().collect()
    };

    add("Drivetrain", "transmission", "Transmission whine", one(&retail.transmission), one(&ours.transmission));
    add("Drivetrain", "turbo", "Turbo whistle", one(&retail.turbo), one(&ours.turbo));
    add("Drivetrain", "blow_off", "Blow-off valve", one(&retail.blow_off), one(&ours.blow_off));
    add("Drivetrain", "gear", "Gear changes", &retail.gear_changes, &ours.gear_changes);
    add("Drivetrain", "driveshaft", "Driveshaft clunks", &retail.drive_shafts, &ours.drive_shafts);
    add("Drivetrain", "dogring", "Dog rings", &retail.dog_rings, &ours.dog_rings);

    add("Exhaust and engine", "epop", "Misfire pops (CAR::EXHAUST)", &retail.exhaust_pops, &ours.exhaust_pops);
    add("Exhaust and engine", "pop", "Pop runs (EXHAUSTNEW)", &retail.pops, &ours.pops);
    add("Exhaust and engine", "bang", "Bangs", &retail.bangs, &ours.bangs);
    add("Exhaust and engine", "fire", "Engine fire", one(&retail.fire), one(&ours.fire));
    add("Exhaust and engine", "ignition", "Ignition", one(&retail.ignition), one(&ours.ignition));
    add("Exhaust and engine", "cooler", "Broken cooler", one(&retail.cooler), one(&ours.cooler));

    for (id, title, m, skid) in [
        ("roll_gravel", "Gravel, rolling", 0, 0),
        ("skid_gravel", "Gravel, skidding", 0, 1),
        ("roll_tarmac", "Tarmac, rolling", 1, 0),
        ("skid_tarmac", "Tarmac, skidding", 1, 1),
        ("roll_snow", "Snow, rolling", 2, 0),
        ("skid_snow", "Snow, skidding", 2, 1),
    ] {
        add("Tyres and ground", id, title, one(&retail.surfaces[m][skid]), one(&ours.surfaces[m][skid]));
    }
    add("Tyres and ground", "rumble", "Underbody rumble", one(&retail.rumble), one(&ours.rumble));
    add("Tyres and ground", "wetness", "Wetness swish", one(&retail.wetness), one(&ours.wetness));
    add("Tyres and ground", "offroad", "Off-road rattles", &retail.offroad, &ours.offroad);
    add("Tyres and ground", "grus", "Gravel hits (outside)", &retail.grus, &ours.grus);
    add("Tyres and ground", "grus_inside", "Gravel hits (in the car)", &retail.grus_inside, &ours.grus_inside);
    add("Tyres and ground", "splash", "Puddle splashes", &retail.splashes, &ours.splashes);
    add("Tyres and ground", "wet_road", "Wet road", one(&retail.wet_road), one(&ours.wet_road));
    add("Tyres and ground", "grass", "Grass", one(&retail.grass), one(&ours.grass));
    add("Tyres and ground", "brush", "Brush", one(&retail.brush), one(&ours.brush));
    add("Tyres and ground", "branch", "Branch hits", &retail.branches, &ours.branches);

    add("Body and impacts", "squeak", "Suspension squeaks", &retail.squeaks, &ours.squeaks);
    add("Body and impacts", "knock", "Bump-stop knocks", &retail.bottomings, &ours.bottomings);
    add("Body and impacts", "ranged", "Ranged impacts (crashes)", &retail.ranged, &ours.ranged);
    add("Body and impacts", "scrape", "Body scrape", one(&retail.scrape), one(&ours.scrape));
    add("Body and impacts", "scream", "Driver's grunts", &retail.screams, &ours.screams);

    add("Windscreen", "wipers", "Wipers (retail: motor, up, down)", &retail.wiper, &glass(ours));
    add("Windscreen", "splat", "Water splats", &retail.glass.splats, &ours.glass.splats);
    add("Windscreen", "rain", "Rain inside (light, heavy)", &retail.glass.rain, &ours.glass.rain);

    add("World", "wind", "Wind", one(&retail.wind), one(&ours.wind));
    add("World", "bird", "Birds", &retail.birds, &ours.birds);
    add("World", "siren", "Siren", one(&retail.siren), one(&ours.siren));
    add("World", "helicopter", "Rescue helicopter", one(&retail.helicopter), one(&ours.helicopter));
    add("World", "bird_hit", "Bird hit", one(&retail.bird_hit), one(&ours.bird_hit));
    add("World", "go", "Start beep", one(&retail.go), one(&ours.go));

    add("Co-driver", "countdown", "Countdown, one to three", &retail.codriver.numbers, &ours.codriver.numbers);
    add("Co-driver", "damage", "Damage calls", &retail.codriver.damage[1..], &ours.codriver.damage[1..]);

    for (extra, wave) in &ours.extras {
        let def = extra.def();
        let title = format!("{extra:?} ({})", if def.looped { "loop" } else { "one-shot" });
        let id = def.file.trim_end_matches(".wav").to_owned();
        let group = "Extras (ours, 1.02 has none)";
        out.push(Voice { group, id, title, retail: Vec::new(), ours: vec![wave.clone()] });
    }
    out
}

fn write_wave(path: &Path, wave: &Wave) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: wave.rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(path, spec).map_err(|e| format!("{}: {e}", path.display()))?;
    for &s in &wave.samples {
        wav.write_sample(s.round().clamp(-32768.0, 32767.0) as i16).map_err(|e| e.to_string())?;
    }
    wav.finalize().map_err(|e| e.to_string())
}

/// The engine's rpm and throttle at second `t` of a scene.
type Run = fn(f32) -> (f32, f32);

/// Idle to 8000 rpm and back at full throttle, 7 s each way.
fn sweep(t: f32) -> (f32, f32) {
    (1000.0 + 7000.0 * (1.0 - (t / 7.0 - 1.0).abs()), 1.0)
}

/// A lift: 7000 rpm on the throttle for 2 s, then off it and down to 1500 over 4 s.
fn lift(t: f32) -> (f32, f32) {
    if t < 2.0 {
        (7000.0, 1.0)
    } else {
        ((7000.0 - (t - 2.0) * 1375.0).max(1500.0), 0.0)
    }
}

/// Renders the engine of `bank` (with `fmod` in place of its 1.02 voice, or none) over `run` for `seconds`.
fn render_engine(
    bank: &CarBank,
    fmod: Option<FmodCar>,
    inside: bool,
    run: Run,
    seconds: f32,
    out: &Path,
) -> Result<(), String> {
    let mut models = Models::new(bank, Sky::default(), Vec::new());
    models.codriver.muted = true;
    let mut mixer = Mixer::new(bank, RATE, 1.0);
    if let Some(car) = fmod {
        mixer.set_fmod(car.loop_waves(), car.waves.clone(), &car.buses);
        models.fmod = Some(car);
    }
    let scene =
        if inside { Scene::default() } else { Scene { listener: [-6.0, 0.0, 2.0], inside: false, ..Scene::default() } };
    let spec =
        hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(out, spec).map_err(|e| format!("{}: {e}", out.display()))?;
    let step = f64::from(rbr_recording::STEP_SECONDS);
    let at = |k: usize| (k as f64 * step * f64::from(RATE)).round() as usize;
    let mut block = Vec::new();
    for k in 0..(f64::from(seconds) / step) as usize {
        let (rpm, throttle) = run(k as f32 * step as f32);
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
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().ok_or("usage: listen OUT_DIR [CAR]")?);
    let car: u32 = args.next().map_or(Ok(6), |s| s.parse()).map_err(|e| format!("CAR: {e}"))?;
    let data = Data::from_env().ok_or("RBR_DATA is not set")?;
    if data.audio_dat().is_none() {
        return Err("RBR_DATA has no Root/audio.dat: nothing to compare".into());
    }
    let retail = CarBank::install_only(&data, car)?;
    let ours = CarBank::load_with(&data, car, true)?;
    for dir in ["retail", "ours", "engine"] {
        std::fs::create_dir_all(out.join(dir)).map_err(|e| e.to_string())?;
    }
    let mut manifest =
        std::io::BufWriter::new(std::fs::File::create(out.join("manifest.tsv")).map_err(|e| e.to_string())?);
    for voice in voices(&retail, &ours) {
        for (side, waves) in [("retail", &voice.retail), ("ours", &voice.ours)] {
            for (k, wave) in waves.iter().enumerate() {
                let file = format!("{side}/{}-{}.wav", voice.id, k + 1);
                write_wave(&out.join(&file), wave)?;
                writeln!(manifest, "{}\t{}\t{}\t{side}\t{}\t{file}", voice.group, voice.id, voice.title, k + 1)
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    // The engine: the install's `.eng` and each default bank, over the same two scenes, inside and outside.
    let scenes: [(&str, Run, f32); 2] = [("sweep", sweep, 14.0), ("lift", lift, 6.0)];
    let banks = [("i4", 4, false), ("boxer4", 4, true), ("i5", 5, false), ("i6", 6, false), ("v8", 8, false)];
    for (view, inside) in [("inside", true), ("outside", false)] {
        for (scene, run, seconds) in scenes {
            let mut engine = |name: &str, fmod: Option<FmodCar>, bank: &CarBank, side: &str| -> Result<(), String> {
                let file = format!("engine/{name}-{view}-{scene}.wav");
                render_engine(bank, fmod, inside, run, seconds, &out.join(&file))?;
                writeln!(manifest, "Engine\t{name}\t{name}\t{side}\t{view}-{scene}\t{file}").map_err(|e| e.to_string())
            };
            engine("eng", None, &retail, "retail")?;
            for (name, cylinders, boxer) in banks {
                let params = EngineParams { cylinders, boxer, idle_rpm: 1000.0, max_rpm: 8000.0, turbo: false };
                engine(name, Some(FmodCar::new(&default_bank::bank(&params))?), &ours, "ours")?;
            }
        }
    }
    manifest.flush().map_err(|e| e.to_string())?;
    eprintln!("listen: {}", out.display());
    Ok(())
}

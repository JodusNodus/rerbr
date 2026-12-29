//! Embedded driving sounds, the rally school voice and the optional 1.02 reference bank for offline comparison.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use rbr_formats::audio::{self, Amps, AudioDat, CarSound, SoundDef};
use rbr_formats::data::Data;
use rbr_formats::eng;

use crate::car::Gains;
use crate::effects::EffectGains;
use crate::scripted::ScriptedGains;
use crate::world::WorldGains;

/// Ours: the bump stops' knocks, soft to hard, embedded from `sounds/` (`sounds/CREDITS.md`)
/// ([`CarBank::bottomings`], `crate::suspension`).
const THUDS: [&[u8]; 8] = [
    include_bytes!("../sounds/thud1.wav"),
    include_bytes!("../sounds/thud2.wav"),
    include_bytes!("../sounds/thud3.wav"),
    include_bytes!("../sounds/thud4.wav"),
    include_bytes!("../sounds/thud5.wav"),
    include_bytes!("../sounds/thud6.wav"),
    include_bytes!("../sounds/thud7.wav"),
    include_bytes!("../sounds/thud8.wav"),
];
/// Ours: a tyre squealing on tarmac (`sounds/CREDITS.md`), six seconds in place of `TIRE::SURFACES SkidTarmac`'s
/// one ([`CarBank::surfaces`]).
const SKID_TARMAC: &[u8] = include_bytes!("../sounds/skid_tarmac.wav");
/// A file of the embedded ElevenLabs set (`sounds/elevenlabs/`, `sounds/CREDITS.md`; built by
/// `scripts/make-elevenlabs-set.py` from `scripts/elevenlabs-set.tsv`): one by name, or a numbered set by prefix.
macro_rules! set {
    ($name:literal) => {
        include_bytes!(concat!("../sounds/elevenlabs/", $name, ".wav"))
    };
    ($prefix:literal; $($n:literal)+) => {
        [$(include_bytes!(concat!("../sounds/elevenlabs/", $prefix, stringify!($n), ".wav")) as &[u8]),+]
    };
}
/// Rolling, skid, rumble and wetness loops, off-road knocks and gravel hits from the embedded set.
const ROLL_GRAVEL: &[u8] = set!("roll_gravel");
const SKID_GRAVEL: &[u8] = set!("skid_gravel");
const ROLL_TARMAC: &[u8] = set!("roll_tarmac");
const ROLL_SNOW: &[u8] = set!("roll_snow");
const SKID_SNOW: &[u8] = set!("skid_snow");
const RUMBLE: &[u8] = set!("rumble");
const WETNESS: &[u8] = set!("wetness");
const OFFROAD: [&[u8]; 7] = set!("offroad"; 1 2 3 4 5 6 7);
const GRUS: [&[u8]; 20] = set!("grus"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
/// The ElevenLabs set: the ranged crashes (`IMPACT::RANGED`, light knocks to heavy), and the
/// gravel hits heard in the car (`cabin_stones`, the [`GRUS`] lengths and levels; [`CarBank::grus_inside`]), which
/// the retail bank does not have.
const RANGED: [&[u8]; 20] = set!("ranged"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
const GRUS_INSIDE: [&[u8]; 20] = set!("grus_inside"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
/// Ours, for every install: the layers of a crash (`scripts/make-crash-set.py`, [`CarBank::crash`]).
macro_rules! crash {
    ($kind:literal; $($k:literal)+) => { &[$(include_bytes!(concat!("../sounds/crash/", $kind, $k, ".wav"))),+] };
}
const CRASH: [&[&[u8]]; 4] = [
    crash!("knock"; 1 2 3 4 5 6 7 8),
    crash!("blow"; 1 2 3 4 5 6 7 8),
    crash!("crumple"; 1 2 3 4 5 6),
    crash!("debris"; 1 2 3 4 5),
];
/// Ours, for every install (the ElevenLabs set, `crate::verge`): long grass swishing along the body and the leaves
/// brushing it, loops ([`CarBank::grass`], [`CarBank::brush`]).
const GRASS: &[u8] = set!("grass");
const BRUSH: &[u8] = set!("brush");
/// Ours: the windscreen's recordings (`sounds/CREDITS.md`): [`GlassBank`]; the motor and the wet strokes from the
/// ElevenLabs set, the dry strokes and the rain from `sounds/` (CC0 and CC-BY 4.0).
const WIPER_MOTOR: &[u8] = set!("wiper_motor");
const WIPER_WET: [&[u8]; 2] = set!("wiper_wet"; 1 2);
const WIPER_DRY: [&[u8]; 2] = [include_bytes!("../sounds/wiper_dry1.wav"), include_bytes!("../sounds/wiper_dry2.wav")];
const CABIN_RAIN: [&[u8]; 2] = [include_bytes!("../sounds/rain_light.wav"), include_bytes!("../sounds/rain_heavy.wav")];
/// Ours: the world's and the car's smaller voices (`sounds/CREDITS.md`): wind and ambience (`crate::world`:
/// [`CarBank::wind`], [`CarBank::birds`], [`CarBank::siren`]), the scripted events' ([`CarBank::helicopter`],
/// [`CarBank::bird_hit`]), and the car's effects (`crate::car`, `crate::exhaust`,
/// `crate::suspension`, `crate::driveshafts`: transmission, turbo, blow-off, gear changes, driveshaft clunks, dog
/// rings, exhaust pops, bangs, fire, ignition, cooler, squeaks; the gravel hits are the contact voices' [`GRUS`]).
/// The ElevenLabs set.
pub(crate) const WIND: &[u8] = set!("wind");
const BIRDS: [&[u8]; 7] = set!("bird"; 1 2 3 4 5 6 7);
const HELICOPTER: &[u8] = set!("helicopter");
const BIRD_HIT: &[u8] = set!("bird_hit");
const IGNITION: &[u8] = set!("ignition");
const GEAR_CHANGES: [&[u8]; 3] = set!("gear"; 1 2 3);
const TRANSMISSION: &[u8] = set!("transmission");
const TURBO: &[u8] = set!("turbo");
pub(crate) const BLOW_OFFS: [&[u8]; 3] = set!("blow_off"; 1 2 3);
pub(crate) const DRIVE_SHAFTS: [&[u8]; 13] = set!("driveshaft"; 1 2 3 4 5 6 7 8 9 10 11 12 13);
pub(crate) const DOG_RINGS: [&[u8]; 8] = set!("dogring"; 1 2 3 4 5 6 7 8);
const EXHAUST_POPS: [&[u8]; 11] = set!("epop"; 1 2 3 4 5 6 7 8 9 10 11);
const POPS: [&[u8]; 11] = set!("pop"; 1 2 3 4 5 6 7 8 9 10 11);
const BANGS: [&[u8]; 6] = set!("bang"; 1 2 3 4 5 6);
const FIRE: &[u8] = set!("fire");
const COOLER: &[u8] = set!("cooler");
const SQUEAKS: [&[u8]; 18] = set!("squeak"; 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18);

/// Ours: the windscreen's embedded recordings, which play as the renderer's glass model shows it
/// ([`crate::effects::Glass`]) and for the rain heard in the car ([`crate::world::cabin_rain`]).
#[derive(Debug, Clone, Default)]
pub struct GlassBank {
    /// The wiper motor and linkage between strokes, a loop.
    pub motor: Wave,
    /// A stroke on wet glass and on dry glass, each by direction: turning back at the top, then setting out from the
    /// park.
    pub wet: Vec<Wave>,
    pub dry: Vec<Wave>,
    /// Rain on the roof and windscreen heard inside, light and heavy, loops.
    pub rain: [Wave; 2],
}

impl GlassBank {
    pub fn embedded() -> Result<GlassBank, String> {
        let [light, heavy] = CABIN_RAIN.map(Wave::decode);
        Ok(GlassBank {
            motor: Wave::decode(WIPER_MOTOR)?,
            wet: waves(&WIPER_WET)?,
            dry: waves(&WIPER_DRY)?,
            rain: [light?, heavy?],
        })
    }
}

/// One frame's mean over its channels: stereo is mixed down (every retail wave is mono).
pub(crate) fn mono(channels: usize, frame: impl Iterator<Item = f32>) -> f32 {
    frame.sum::<f32>() / channels as f32
}

/// A mono sample as floats in the 16-bit range, with its rate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wave {
    pub rate: u32,
    pub samples: Vec<f32>,
}

pub(crate) fn waves(files: &[&[u8]]) -> Result<Vec<Wave>, String> {
    files.iter().map(|b| Wave::decode(b)).collect()
}

impl Wave {
    /// A 16-bit PCM WAV (every retail one is mono; a stereo one is mixed down).
    pub fn decode(bytes: &[u8]) -> Result<Wave, String> {
        let mut reader = hound::WavReader::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        if spec.bits_per_sample != 16 || spec.sample_format != hound::SampleFormat::Int {
            return Err(format!("{} bits, {:?}", spec.bits_per_sample, spec.sample_format));
        }
        if spec.sample_rate == 0 {
            return Err("sample rate 0".to_owned());
        }
        let raw: Vec<i16> = reader.samples::<i16>().collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        let channels = usize::from(spec.channels.max(1));
        let samples = raw.chunks(channels).map(|frame| mono(channels, frame.iter().map(|&s| f32::from(s)))).collect();
        Ok(Wave { rate: spec.sample_rate, samples })
    }

    /// An Ogg Vorbis file, from its first `OggS` page (some retail files have bytes before it); stereo is mixed
    /// down.
    pub fn decode_ogg(bytes: &[u8]) -> Result<Wave, String> {
        let start = bytes.windows(4).position(|w| w == b"OggS").ok_or("no OggS page")?;
        let mut reader =
            lewton::inside_ogg::OggStreamReader::new(Cursor::new(&bytes[start..])).map_err(|e| e.to_string())?;
        if reader.ident_hdr.audio_sample_rate == 0 {
            return Err("sample rate 0".to_owned());
        }
        let channels = usize::from(reader.ident_hdr.audio_channels.max(1));
        let mut samples = Vec::new();
        while let Some(packet) = reader.read_dec_packet_itl().map_err(|e| e.to_string())? {
            samples.extend(packet.chunks(channels).map(|frame| mono(channels, frame.iter().map(|&s| f32::from(s)))));
        }
        // lewton trims the end off the last packet only; it can lie packets earlier. Further off than a block, the
        // position is no length (a stream cut out of a longer one, or several in a row).
        let end = reader.get_last_absgp().map_or(samples.len(), |end| end as usize);
        if samples.len().saturating_sub(end) <= 1 << reader.ident_hdr.blocksize_1 {
            samples.truncate(end);
        }
        Ok(Wave { rate: reader.ident_hdr.audio_sample_rate, samples })
    }
}

/// The level every co-driver voice plays at: the RMS of its speech, dBFS (ours: as decoded, packs range from -16,
/// the built-in, to -4.5).
pub const SPEECH_LEVEL: f32 = -12.0;

/// Brings a voice's clips to [`SPEECH_LEVEL`] with one gain, so its takes keep their levels relative to each other.
/// The RMS is over the 20 ms frames above -50 dBFS (the pauses left out).
pub fn level_speech(clips: &mut [Wave]) {
    let gate = (32768.0f64 * 32768.0) * 1e-5;
    let (mut energy, mut frames) = (0.0f64, 0usize);
    for clip in clips.iter() {
        for frame in clip.samples.chunks_exact((clip.rate / 50).max(1) as usize) {
            let e = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / frame.len() as f64;
            if e > gate {
                (energy, frames) = (energy + e, frames + 1);
            }
        }
    }
    if frames == 0 {
        return;
    }
    let rms_db = 10.0 * (energy / frames as f64 / (32768.0 * 32768.0)).log10();
    let gain = 10f64.powf((f64::from(SPEECH_LEVEL) - rms_db) / 20.0) as f32;
    clips.iter_mut().flat_map(|clip| &mut clip.samples).for_each(|s| *s *= gain);
}

/// A clip of the built-in co-driver's voice (`sounds/codriver`).
macro_rules! daniel {
    ($name:literal) => {
        include_bytes!(concat!("../sounds/codriver/sounds/kokoro-daniel/", $name, ".ogg"))
    };
}

/// The damage calls by code (the table at 0x7c37e0).
pub const DAMAGE_CALLS: [&str; 9] = [
    "",
    "batterys_flat",
    "steering_broke",
    "problem_engine",
    "wv_lost_brakes",
    "water_temp",
    "sus_broke",
    "weve_got_fire",
    "gearbox_broke",
];

/// The co-driver's countdown and damage calls, in the built-in voice (1.02's pace-note words are not read: a pack
/// says the notes, `crate::custom_codriver`).
#[derive(Debug, Clone, Default)]
pub struct CoDriverBank {
    /// The countdown by number, the go at 0.
    pub numbers: Vec<Wave>,
    /// The damage calls by code (index 0 empty).
    pub damage: Vec<Wave>,
}

/// The built-in co-driver's countdown (the go, one to three) and damage calls by code (`DAMAGE_CALLS`' order), from
/// the pack's voice (`scripts/codriver-tts/build_pack.py` `EXTRAS`).
const BUILTIN_NUMBERS: [&[u8]; 4] = [daniel!("go"), daniel!("one"), daniel!("two"), daniel!("three")];
const BUILTIN_DAMAGE: [&[u8]; 8] = [
    daniel!("the_batterys_flat"),
    daniel!("steerings_broken"),
    daniel!("engine_problem"),
    daniel!("weve_lost_the_brakes"),
    daniel!("water_temperatures_high"),
    daniel!("suspensions_broken"),
    daniel!("weve_got_a_fire"),
    daniel!("gearbox_is_broken"),
];

impl CoDriverBank {
    /// The built-in co-driver's countdown and damage calls, install or not (one voice with the default pack;
    /// `notes/standalone-plan.md` "Direction").
    pub fn builtin() -> Result<CoDriverBank, String> {
        let decode = |bytes: &&[u8]| Wave::decode_ogg(bytes);
        let mut numbers: Vec<Wave> = BUILTIN_NUMBERS.iter().map(decode).collect::<Result<_, _>>()?;
        let mut damage: Vec<Wave> =
            std::iter::once(Ok(Wave::default())).chain(BUILTIN_DAMAGE.iter().map(decode)).collect::<Result<_, _>>()?;
        level_speech(&mut numbers);
        level_speech(&mut damage);
        Ok(CoDriverBank { numbers, damage })
    }
}

/// The rally school's English speech samples (`E25School::OnSignal` 0x4b8200 queues `Audio\RS\ENG\<id>.ogg`),
/// by id. Loaded on demand for a school drive, not with the car's bank.
#[derive(Debug, Clone, Default)]
pub struct SchoolBank {
    pub words: HashMap<u32, Wave>,
}

impl SchoolBank {
    /// Every English rally-school sample in `dat` (`Audio\RS\Eng\<id>.ogg`, matched ignoring case).
    pub fn load_eng(dat: &AudioDat) -> Result<SchoolBank, String> {
        let mut words = HashMap::new();
        for (path, bytes) in dat.files() {
            let lower = path.to_lowercase();
            let Some(file) = lower.strip_prefix("rs/eng/").and_then(|f| f.strip_suffix(".ogg")) else {
                continue;
            };
            let Ok(id) = file.parse() else { continue };
            let wave = Wave::decode_ogg(bytes).map_err(|e| format!("audio.dat {path}: {e}"))?;
            words.insert(id, wave);
        }
        if words.is_empty() {
            return Err("audio.dat has no RS/Eng oggs".to_owned());
        }
        Ok(SchoolBank { words })
    }
}

/// Everything one car's sound plays.
#[derive(Debug, Clone)]
pub struct CarBank {
    /// The cues' recordings. The 1.02 comparison bank leaves the cues off.
    pub extras: Vec<(crate::extras::Extra, Wave)>,
    pub engine: Arc<eng::Engine>,
    pub transmission: Wave,
    pub turbo: Wave,
    pub blow_off: Vec<Wave>,
    pub gear_changes: Vec<Wave>,
    /// The tyre loops by material (gravel, tarmac, snow), normal then skid (`TIRE::SURFACES`; tarmac's skid ours,
    /// [`SKID_TARMAC`]); in game, our embedded rolling/skid loops ([`ROLL_GRAVEL`] et al.).
    pub surfaces: [[Wave; 2]; 3],
    /// `CAR::OTHER Offroad1-7`; in game, our embedded rattles ([`OFFROAD`]).
    pub offroad: Vec<Wave>,
    /// `CAR::RUMBLE Rumble` and `TIRE::SURFACES SkidWater` (the wetness), each wheel's third and fourth voice;
    /// in game, our embedded rumble and wetness loops ([`RUMBLE`], [`WETNESS`]).
    pub rumble: Wave,
    pub wetness: Wave,
    /// Ours (`crate::verge`): the embedded grass and brush loops ([`GRASS`], [`BRUSH`]).
    pub grass: Wave,
    pub brush: Wave,
    /// `IMPACT::GRUS Snd1-20` (the gravel hits; `LoadWaves` starts at 1, so `Snd0` is unused; in game, our
    /// embedded hits, [`GRUS`]), `CAR::SQUEEKS Sqe1-18`,
    /// the bump stops' knocks (ours, the embedded [`THUDS`] soft to hard; 1.02's are `CAR::SUSPENSION Sus1-4`, two
    /// samples twice) and `CAR::DRIVESHAFT DS1-13`.
    pub grus: Vec<Wave>,
    /// Ours, our set only (empty in the retail bank): the gravel hits heard in the car, in place of [`CarBank::grus`]
    /// there ([`GRUS_INSIDE`], `crate::mixer`).
    pub grus_inside: Vec<Wave>,
    pub squeaks: Vec<Wave>,
    pub bottomings: Vec<Wave>,
    pub drive_shafts: Vec<Wave>,
    /// `CAR::EXHAUST Pop1-11` (the misfire's pops), `CARn::EXHAUSTNEW Pop1-11` (the runs) and `CAR::BANGS bang1-6`.
    pub exhaust_pops: Vec<Wave>,
    pub pops: Vec<Wave>,
    pub bangs: Vec<Wave>,
    /// `Audio\Cars\Effects\fire.wav`.
    pub fire: Wave,
    /// `CAR::IGNITION Ignition1`, `CAR::DOGRINGS DR1-8`, `Audio\Cars\Effects\cooler.wav` and `CAR::WIPER`
    /// `WiperEngine`, `WiperUp`, `WiperDown` (`crate::effects`).
    pub ignition: Wave,
    pub dog_rings: Vec<Wave>,
    pub cooler: Wave,
    pub wiper: [Wave; 3],
    /// Ours: the windscreen's recordings.
    pub glass: GlassBank,
    /// `IMPACT::RANGED`.
    pub ranged: Vec<Wave>,
    /// Ours: a crash's layers, by [`crate::voice::Crash`]; empty in the pure 1.02 bank, whose hits play `ranged`.
    pub crash: [Vec<Wave>; 4],
    pub codriver: CoDriverBank,
    /// `Ambient/europe.ini`'s `AMBIENTFX` wind and birds (`CAmbientSounds::LoadBirds` 0x4aae10), and the siren.
    pub wind: Wave,
    pub birds: Vec<Wave>,
    pub siren: Wave,
    /// The rescue helicopter's loop (`Audio\Ambient\heli_g.wav`) and the bird hit (`IMPACT::VARIOUS` Snd0).
    pub helicopter: Wave,
    pub bird_hit: Wave,
    pub car: CarSound,
    pub gains: Gains,
    pub world_gains: WorldGains,
    pub scripted_gains: ScriptedGains,
    pub effect_gains: EffectGains,
    pub distances: Distances,
}

/// The `SOUNDDEF` min and max distances the car voices read, metres (rbr-recomp `notes/sound.md` 2.2: the tyre, whine, turbo and
/// blow-off voices set their own or none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distances {
    pub exhaust: (f32, f32),
    pub ranged: (f32, f32),
    pub exhaust_pop: (f32, f32),
}

impl Distances {
    fn read(ingame: &[rbr_formats::ini::Section]) -> Distances {
        let def = |name| {
            let d = sound_def(ingame, name);
            (d.min_distance, d.max_distance)
        };
        Distances { exhaust: def("EXHAUST"), ranged: def("RANGED"), exhaust_pop: def("EXHAUSTPOP") }
    }
}

/// The retail `Audio/Ingame.ini` sets the car voices read: volume, min and max distance.
const RETAIL_SOUND_DEFS: [(&str, [f32; 3]); 6] = [
    ("EXHAUST", [1.0, 40.0, 100.0]),
    ("EXHAUSTPOP", [1.0, 20.0, 50.0]),
    ("TRANSMISSION", [1.0, 5.0, 20.0]),
    ("TIRE", [1.0, 10.0, 40.0]),
    ("BLOWOFFVALVE", [1.0, 10.0, 50.0]),
    ("RANGED", [1.0, 3.0, 50.0]),
];

/// `SOUNDDEF::<name>`, or with no such section the retail set (ours: the game reads a missing key as 0, which mutes
/// the voice).
fn sound_def(ingame: &[rbr_formats::ini::Section], name: &str) -> SoundDef {
    let section = format!("SOUNDDEF::{name}");
    match RETAIL_SOUND_DEFS.iter().find(|(n, _)| *n == name) {
        Some((_, [volume, min_distance, max_distance]))
            if !ingame.iter().any(|s| s.name.eq_ignore_ascii_case(&section)) =>
        {
            SoundDef { volume: *volume, outside_volume: 0.0, min_distance: *min_distance, max_distance: *max_distance }
        }
        _ => SoundDef::read(ingame, name),
    }
}

/// The game's `audio.ini` amps, else the 1.02 patch's (the retail disc has no `audio.ini`).
fn amps(data: &Data) -> Result<Amps, String> {
    let Some(ini) = data.resolve("audio.ini") else { return Ok(Amps::PATCH_1_02) };
    let bytes = std::fs::read(&ini).map_err(|e| format!("{}: {e}", ini.display()))?;
    Ok(Amps::read(&audio::parse_ini(&bytes)))
}

impl CarBank {
    /// Offline comparison only. The game uses the embedded bank for every car.
    pub fn install_only(data: &Data, car: u32) -> Result<CarBank, String> {
        let path = data.audio_dat().ok_or("no Root/audio.dat")?;
        let dat = AudioDat::open(&path)?;
        CarBank::from_dat(&dat, car, amps(data)?)
    }

    /// The game's effects and voices. The engine is supplied separately by the car or the default bank.
    pub fn embedded() -> Result<CarBank, String> {
        // The 1.02 wiper timer path (`effects::Effects` without a glass model) reads the bank's wiper
        // array; the motor loop would pile up as a one-shot, so it takes one stroke's worth of the whir.
        let mut motor = Wave::decode(WIPER_MOTOR)?;
        motor.samples.truncate(motor.rate as usize * 2 / 5);
        Ok(CarBank {
            extras: crate::extras::bank()?,
            engine: Arc::new(eng::Engine {
                version: 0x100,
                banks: Vec::new(),
                table_a: Vec::new(),
                table_b: Vec::new(),
            }),
            transmission: Wave::decode(TRANSMISSION)?,
            turbo: Wave::decode(TURBO)?,
            blow_off: waves(&BLOW_OFFS)?,
            gear_changes: waves(&GEAR_CHANGES)?,
            surfaces: [
                [Wave::decode(ROLL_GRAVEL)?, Wave::decode(SKID_GRAVEL)?],
                [Wave::decode(ROLL_TARMAC)?, Wave::decode(SKID_TARMAC)?],
                [Wave::decode(ROLL_SNOW)?, Wave::decode(SKID_SNOW)?],
            ],
            offroad: waves(&OFFROAD)?,
            rumble: Wave::decode(RUMBLE)?,
            wetness: Wave::decode(WETNESS)?,
            grass: Wave::decode(GRASS)?,
            brush: Wave::decode(BRUSH)?,
            grus: waves(&GRUS)?,
            grus_inside: waves(&GRUS_INSIDE)?,
            squeaks: waves(&SQUEAKS)?,
            bottomings: waves(&THUDS)?,
            drive_shafts: waves(&DRIVE_SHAFTS)?,
            exhaust_pops: waves(&EXHAUST_POPS)?,
            pops: waves(&POPS)?,
            bangs: waves(&BANGS)?,
            fire: Wave::decode(FIRE)?,
            ignition: Wave::decode(IGNITION)?,
            dog_rings: waves(&DOG_RINGS)?,
            cooler: Wave::decode(COOLER)?,
            wiper: [motor, Wave::decode(WIPER_WET[0])?, Wave::decode(WIPER_WET[1])?],
            glass: GlassBank::embedded()?,
            ranged: waves(&RANGED)?,
            crash: [waves(CRASH[0])?, waves(CRASH[1])?, waves(CRASH[2])?, waves(CRASH[3])?],
            codriver: CoDriverBank::builtin()?,
            wind: Wave::decode(WIND)?,
            birds: waves(&BIRDS)?,
            siren: Wave::decode(crate::extras::Extra::AirHorn.bytes())?,
            helicopter: Wave::decode(HELICOPTER)?,
            bird_hit: Wave::decode(BIRD_HIT)?,
            car: CarSound {
                engine: "silent".to_owned(),
                inside_cut_frequency: 300.0,
                low_shelf_amp: 1.0,
                low_shelf_frequency: 300.0,
            },
            gains: Gains::default(),
            world_gains: WorldGains::default(),
            scripted_gains: ScriptedGains::default(),
            effect_gains: EffectGains::default(),
            distances: Distances::read(&[]),
        })
    }

    fn from_dat(dat: &AudioDat, car: u32, a: Amps) -> Result<CarBank, String> {
        let cars = dat.ini("Audio\\Cars\\Cars.ini")?;
        // A car slot the audio `Cars.ini` does not list (a modded `Cars/Cars.ini` with more than eight) takes car 0's
        // sound (ours).
        let car = if CarSound::read(&cars, car).is_some() { car } else { 0 };
        let sound = CarSound::read(&cars, car).ok_or_else(|| format!("Cars.ini has no Car{car}"))?;
        let name = format!("Audio\\Cars\\{}.eng", sound.engine);
        let bytes = dat.file(&name).ok_or_else(|| format!("audio.dat has no {name}"))?;
        let engine = Arc::new(eng::parse(bytes).map_err(|e| format!("{name}: {e}"))?);
        let effects = dat.ini("Audio\\Cars\\Effects.ini")?;
        let wave = |section: &str, key: &str| -> Result<Wave, String> {
            let path =
                audio::text(&effects, section, key).ok_or_else(|| format!("Effects.ini has no {section} {key}"))?;
            let file = format!("{}.wav", path.trim());
            Wave::decode(dat.file(&file).ok_or_else(|| format!("audio.dat has no {file}"))?)
                .map_err(|e| format!("{file}: {e}"))
        };
        let impacts = dat.ini("Audio\\Impact\\Sound.ini")?;
        let sample = |sections: &[rbr_formats::ini::Section], section: &str, key: &str| -> Result<Wave, String> {
            let path = audio::text(sections, section, key).ok_or_else(|| format!("no {section} {key}"))?;
            let file = format!("{}.wav", path.trim());
            Wave::decode(dat.file(&file).ok_or_else(|| format!("audio.dat has no {file}"))?)
                .map_err(|e| format!("{file}: {e}"))
        };
        let numbered = |section: &str| -> Result<Vec<Wave>, String> {
            (0..)
                .map_while(|k| audio::text(&impacts, section, &format!("Snd{k}")).map(|_| k))
                .map(|k| sample(&impacts, section, &format!("Snd{k}")))
                .collect()
        };
        // E31Wave::LoadWaves (0x4d83e0) and its like: `<prefix>1`, `<prefix>2`, ... while the key is there.
        let from_one =
            |sections: &[rbr_formats::ini::Section], section: &str, prefix: &str| -> Result<Vec<Wave>, String> {
                (1..)
                    .map_while(|k| audio::text(sections, section, &format!("{prefix}{k}")).map(|_| k))
                    .map(|k| sample(sections, section, &format!("{prefix}{k}")))
                    .collect()
            };
        let surface = |name: &str| -> Result<[Wave; 2], String> {
            Ok([wave("TIRE::SURFACES", &format!("Normal{name}"))?, wave("TIRE::SURFACES", &format!("Skid{name}"))?])
        };
        let [tarmac, _] = surface("Tarmac")?;
        let ingame = dat.ini("Audio\\Ingame.ini")?;
        let volume = |name| sound_def(&ingame, name).volume;
        let gains = Gains {
            engine: volume("EXHAUST") * a.engine,
            gearbox: volume("TRANSMISSION") * a.engine_transmission,
            diff: volume("TRANSMISSION") * a.transmission_diff,
            turbo: volume("BLOWOFFVALVE") * a.turbo,
            blow_off: volume("BLOWOFFVALVE") * a.blow_off_valve,
            tyre: volume("TIRE") * a.gravel_particles,
            offroad: a.offtrack,
            ranged: volume("RANGED") * a.impacts,
            squeak: a.squeeks,
            suspension: a.suspension,
            drive_shaft: a.drive_shaft_broken,
            pop: volume("EXHAUSTPOP") * a.pop,
            exhaust_pop: volume("EXHAUSTPOP") * a.exhaust_pop,
            bang: volume("EXHAUSTPOP") * a.bang,
            fire: a.enginefire,
            reflections: volume("EXHAUST") * a.engine * a.enviormental_reflections,
        };
        let world_gains = WorldGains { wind: a.wind, bird: a.bird, horn: a.horn, rain: a.rain };
        let scripted_gains = ScriptedGains { helicopter: a.helicopter, bird_hit: a.impacts };
        let effect_gains =
            EffectGains { ignition: a.ignition, cooler: a.broken_cooler, wiper_engine: a.wiper_engine, wiper: a.wiper };
        let ambient = dat.ini("Audio\\Ambient\\europe.ini")?;
        let ambient_wave = |key: &str| sample(&ambient, "AMBIENTFX", key);
        let named = |file: &str| -> Result<Wave, String> {
            Wave::decode(dat.file(file).ok_or_else(|| format!("audio.dat has no {file}"))?)
                .map_err(|e| format!("{file}: {e}"))
        };
        Ok(CarBank {
            extras: Vec::new(),
            engine,
            transmission: wave("CAR::TRANSMISSION", "Transmission")?,
            turbo: wave("CAR::OTHER", "Turbo")?,
            blow_off: vec![wave("CAR::OTHER", "Valve")?],
            gear_changes: (1..=3)
                .map(|k| wave("CAR::TRANSMISSION", &format!("GearChange{k}")))
                .collect::<Result<_, _>>()?,
            surfaces: [surface("Gravel")?, [tarmac, Wave::decode(SKID_TARMAC)?], surface("Snow")?],
            offroad: (1..=7).map(|k| wave("CAR::OTHER", &format!("Offroad{k}"))).collect::<Result<_, _>>()?,
            rumble: wave("CAR::RUMBLE", "Rumble")?,
            wetness: wave("TIRE::SURFACES", "SkidWater")?,
            grass: Wave::decode(GRASS)?,
            brush: Wave::decode(BRUSH)?,
            grus: from_one(&impacts, "IMPACT::GRUS", "Snd")?,
            grus_inside: Vec::new(),
            squeaks: from_one(&effects, "CAR::SQUEEKS", "Sqe")?,
            bottomings: THUDS.iter().map(|b| Wave::decode(b)).collect::<Result<_, _>>()?,
            drive_shafts: from_one(&effects, "CAR::DRIVESHAFT", "DS")?,
            exhaust_pops: from_one(&effects, "CAR::EXHAUST", "Pop")?,
            pops: from_one(&effects, &format!("CAR{car}::EXHAUSTNEW"), "Pop")?,
            bangs: from_one(&effects, "CAR::BANGS", "bang")?,
            fire: named("Audio\\Cars\\Effects\\fire.wav")?,
            ignition: wave("CAR::IGNITION", "Ignition1")?,
            dog_rings: from_one(&effects, "CAR::DOGRINGS", "DR")?,
            cooler: named("Audio\\Cars\\Effects\\cooler.wav")?,
            wiper: [
                wave("CAR::WIPER", "WiperEngine")?,
                wave("CAR::WIPER", "WiperUp")?,
                wave("CAR::WIPER", "WiperDown")?,
            ],
            glass: GlassBank::embedded()?,
            ranged: numbered("IMPACT::RANGED")?,
            crash: Default::default(),
            codriver: CoDriverBank::builtin()?,
            wind: ambient_wave("wind")?,
            birds: (1..=crate::world::BIRDS).map(|k| ambient_wave(&format!("bird{k}"))).collect::<Result<_, _>>()?,
            siren: named("Audio\\Ambient\\siren.wav")?,
            helicopter: named("Audio\\Ambient\\heli_g.wav")?,
            bird_hit: sample(&impacts, "IMPACT::VARIOUS", "Snd0")?,
            car: sound,
            gains,
            world_gains,
            scripted_gains,
            effect_gains,
            distances: Distances::read(&ingame),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_glass_sounds_decode() {
        let bank = GlassBank::embedded().unwrap();
        let waves: Vec<&Wave> = [&bank.motor].into_iter().chain(&bank.wet).chain(&bank.dry).chain(&bank.rain).collect();
        assert_eq!(waves.len(), 7);
        for wave in waves {
            assert_eq!(wave.rate, 44100);
            assert!((0.4..4.0).contains(&(wave.samples.len() as f32 / 44100.0)));
        }
    }

    fn wav_bytes(rate: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
        writer.write_sample(1000i16).unwrap();
        writer.finalize().unwrap();
        out.into_inner()
    }

    /// The embedded bank's tyre/contact voices are all filled and non-silent (phase 4b).
    #[test]
    fn the_embedded_bank_fills_every_contact_voice() {
        let bank = CarBank::embedded().expect("disc-less bank");
        let rms_db =
            |w: &Wave| 10.0 * ((w.samples.iter().map(|s| s * s).sum::<f32>() / w.samples.len() as f32).log10());
        for (m, pair) in bank.surfaces.iter().enumerate() {
            for (skid, wave) in pair.iter().enumerate() {
                assert_eq!(wave.rate, 44100, "surface {m} skid {skid}");
                assert!(rms_db(wave) > -60.0, "surface {m} skid {skid} silent: {} dB", rms_db(wave));
            }
        }
        assert_eq!(bank.offroad.len(), 7, "off-road rattles");
        for (k, wave) in bank.offroad.iter().enumerate() {
            assert!(rms_db(wave) > -60.0, "offroad{k} silent");
        }
        assert!(rms_db(&bank.rumble) > -60.0, "rumble silent");
        assert!(rms_db(&bank.wetness) > -60.0, "wetness silent");
        assert_eq!(bank.grus.len(), 20, "gravel hits");
        for (k, wave) in bank.grus.iter().enumerate() {
            assert!(rms_db(wave) > -60.0, "grus{k} silent");
        }
        let bytes: usize = [ROLL_GRAVEL, SKID_GRAVEL, ROLL_TARMAC, ROLL_SNOW, SKID_SNOW, RUMBLE, WETNESS]
            .iter()
            .map(|b| b.len())
            .sum::<usize>()
            + OFFROAD.iter().map(|b| b.len()).sum::<usize>()
            + GRUS.iter().map(|b| b.len()).sum::<usize>();
        assert!(bytes < 3 * 1048576, "contact voices {bytes} bytes over 3 MB");
    }

    /// The built-in co-driver says the countdown, its go and every damage call.
    #[test]
    fn the_builtin_codriver_bank_has_the_countdown_and_the_damage_calls() {
        let bank = CoDriverBank::builtin().unwrap();
        assert_eq!(bank.numbers.len(), 4);
        assert_eq!(bank.damage.len(), DAMAGE_CALLS.len());
        assert!(bank.damage[0].samples.is_empty(), "code 0 is no call");
        for wave in bank.numbers.iter().chain(&bank.damage[1..]) {
            assert!(wave.rate > 0 && wave.samples.len() > wave.rate as usize / 10, "a clip under 0.1 s");
        }
    }

    /// A voice comes to the speech level with one gain; its pauses are left out of the measure.
    #[test]
    fn a_voice_is_brought_to_the_speech_level() {
        let tone = |amp: f32| (0..8000).map(|i| amp * (i as f32 * 0.3).sin()).chain([0.0; 8000]).collect();
        let mut clips = [Wave { rate: 8000, samples: tone(1000.0) }, Wave { rate: 8000, samples: tone(2000.0) }];
        level_speech(&mut clips);
        let speech: Vec<f32> = clips.iter().flat_map(|c| c.samples[..8000].to_vec()).collect();
        let rms = (speech.iter().map(|&s| s * s).sum::<f32>() / speech.len() as f32).sqrt() / 32768.0;
        assert!((20.0 * rms.log10() - SPEECH_LEVEL).abs() < 0.05, "{}", 20.0 * rms.log10());
        let peak = |c: &Wave| c.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak(&clips[1]) / peak(&clips[0]) - 2.0).abs() < 1e-3, "the takes keep their levels");
    }

    #[test]
    fn a_zero_sample_rate_is_rejected() {
        assert!(Wave::decode(&wav_bytes(44100)).is_ok());
        let mut zeroed = wav_bytes(44100);
        zeroed[24..28].copy_from_slice(&0u32.to_le_bytes());
        // hound itself rejects a zero rate ("inconsistent fmt chunk"); either error rejects the sound.
        assert!(Wave::decode(&zeroed).is_err());
    }

    fn stereo_wav_bytes() -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
        for s in [1000i16, 3000, -1000, -3000] {
            writer.write_sample(s).unwrap();
        }
        writer.finalize().unwrap();
        out.into_inner()
    }

    #[test]
    fn stereo_is_mixed_down_to_mono() {
        let wave = Wave::decode(&stereo_wav_bytes()).unwrap();
        assert_eq!((wave.rate, wave.samples.as_slice()), (44100, &[2000.0f32, -2000.0][..]));
    }

    /// The English rally-school samples load (`RBR_DATA`).
    #[test]
    fn the_school_bank_holds_the_end_page_ids() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let Some(path) = data.audio_dat() else { return };
        let dat = rbr_formats::audio::AudioDat::open(&path).expect("audio.dat");
        let bank = SchoolBank::load_eng(&dat).expect("school bank");
        assert!(bank.words.len() > 300, "{} RS/Eng samples", bank.words.len());
        for id in [294, 499, 242, 468, 495, 317, 497] {
            assert!(bank.words.contains_key(&id), "RS/Eng/{id}.ogg");
        }
    }
}

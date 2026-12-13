//! The car's sound data from the retail files (`notes/formats.md` "Audio"): the engine bank named in `Cars.ini`, the
//! effect samples of `Effects.ini`, the impact samples of `Impact/Sound.ini` (the co-driver's countdown and damage
//! calls are the built-in voice's, embedded), the filter settings and the gains from `audio.ini` and
//! `Ingame.ini`.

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

/// Ours: the water recordings embedded from `sounds/` (`sounds/CREDITS.md`, CC0): three tyres running into a puddle
/// ([`CarBank::splashes`]) and a wet road's tyre roar, a loop ([`CarBank::wet_road`]).
const SPLASHES: [&[u8]; 3] = [
    include_bytes!("../sounds/splash1.wav"),
    include_bytes!("../sounds/splash2.wav"),
    include_bytes!("../sounds/splash3.wav"),
];
const WET_ROAD: &[u8] = include_bytes!("../sounds/wet_road.wav");
/// Ours: the body's recordings (`sounds/CREDITS.md`): the bump stops' knocks, soft to hard
/// ([`CarBank::bottomings`], `crate::suspension`), and the body scraping the road, a loop ([`CarBank::scrape`],
/// `crate::impact`).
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
const SCRAPE: &[u8] = include_bytes!("../sounds/scrape.wav");
/// Ours: a tyre squealing on tarmac (`sounds/CREDITS.md`), six seconds in place of `TIRE::SURFACES SkidTarmac`'s
/// one ([`CarBank::surfaces`]).
const SKID_TARMAC: &[u8] = include_bytes!("../sounds/skid_tarmac.wav");
/// A file of the disc-less ElevenLabs set (`sounds/elevenlabs/`, `sounds/CREDITS.md`; built by
/// `scripts/make-elevenlabs-set.py` from `scripts/elevenlabs-set.tsv`): one by name, or a numbered set by prefix.
macro_rules! set {
    ($name:literal) => {
        include_bytes!(concat!("../sounds/elevenlabs/", $name, ".wav"))
    };
    ($prefix:literal; $($n:literal)+) => {
        [$(include_bytes!(concat!("../sounds/elevenlabs/", $prefix, stringify!($n), ".wav")) as &[u8]),+]
    };
}
/// Ours: the disc-less tyre/contact voices (`sounds/CREDITS.md`): the rolling and skid loops per surface (the
/// ElevenLabs set), the underbody rumble and the wetness swish (loops, `make-contact-sounds.py`), the off-road knocks
/// and the gravel hits (one-shots, the ElevenLabs set). They fill the matching retail voices when `Root/audio.dat`
/// is absent ([`CarBank::surfaces`], [`CarBank::rumble`], [`CarBank::wetness`], [`CarBank::offroad`],
/// [`CarBank::grus`]); with the install present the retail voices play and these stay unused.
const ROLL_GRAVEL: &[u8] = set!("roll_gravel");
const SKID_GRAVEL: &[u8] = set!("skid_gravel");
const ROLL_TARMAC: &[u8] = set!("roll_tarmac");
const ROLL_SNOW: &[u8] = set!("roll_snow");
const SKID_SNOW: &[u8] = set!("skid_snow");
const RUMBLE: &[u8] = set!("rumble");
const WETNESS: &[u8] = set!("wetness");
const OFFROAD: [&[u8]; 7] = set!("offroad"; 1 2 3 4 5 6 7);
const GRUS: [&[u8]; 20] = set!("grus"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
/// Ours, disc-less only (the ElevenLabs set): the ranged crashes (`IMPACT::RANGED`, light knocks to heavy), and the
/// gravel hits heard in the car (`cabin_stones`, the [`GRUS`] lengths and levels; [`CarBank::grus_inside`]), which
/// the retail bank does not have.
const RANGED: [&[u8]; 20] = set!("ranged"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
const GRUS_INSIDE: [&[u8]; 20] = set!("grus_inside"; 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 17 18 19 20);
/// Ours, for every install (the ElevenLabs set, `crate::verge`): long grass swishing along the body and the leaves
/// brushing it, loops ([`CarBank::grass`], [`CarBank::brush`]), and branches slapping the body, eight from one take by
/// pitch, level and start ([`CarBank::branches`]).
const GRASS: &[u8] = set!("grass");
const BRUSH: &[u8] = set!("brush");
const BRANCHES: [&[u8]; 8] = set!("branch"; 1 2 3 4 5 6 7 8);
/// Ours: the windscreen recordings embedded from `sounds/` (`sounds/CREDITS.md`, CC0 and CC-BY 4.0): [`GlassBank`].
const WIPER_MOTOR: &[u8] = include_bytes!("../sounds/wiper_motor.wav");
const WIPER_WET: [&[u8]; 2] = [include_bytes!("../sounds/wiper_wet1.wav"), include_bytes!("../sounds/wiper_wet2.wav")];
const WIPER_DRY: [&[u8]; 2] = [include_bytes!("../sounds/wiper_dry1.wav"), include_bytes!("../sounds/wiper_dry2.wav")];
const GLASS_SPLATS: [&[u8]; 3] = [
    include_bytes!("../sounds/glass_splat1.wav"),
    include_bytes!("../sounds/glass_splat2.wav"),
    include_bytes!("../sounds/glass_splat3.wav"),
];
const CABIN_RAIN: [&[u8]; 2] = [include_bytes!("../sounds/rain_light.wav"), include_bytes!("../sounds/rain_heavy.wav")];
/// Ours: the world's and the car's smaller voices (`sounds/CREDITS.md`): wind and ambience (`crate::world`:
/// [`CarBank::wind`], [`CarBank::birds`], [`CarBank::siren`]), the scripted events' ([`CarBank::helicopter`],
/// [`CarBank::bird_hit`]), the countdown's [`CarBank::go`], and the car's effects (`crate::car`, `crate::exhaust`,
/// `crate::suspension`, `crate::driveshafts`: transmission, turbo, blow-off, gear changes, driveshaft clunks, dog
/// rings, exhaust pops, bangs, fire, ignition, cooler, squeaks; the gravel hits are the contact voices' [`GRUS`]).
/// The ElevenLabs set, but the siren and the fire (Freesound CC0, `scripts/make-discless-world.py`).
const WIND: &[u8] = set!("wind");
const BIRDS: [&[u8]; 7] = set!("bird"; 1 2 3 4 5 6 7);
const SIREN: &[u8] = include_bytes!("../sounds/siren.wav");
const HELICOPTER: &[u8] = set!("helicopter");
const BIRD_HIT: &[u8] = set!("bird_hit");
const GO: &[u8] = set!("go");
const IGNITION: &[u8] = set!("ignition");
const GEAR_CHANGES: [&[u8]; 3] = set!("gear"; 1 2 3);
const TRANSMISSION: &[u8] = set!("transmission");
const TURBO: &[u8] = set!("turbo");
const BLOW_OFF: &[u8] = set!("blow_off");
const DRIVE_SHAFTS: [&[u8]; 13] = set!("driveshaft"; 1 2 3 4 5 6 7 8 9 10 11 12 13);
const DOG_RINGS: [&[u8]; 8] = set!("dogring"; 1 2 3 4 5 6 7 8);
const EXHAUST_POPS: [&[u8]; 11] = set!("epop"; 1 2 3 4 5 6 7 8 9 10 11);
const POPS: [&[u8]; 11] = set!("pop"; 1 2 3 4 5 6 7 8 9 10 11);
const BANGS: [&[u8]; 6] = set!("bang"; 1 2 3 4 5 6);
const FIRE: &[u8] = include_bytes!("../sounds/fire.wav");
/// Ours: the driver's shouts on a hard hit (`crate::impact`): three effort grunts.
const SCREAMS: [&[u8]; 3] = set!("scream"; 1 2 3);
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
    /// Water slapping the windscreen.
    pub splats: Vec<Wave>,
    /// Rain on the roof and windscreen heard inside, light and heavy, loops.
    pub rain: [Wave; 2],
}

impl GlassBank {
    pub fn embedded() -> Result<GlassBank, String> {
        let all = |files: &[&[u8]]| files.iter().map(|b| Wave::decode(b)).collect::<Result<Vec<_>, _>>();
        let [light, heavy] = CABIN_RAIN.map(Wave::decode);
        Ok(GlassBank {
            motor: Wave::decode(WIPER_MOTOR)?,
            wet: all(&WIPER_WET)?,
            dry: all(&WIPER_DRY)?,
            splats: all(&GLASS_SPLATS)?,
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
    /// `NUMBER::NUMBERS`.
    pub numbers: Vec<Wave>,
    /// The damage calls by code (index 0 empty).
    pub damage: Vec<Wave>,
}

/// The built-in co-driver's countdown numbers (one to three) and damage calls by code (`DAMAGE_CALLS`' order), from
/// the pack's voice (`scripts/codriver-tts/build_pack.py` `EXTRAS`).
const BUILTIN_NUMBERS: [&[u8]; 3] = [daniel!("one"), daniel!("two"), daniel!("three")];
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
    /// Ours: the extras' recordings (`crate::extras`), the cues' sounds. The install's bank has all but
    /// [`crate::extras::NOT_YET`] (replaced for everyone, [`CarBank::replace_perfect`]); its pure 1.02 form has none,
    /// which leaves the cues off.
    pub extras: Vec<(crate::extras::Extra, Wave)>,
    /// NGP's road membership table, read from the player's plugin.
    pub road_surfaces: Vec<u32>,
    pub engine: Arc<eng::Engine>,
    pub transmission: Wave,
    pub turbo: Wave,
    pub blow_off: Wave,
    pub gear_changes: Vec<Wave>,
    /// The tyre loops by material (gravel, tarmac, snow), normal then skid (`TIRE::SURFACES`; tarmac's skid ours,
    /// [`SKID_TARMAC`]); disc-less, our embedded rolling/skid loops ([`ROLL_GRAVEL`] et al.).
    pub surfaces: [[Wave; 2]; 3],
    /// `CAR::OTHER Offroad1-7`; disc-less, our embedded rattles ([`OFFROAD`]).
    pub offroad: Vec<Wave>,
    /// `CAR::RUMBLE Rumble` and `TIRE::SURFACES SkidWater` (the wetness), each wheel's third and fourth voice;
    /// disc-less, our embedded rumble and wetness loops ([`RUMBLE`], [`WETNESS`]).
    pub rumble: Wave,
    pub wetness: Wave,
    /// Ours (`tyre::Water`): the embedded puddle splashes and wet-road loop ([`SPLASHES`], [`WET_ROAD`]).
    pub splashes: Vec<Wave>,
    pub wet_road: Wave,
    /// Ours (`crate::verge`): the embedded grass and brush loops and branch hits ([`GRASS`], [`BRUSH`], [`BRANCHES`]).
    pub grass: Wave,
    pub brush: Wave,
    pub branches: Vec<Wave>,
    /// Ours (`crate::impact`): the embedded scrape loop ([`SCRAPE`]).
    pub scrape: Wave,
    /// `IMPACT::GRUS Snd1-20` (the gravel hits; `LoadWaves` starts at 1, so `Snd0` is unused; disc-less, our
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
    /// `IMPACT::RANGED` and `IMPACT::SPEECH`.
    pub ranged: Vec<Wave>,
    pub screams: Vec<Wave>,
    /// `SFX::INGAME GO`.
    pub go: Wave,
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
pub(crate) fn amps(data: &Data) -> Result<Amps, String> {
    let Some(ini) = data.resolve("audio.ini") else { return Ok(Amps::PATCH_1_02) };
    let bytes = std::fs::read(&ini).map_err(|e| format!("{}: {e}", ini.display()))?;
    Ok(Amps::read(&audio::parse_ini(&bytes).map_err(|e| format!("audio.ini: {e}"))?))
}

/// `RERBR_OUR_SOUNDS=1`: our embedded set plays the retail voices even with `audio.dat` present (ours; read once
/// per process). The car's engine, its filter and the mix settings still come from the install
/// ([`CarBank::load_with`]), as do the sounds with no replacement of ours: the rally school's voice
/// (`Models::load_school`) and the service park's (`menu::MenuBank`).
pub fn our_sounds() -> bool {
    static OURS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OURS.get_or_init(|| our_sounds_from(std::env::var_os("RERBR_OUR_SOUNDS").as_deref()))
}

/// The switch's value: set to `1`.
fn our_sounds_from(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

impl CarBank {
    /// Car `car`'s (the `Cars.ini` index, 0-7) sounds from `Root/audio.dat` and the amps ([`amps`]), with the voices
    /// labelled perfect ours in their place ([`CarBank::replace_perfect`]).
    /// Without `audio.dat` (a disc-less setup), or with [`our_sounds`], our embedded sounds fill the retail voices
    /// (tyre and contact loops, stones, world, ambience and effects; [`ROLL_GRAVEL`], [`WIND`] et al.) with the FMOD
    /// bank playing the engine and the built-in co-driver's countdown and damage calls ([`CoDriverBank::builtin`]).
    pub fn load(data: &Data, car: u32) -> Result<CarBank, String> {
        Self::load_with(data, car, our_sounds())
    }

    /// [`load`](Self::load) with the switch given: `ours` plays our set with `audio.dat` present, keeping the
    /// install's engine (`.eng`, for retail cars without an FMOD bank), the car's filter and the mix settings.
    pub fn load_with(data: &Data, car: u32, ours: bool) -> Result<CarBank, String> {
        if data.audio_dat().is_none() {
            eprintln!("sound: no Root/audio.dat: our embedded sounds play the retail voices");
            return Self::without_audio_dat(data);
        }
        let retail = Self::install_only(data, car)?;
        if !ours {
            return Ok(retail.replace_perfect(Self::without_audio_dat(data)?));
        }
        eprintln!("sound: our set (RERBR_OUR_SOUNDS)");
        Ok(CarBank {
            road_surfaces: retail.road_surfaces,
            engine: retail.engine,
            car: retail.car,
            gains: retail.gains,
            world_gains: retail.world_gains,
            scripted_gains: retail.scripted_gains,
            effect_gains: retail.effect_gains,
            distances: retail.distances,
            ..Self::without_audio_dat(data)?
        })
    }

    /// Car `car`'s sounds as the install has them, every voice 1.02's own where `audio.dat` has one (the listening
    /// page's 1.02 column, `examples/listen.rs`; the game plays [`CarBank::load`]).
    pub fn install_only(data: &Data, car: u32) -> Result<CarBank, String> {
        let path = data.audio_dat().ok_or("no Root/audio.dat")?;
        let dat = AudioDat::open(&path)?;
        CarBank::from_dat(&dat, car, amps(data)?, rbr_formats::ngp::load(data)?.road_surfaces.clone())
    }

    /// The install's bank with the voices labelled perfect on the listening page (`scripts/sound-listen.sh`,
    /// `notes/sound.md` "Listening page") ours in place of 1.02's, for everyone: no sample of the install's plays for
    /// them. Every other voice stays as it was: the ones labelled ok or bad, the unlabelled, and the engine.
    fn replace_perfect(self, ours: CarBank) -> CarBank {
        CarBank {
            extras: ours.extras.into_iter().filter(|(e, _)| !crate::extras::NOT_YET.contains(e)).collect(),
            turbo: ours.turbo,
            gear_changes: ours.gear_changes,
            drive_shafts: ours.drive_shafts,
            dog_rings: ours.dog_rings,
            ignition: ours.ignition,
            cooler: ours.cooler,
            surfaces: [
                self.surfaces[0].clone(),
                [ours.surfaces[1][0].clone(), self.surfaces[1][1].clone()],
                self.surfaces[2].clone(),
            ],
            wetness: ours.wetness,
            offroad: ours.offroad,
            screams: ours.screams,
            wind: ours.wind,
            birds: ours.birds,
            bird_hit: ours.bird_hit,
            ..self
        }
    }

    /// The bank of our embedded sounds (see [`load`]).
    fn without_audio_dat(data: &Data) -> Result<CarBank, String> {
        let road_surfaces = rbr_formats::ngp::load(data).map(|n| n.road_surfaces.clone()).unwrap_or_default();
        let embedded = |bytes: &[u8]| Wave::decode(bytes);
        let all = |files: &[&[u8]]| files.iter().map(|b| Wave::decode(b)).collect::<Result<Vec<_>, _>>();
        // The 1.02 wiper timer path (`effects::Effects` without a glass model) reads the bank's wiper
        // array; the motor loop would pile up as a one-shot, so it takes one stroke's worth of the whir.
        let mut motor = Wave::decode(WIPER_MOTOR)?;
        motor.samples.truncate(motor.rate as usize * 2 / 5);
        Ok(CarBank {
            extras: crate::extras::bank()?,
            road_surfaces,
            engine: Arc::new(eng::Engine {
                version: 0x100,
                banks: Vec::new(),
                table_a: Vec::new(),
                table_b: Vec::new(),
            }),
            transmission: embedded(TRANSMISSION)?,
            turbo: embedded(TURBO)?,
            blow_off: embedded(BLOW_OFF)?,
            gear_changes: all(&GEAR_CHANGES)?,
            surfaces: [
                [embedded(ROLL_GRAVEL)?, embedded(SKID_GRAVEL)?],
                [embedded(ROLL_TARMAC)?, embedded(SKID_TARMAC)?],
                [embedded(ROLL_SNOW)?, embedded(SKID_SNOW)?],
            ],
            offroad: all(&OFFROAD)?,
            rumble: embedded(RUMBLE)?,
            wetness: embedded(WETNESS)?,
            splashes: all(&SPLASHES)?,
            wet_road: embedded(WET_ROAD)?,
            grass: embedded(GRASS)?,
            brush: embedded(BRUSH)?,
            branches: all(&BRANCHES)?,
            scrape: embedded(SCRAPE)?,
            grus: all(&GRUS)?,
            grus_inside: all(&GRUS_INSIDE)?,
            squeaks: all(&SQUEAKS)?,
            bottomings: all(&THUDS)?,
            drive_shafts: all(&DRIVE_SHAFTS)?,
            exhaust_pops: all(&EXHAUST_POPS)?,
            pops: all(&POPS)?,
            bangs: all(&BANGS)?,
            fire: embedded(FIRE)?,
            ignition: embedded(IGNITION)?,
            dog_rings: all(&DOG_RINGS)?,
            cooler: embedded(COOLER)?,
            wiper: [motor, embedded(WIPER_WET[0])?, embedded(WIPER_WET[1])?],
            glass: GlassBank::embedded()?,
            ranged: all(&RANGED)?,
            screams: all(&SCREAMS)?,
            go: embedded(GO)?,
            codriver: CoDriverBank::builtin()?,
            wind: embedded(WIND)?,
            birds: all(&BIRDS)?,
            siren: embedded(SIREN)?,
            helicopter: embedded(HELICOPTER)?,
            bird_hit: embedded(BIRD_HIT)?,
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
            distances: Distances { exhaust: (40.0, 100.0), ranged: (3.0, 50.0), exhaust_pop: (20.0, 50.0) },
        })
    }

    pub fn from_dat(dat: &AudioDat, car: u32, a: Amps, road_surfaces: Vec<u32>) -> Result<CarBank, String> {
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
        let frontend = dat.ini("Audio\\Frontend.ini")?;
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
            scream: a.impact_screams,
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
            road_surfaces,
            engine,
            transmission: wave("CAR::TRANSMISSION", "Transmission")?,
            turbo: wave("CAR::OTHER", "Turbo")?,
            blow_off: wave("CAR::OTHER", "Valve")?,
            gear_changes: (1..=3)
                .map(|k| wave("CAR::TRANSMISSION", &format!("GearChange{k}")))
                .collect::<Result<_, _>>()?,
            surfaces: [surface("Gravel")?, [tarmac, Wave::decode(SKID_TARMAC)?], surface("Snow")?],
            offroad: (1..=7).map(|k| wave("CAR::OTHER", &format!("Offroad{k}"))).collect::<Result<_, _>>()?,
            rumble: wave("CAR::RUMBLE", "Rumble")?,
            wetness: wave("TIRE::SURFACES", "SkidWater")?,
            splashes: SPLASHES.iter().map(|b| Wave::decode(b)).collect::<Result<_, _>>()?,
            wet_road: Wave::decode(WET_ROAD)?,
            grass: Wave::decode(GRASS)?,
            brush: Wave::decode(BRUSH)?,
            branches: BRANCHES.iter().map(|b| Wave::decode(b)).collect::<Result<_, _>>()?,
            grus: from_one(&impacts, "IMPACT::GRUS", "Snd")?,
            grus_inside: Vec::new(),
            squeaks: from_one(&effects, "CAR::SQUEEKS", "Sqe")?,
            bottomings: THUDS.iter().map(|b| Wave::decode(b)).collect::<Result<_, _>>()?,
            scrape: Wave::decode(SCRAPE)?,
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
            screams: numbered("IMPACT::SPEECH")?,
            go: sample(&frontend, "SFX::INGAME", "GO")?,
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
    fn the_embedded_water_sounds_decode() {
        for bytes in SPLASHES.iter().chain([&WET_ROAD]) {
            let wave = Wave::decode(bytes).unwrap();
            assert_eq!(wave.rate, 44100);
            assert!((0.5..2.0).contains(&(wave.samples.len() as f32 / 44100.0)));
        }
    }

    #[test]
    fn the_embedded_glass_sounds_decode() {
        let bank = GlassBank::embedded().unwrap();
        let waves: Vec<&Wave> =
            [&bank.motor].into_iter().chain(&bank.wet).chain(&bank.dry).chain(&bank.splats).chain(&bank.rain).collect();
        assert_eq!(waves.len(), 10);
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

    /// The disc-less bank's tyre/contact voices are all filled and non-silent (phase 4b).
    #[test]
    fn the_discless_bank_fills_every_contact_voice() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        let bank = CarBank::without_audio_dat(&data).expect("disc-less bank");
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

    #[test]
    fn our_sounds_is_switched_by_a_one() {
        assert!(our_sounds_from(Some("1".as_ref())));
        assert!(!our_sounds_from(Some("0".as_ref())));
        assert!(!our_sounds_from(Some("".as_ref())));
        assert!(!our_sounds_from(None));
    }

    /// With the install and the switch, our set plays the retail voices; the engine stays the install's.
    #[test]
    fn with_the_switch_our_set_plays_over_the_install() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        if data.audio_dat().is_none() {
            return;
        }
        let retail = CarBank::install_only(&data, 0).expect("retail bank");
        let ours = CarBank::load_with(&data, 0, true).expect("our bank");
        let embedded = |bytes| Wave::decode(bytes).unwrap();
        assert_eq!(ours.wind, embedded(WIND));
        assert_eq!(ours.transmission, embedded(TRANSMISSION));
        assert_eq!(ours.grus_inside.len(), GRUS_INSIDE.len());
        assert!(retail.grus_inside.is_empty() && retail.extras.is_empty());
        // The user's verdict keeps the tarmac squeal for every bank.
        assert_eq!(ours.surfaces[1][1], embedded(SKID_TARMAC));
        assert_eq!(ours.ranged.len(), RANGED.len());
        assert_ne!(ours.wind, retail.wind);
        assert!(!ours.engine.banks.is_empty());
        assert_eq!(ours.engine.banks.len(), retail.engine.banks.len());
        assert_eq!(ours.car.engine, retail.car.engine);
    }

    /// With the install and no switch, the voices labelled perfect are ours and everything else is 1.02's.
    #[test]
    fn the_install_plays_ours_for_the_perfect_voices_only() {
        let Some(data) = rbr_formats::data::Data::from_env() else { return };
        if data.audio_dat().is_none() {
            return;
        }
        let (install, played, ours) = (
            CarBank::install_only(&data, 0).unwrap(),
            CarBank::load_with(&data, 0, false).unwrap(),
            CarBank::load_with(&data, 0, true).unwrap(),
        );
        // Ours, whatever the install has (`replace_perfect`).
        assert_eq!(played.turbo, ours.turbo);
        assert_eq!(
            (&played.gear_changes, &played.drive_shafts, &played.dog_rings),
            (&ours.gear_changes, &ours.drive_shafts, &ours.dog_rings)
        );
        assert_eq!((&played.ignition, &played.cooler, &played.wetness), (&ours.ignition, &ours.cooler, &ours.wetness));
        assert_eq!((&played.offroad, &played.screams, &played.birds), (&ours.offroad, &ours.screams, &ours.birds));
        assert_eq!(
            (&played.wind, &played.bird_hit, &played.surfaces[1]),
            (&ours.wind, &ours.bird_hit, &ours.surfaces[1])
        );
        assert_ne!(played.turbo, install.turbo);
        // The extras: all but the ones not yet good enough.
        let names = |bank: &CarBank| bank.extras.iter().map(|(e, _)| *e).collect::<Vec<_>>();
        assert!(names(&install).is_empty());
        let expected: Vec<_> =
            crate::extras::Extra::ALL.iter().copied().filter(|e| !crate::extras::NOT_YET.contains(e)).collect();
        assert_eq!(names(&played), expected);
        assert!(
            !names(&played).contains(&crate::extras::Extra::Mud) && names(&ours).contains(&crate::extras::Extra::Mud)
        );
        // 1.02's, as before: the ones labelled ok or bad and the unlabelled.
        assert_eq!(
            (&played.transmission, &played.blow_off, &played.rumble),
            (&install.transmission, &install.blow_off, &install.rumble)
        );
        assert_eq!(
            (&played.exhaust_pops, &played.pops, &played.bangs, &played.fire),
            (&install.exhaust_pops, &install.pops, &install.bangs, &install.fire)
        );
        assert_eq!(
            (&played.surfaces[0], &played.surfaces[2], &played.siren),
            (&install.surfaces[0], &install.surfaces[2], &install.siren)
        );
        assert_eq!((&played.helicopter, &played.go, &played.wiper), (&install.helicopter, &install.go, &install.wiper));
        assert_eq!((&played.grus, &played.squeaks, &played.ranged), (&install.grus, &install.squeaks, &install.ranged));
        assert!(played.grus_inside.is_empty());
        assert_eq!((played.engine.banks.len(), &played.gains), (install.engine.banks.len(), &install.gains));
    }

    /// Disc-less, the built-in co-driver says the countdown's one to three and every damage call.
    #[test]
    fn the_builtin_codriver_bank_has_the_countdown_and_the_damage_calls() {
        let bank = CoDriverBank::builtin().unwrap();
        assert_eq!(bank.numbers.len(), 3);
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

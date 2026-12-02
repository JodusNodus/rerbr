//! The car's sound data from the retail files (`notes/formats.md` "Audio"): the engine bank named in `Cars.ini`, the
//! effect samples of `Effects.ini`, the impact samples of `Impact/Sound.ini`, the co-driver's English words and
//! numbers (`CoDriver.ini`, `Numbers.ini`) and damage calls, the filter settings and the gains from `audio.ini` and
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
/// Ours: the verge's recordings (`crate::verge`, `sounds/CREDITS.md`): the tyres' swish on grass and the body
/// brushing through bushes, loops ([`CarBank::grass`], [`CarBank::brush`]), and branches slapping the body
/// ([`CarBank::branches`]).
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
/// Ours: the disc-less tyre/contact voices (`sounds/CREDITS.md`, CC0 and CC BY 4.0): the rolling and skid
/// loops per surface, the underbody rumble and the wetness swish (loops), and the off-road rattles and the
/// gravel hits (one-shots). They fill the matching retail voices when `Root/audio.dat` is absent
/// ([`CarBank::surfaces`], [`CarBank::rumble`], [`CarBank::wetness`], [`CarBank::offroad`],
/// [`CarBank::grus`]); with the install present the retail voices play and these stay unused.
const ROLL_GRAVEL: &[u8] = include_bytes!("../sounds/roll_gravel.wav");
const SKID_GRAVEL: &[u8] = include_bytes!("../sounds/skid_gravel.wav");
const ROLL_TARMAC: &[u8] = include_bytes!("../sounds/roll_tarmac.wav");
const ROLL_SNOW: &[u8] = include_bytes!("../sounds/roll_snow.wav");
const SKID_SNOW: &[u8] = include_bytes!("../sounds/skid_snow.wav");
const RUMBLE: &[u8] = include_bytes!("../sounds/rumble.wav");
const WETNESS: &[u8] = include_bytes!("../sounds/wetness.wav");
const OFFROAD: [&[u8]; 7] = [
    include_bytes!("../sounds/offroad1.wav"),
    include_bytes!("../sounds/offroad2.wav"),
    include_bytes!("../sounds/offroad3.wav"),
    include_bytes!("../sounds/offroad4.wav"),
    include_bytes!("../sounds/offroad5.wav"),
    include_bytes!("../sounds/offroad6.wav"),
    include_bytes!("../sounds/offroad7.wav"),
];
const GRUS: [&[u8]; 14] = [
    include_bytes!("../sounds/grus01.wav"),
    include_bytes!("../sounds/grus02.wav"),
    include_bytes!("../sounds/grus03.wav"),
    include_bytes!("../sounds/grus04.wav"),
    include_bytes!("../sounds/grus05.wav"),
    include_bytes!("../sounds/grus06.wav"),
    include_bytes!("../sounds/grus07.wav"),
    include_bytes!("../sounds/grus08.wav"),
    include_bytes!("../sounds/grus09.wav"),
    include_bytes!("../sounds/grus10.wav"),
    include_bytes!("../sounds/grus11.wav"),
    include_bytes!("../sounds/grus12.wav"),
    include_bytes!("../sounds/grus13.wav"),
    include_bytes!("../sounds/grus14.wav"),
];
const GRASS: &[u8] = include_bytes!("../sounds/grass.wav");
const BRUSH: &[u8] = include_bytes!("../sounds/brush.wav");
const BRANCHES: [&[u8]; 4] = [
    include_bytes!("../sounds/branch1.wav"),
    include_bytes!("../sounds/branch2.wav"),
    include_bytes!("../sounds/branch3.wav"),
    include_bytes!("../sounds/branch4.wav"),
];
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
/// Ours: the world's and the car's smaller voices embedded from `sounds/` (`sounds/CREDITS.md`): wind and
/// ambience (`crate::world`: [`CarBank::wind`], [`CarBank::birds`], [`CarBank::siren`]), the scripted events'
/// ([`CarBank::helicopter`], [`CarBank::bird_hit`]), the countdown's [`CarBank::go`], and the car's effects
/// (`crate::car`, `crate::exhaust`, `crate::suspension`, `crate::driveshafts`: transmission, turbo, blow-off,
/// gear changes, driveshaft clunks, dog rings, exhaust pops, bangs, fire, ignition, cooler, squeaks; the gravel hits
/// are the contact voices' [`GRUS`]).
/// Freesound CC0 recordings for the acoustic voices, procedural synthesis (seeded, `scripts/make-discless-world.py`)
/// for the tonal and mechanical ones.
const WIND: &[u8] = include_bytes!("../sounds/wind.wav");
const BIRDS: [&[u8]; 7] = [
    include_bytes!("../sounds/bird1.wav"),
    include_bytes!("../sounds/bird2.wav"),
    include_bytes!("../sounds/bird3.wav"),
    include_bytes!("../sounds/bird4.wav"),
    include_bytes!("../sounds/bird5.wav"),
    include_bytes!("../sounds/bird6.wav"),
    include_bytes!("../sounds/bird7.wav"),
];
const SIREN: &[u8] = include_bytes!("../sounds/siren.wav");
const HELICOPTER: &[u8] = include_bytes!("../sounds/helicopter.wav");
const BIRD_HIT: &[u8] = include_bytes!("../sounds/bird_hit.wav");
const GO: &[u8] = include_bytes!("../sounds/go.wav");
const IGNITION: &[u8] = include_bytes!("../sounds/ignition.wav");
const GEAR_CHANGES: [&[u8]; 3] = [
    include_bytes!("../sounds/gear1.wav"),
    include_bytes!("../sounds/gear2.wav"),
    include_bytes!("../sounds/gear3.wav"),
];
const TRANSMISSION: &[u8] = include_bytes!("../sounds/transmission.wav");
const TURBO: &[u8] = include_bytes!("../sounds/turbo.wav");
const BLOW_OFF: &[u8] = include_bytes!("../sounds/blow_off.wav");
const DRIVE_SHAFTS: [&[u8]; 13] = [
    include_bytes!("../sounds/driveshaft1.wav"),
    include_bytes!("../sounds/driveshaft2.wav"),
    include_bytes!("../sounds/driveshaft3.wav"),
    include_bytes!("../sounds/driveshaft4.wav"),
    include_bytes!("../sounds/driveshaft5.wav"),
    include_bytes!("../sounds/driveshaft6.wav"),
    include_bytes!("../sounds/driveshaft7.wav"),
    include_bytes!("../sounds/driveshaft8.wav"),
    include_bytes!("../sounds/driveshaft9.wav"),
    include_bytes!("../sounds/driveshaft10.wav"),
    include_bytes!("../sounds/driveshaft11.wav"),
    include_bytes!("../sounds/driveshaft12.wav"),
    include_bytes!("../sounds/driveshaft13.wav"),
];
const DOG_RINGS: [&[u8]; 8] = [
    include_bytes!("../sounds/dogring1.wav"),
    include_bytes!("../sounds/dogring2.wav"),
    include_bytes!("../sounds/dogring3.wav"),
    include_bytes!("../sounds/dogring4.wav"),
    include_bytes!("../sounds/dogring5.wav"),
    include_bytes!("../sounds/dogring6.wav"),
    include_bytes!("../sounds/dogring7.wav"),
    include_bytes!("../sounds/dogring8.wav"),
];
const EXHAUST_POPS: [&[u8]; 11] = [
    include_bytes!("../sounds/epop1.wav"),
    include_bytes!("../sounds/epop2.wav"),
    include_bytes!("../sounds/epop3.wav"),
    include_bytes!("../sounds/epop4.wav"),
    include_bytes!("../sounds/epop5.wav"),
    include_bytes!("../sounds/epop6.wav"),
    include_bytes!("../sounds/epop7.wav"),
    include_bytes!("../sounds/epop8.wav"),
    include_bytes!("../sounds/epop9.wav"),
    include_bytes!("../sounds/epop10.wav"),
    include_bytes!("../sounds/epop11.wav"),
];
const POPS: [&[u8]; 11] = [
    include_bytes!("../sounds/pop1.wav"),
    include_bytes!("../sounds/pop2.wav"),
    include_bytes!("../sounds/pop3.wav"),
    include_bytes!("../sounds/pop4.wav"),
    include_bytes!("../sounds/pop5.wav"),
    include_bytes!("../sounds/pop6.wav"),
    include_bytes!("../sounds/pop7.wav"),
    include_bytes!("../sounds/pop8.wav"),
    include_bytes!("../sounds/pop9.wav"),
    include_bytes!("../sounds/pop10.wav"),
    include_bytes!("../sounds/pop11.wav"),
];
const BANGS: [&[u8]; 6] = [
    include_bytes!("../sounds/bang1.wav"),
    include_bytes!("../sounds/bang2.wav"),
    include_bytes!("../sounds/bang3.wav"),
    include_bytes!("../sounds/bang4.wav"),
    include_bytes!("../sounds/bang5.wav"),
    include_bytes!("../sounds/bang6.wav"),
];
const FIRE: &[u8] = include_bytes!("../sounds/fire.wav");
/// Ours: the driver's shouts on a hard hit (`crate::impact`): two effort grunts.
const SCREAMS: [&[u8]; 2] = [include_bytes!("../sounds/scream1.wav"), include_bytes!("../sounds/scream2.wav")];
const COOLER: &[u8] = include_bytes!("../sounds/cooler.wav");
const SQUEAKS: [&[u8]; 18] = [
    include_bytes!("../sounds/squeak1.wav"),
    include_bytes!("../sounds/squeak2.wav"),
    include_bytes!("../sounds/squeak3.wav"),
    include_bytes!("../sounds/squeak4.wav"),
    include_bytes!("../sounds/squeak5.wav"),
    include_bytes!("../sounds/squeak6.wav"),
    include_bytes!("../sounds/squeak7.wav"),
    include_bytes!("../sounds/squeak8.wav"),
    include_bytes!("../sounds/squeak9.wav"),
    include_bytes!("../sounds/squeak10.wav"),
    include_bytes!("../sounds/squeak11.wav"),
    include_bytes!("../sounds/squeak12.wav"),
    include_bytes!("../sounds/squeak13.wav"),
    include_bytes!("../sounds/squeak14.wav"),
    include_bytes!("../sounds/squeak15.wav"),
    include_bytes!("../sounds/squeak16.wav"),
    include_bytes!("../sounds/squeak17.wav"),
    include_bytes!("../sounds/squeak18.wav"),
];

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

/// The `PACENOTE` bank of each word id (`Word5880` 0x4b5880; ids 0 to 0xd are `RANGE` banks, 0x2b has none).
const WORDS: [(u32, &str); 50] = [
    (0x0e, "90_LEFT"),
    (0x0f, "90_RIGHT"),
    (0x10, "AND"),
    (0x11, "BRIDGE"),
    (0x12, "BUMP"),
    (0x13, "CAUTION"),
    (0x14, "CAUTION_WATER"),
    (0x15, "CUT"),
    (0x16, "DONTCUT"),
    (0x17, "EASYLEFT"),
    (0x18, "EASYRIGHT"),
    (0x19, "FASTLEFT"),
    (0x1a, "FASTRIGHT"),
    (0x1b, "FINISH"),
    (0x1c, "FORD"),
    (0x1d, "HAIRPINLEFT"),
    (0x1e, "HAIRPINRIGHT"),
    (0x1f, "INTO"),
    (0x20, "JUMP"),
    (0x21, "KLEFT"),
    (0x22, "KRIGHT"),
    (0x23, "LONG"),
    (0x24, "MAYBE"),
    (0x25, "MEDIUMLEFT"),
    (0x26, "MEDIUMRIGHT"),
    (0x27, "NARROWS"),
    (0x28, "OVERCREST"),
    (0x29, "TIGHTENSBAD"),
    (0x2a, "TIGHTENS"),
    (0x2c, "TWISTY"),
    (0x2d, "WIDEOUT"),
    (0x2e, "PLUS"),
    (0x2f, "MINUS"),
    (0x30, "ONTO"),
    (0x31, "FLATRIGHT"),
    (0x32, "FLATLEFT"),
    (0x33, "GOSTRAIGHT"),
    (0x34, "KEEPRIGHT"),
    (0x35, "KEEPLEFT"),
    (0x36, "KEEPMIDDLE"),
    (0, "400"),
    (1, "500"),
    (2, "600"),
    (3, "700"),
    (4, "800"),
    (5, "900"),
    (6, "1000"),
    (7, "100"),
    (8, "150"),
    (9, "200"),
];
const MORE_RANGES: [(u32, &str); 4] = [(0xa, "30"), (0xb, "300"), (0xc, "50"), (0xd, "70")];

/// The 1.02 word of a pace-note or range bank name (`EASYLEFT`, `30`), for a co-driver mod's call without a sound
/// file (`crate::custom_codriver`).
pub fn legacy_word(name: &str) -> Option<u32> {
    WORDS.iter().chain(&MORE_RANGES).find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|&(id, _)| id)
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

/// The co-driver's English samples (`CPaceNoteHandler::M7170` 0x4b7170, language 0).
#[derive(Debug, Clone, Default)]
pub struct CoDriverBank {
    /// The takes of each word id.
    pub words: HashMap<u32, Vec<Wave>>,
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
    /// The built-in co-driver's countdown and damage calls, with no 1.02 pace-note words (without `audio.dat` the
    /// built-in pack says the notes).
    pub fn builtin() -> Result<CoDriverBank, String> {
        let decode = |bytes: &&[u8]| Wave::decode_ogg(bytes);
        let numbers = BUILTIN_NUMBERS.iter().map(decode).collect::<Result<_, _>>()?;
        let damage =
            std::iter::once(Ok(Wave::default())).chain(BUILTIN_DAMAGE.iter().map(decode)).collect::<Result<_, _>>()?;
        Ok(CoDriverBank { words: HashMap::new(), numbers, damage })
    }

    pub fn from_dat(dat: &AudioDat) -> Result<CoDriverBank, String> {
        let ogg = |path: String| -> Result<Wave, String> {
            let file = format!("{path}.ogg");
            Wave::decode_ogg(dat.file(&file).ok_or_else(|| format!("audio.dat has no {file}"))?)
                .map_err(|e| format!("{file}: {e}"))
        };
        let takes = |ini: &[rbr_formats::ini::Section], section: &str, dir: &str| -> Result<Vec<Wave>, String> {
            let count = audio::float(ini, section, "Sounds").unwrap_or(0.0) as usize;
            Ok((0..count)
                .filter_map(|k| audio::text(ini, section, &format!("Snd{k}")))
                .map(|name| ogg(format!("Audio\\Speech\\{dir}\\{}", name.trim())))
                // A take the archive lacks (`plus`, `minus` in retail) is left out; its word is then silent.
                .filter_map(Result::ok)
                .collect())
        };
        let notes = dat.ini("Audio\\CoDriver.ini")?;
        let numbers = dat.ini("Audio\\Numbers.ini")?;
        let mut words = HashMap::new();
        for (id, name) in WORDS.into_iter().chain(MORE_RANGES) {
            let bank = if id <= 0xd {
                takes(&numbers, &format!("RANGE::{name}"), "Number")?
            } else {
                takes(&notes, &format!("PACENOTE::{name}"), "PaceNote")?
            };
            words.insert(id, bank);
        }
        // The countdown and the damage calls are the built-in co-driver's, install or not (one voice with the default
        // pack; `notes/standalone-plan.md` "Direction").
        Ok(CoDriverBank { words, ..CoDriverBank::builtin()? })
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

impl CarBank {
    /// Car `car`'s (the `Cars.ini` index, 0-7) sounds from `Root/audio.dat` and the amps ([`amps`]).
    /// Without `audio.dat` (a disc-less setup) our embedded sounds fill the retail voices (tyre and contact
    /// loops, stones, world, ambience and effects; [`ROLL_GRAVEL`], [`WIND`] et al.) with the FMOD bank playing the
    /// engine and the built-in co-driver's countdown and damage calls ([`CoDriverBank::builtin`]); 1.02's pace-note
    /// words stay silent.
    pub fn load(data: &Data, car: u32) -> Result<CarBank, String> {
        let Some(path) = data.audio_dat() else {
            eprintln!("sound: no Root/audio.dat: our embedded sounds play the retail voices");
            return Self::without_audio_dat(data);
        };
        let dat = AudioDat::open(&path)?;
        CarBank::from_dat(&dat, car, amps(data)?, rbr_formats::ngp::load(data)?.road_surfaces.clone())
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
            // `IMPACT::RANGED` stays silent: twenty crash samples would cost another ~0.4 MB
            // and no open recording of a crash was clean enough; impacts still scrape (`scrape`).
            ranged: Vec::new(),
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
            codriver: CoDriverBank::from_dat(dat)?,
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
        assert_eq!(bank.grus.len(), 14, "gravel hits");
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

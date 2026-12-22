//! The BTB stage sources in one `RX_CONTENT/Tracks/<folder>/`: the typed readers.
//!
//! Each folder holds the stage's sources: `track.ini` (`[INFO]` name, physics, author, version, splashscreen, date,
//! comment, length), `spawn.ini` (`[SPAWN]` matrix and angles), `driveline.ini` (`[DRIVELINE]` count and `K<i>`
//! points), `settings.ini` (`[SETTINGS]` sun direction), `objectlist.ini` (`[OBJECTS]` count and `[Object_<i>]`
//! placements), `materials.ini` (`[MATERIALS]` count, `MAT_<i>` names and one section per material), `mat.ini`
//! (`[MAPS]` count and `[MAP<i>]` 16x16 surface grids), `pacenotes.ini` (`[PACENOTES]` count and `[P<i>]` notes),
//! plus `Objects.zip`/`Textures.zip` (the `.x` meshes: [`crate::xfile`], [`crate::xform`]). Some folders carry a `CACHE/`
//! subfolder the RSF plugin `Plugins/rbr_rx.dll` wrote: `trk.trk`, `mat.mat`, `dls.dls` and `lbs.lbs` (the physics
//! files the game loads), `col.col`, `ksh.ksh` and minimaps. The `CACHE` files are the oracle for [`crate::classic`]:
//! the builders return bytes identical to the plugin's output. See `notes/btb.md`.
//!
//! All text files are read as bytes and decoded lossily, as the game's `GetPrivateProfileStringA` reads bytes; some
//! installs carry non-UTF-8 bytes in them. Section lookup is first-match, case-insensitive, and key lookup within a
//! section is first-match, case-insensitive, matching the Windows ini calls the plugin makes (duplicate `[MAP<i>]`
//! sections occur: the first wins, as `Sagen Sweden 2012`'s cache proves). A section header only counts at the start
//! of a line: in `Kinamba Yala` and `Olocau Gatova` a `data15` line is missing its newline (`... 69[MAP1]`), so that
//! `[MAPn]` is not a section and its map reads all zeros, and the trailing `69[MAP1]` token reads 69 (`atoi`).
//!
//! Numbers with BTB's French-locale decimal comma (`LODOut=2679,576`, `SpecularColor=0,4235294,...`) parse through
//! [`decimal_floats`]; `colBox` is read as the plugin's `sscanf` reads it ([`scan_col_box`]).

use rbr_formats::{ini, stage_files};
use std::path::{Path, PathBuf};

/// One folder's read failure, kept raw where the plugin's meaning is unknown.
pub type RawEntries = Vec<(String, String)>;

/// The numbers in `s`: each `-?\d+[.,]\d+` or integer token, in order, as `f64` (`,` is BTB's decimal comma, `.` the
/// plain point). Used for `LODOut`, `SpecularColor`, `SpecularPower`, `colBox`, `sunDirection` and `ambient`.
pub fn decimal_floats(s: &str) -> Vec<f64> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'-' || c == b'+' || c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'.' || bytes[i] == b',') {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 1 {
                    i = j;
                }
            }
            let token = &s[start..i];
            let value = if token.contains(['.', ',']) {
                token.replace(',', ".").parse::<f64>().unwrap_or(0.0)
            } else {
                token.parse::<f64>().unwrap_or(0.0)
            };
            out.push(value);
        } else {
            i += 1;
        }
    }
    out
}

/// The single number in `s` (`SpecularPower`): `Some` when it holds exactly one.
pub fn decimal_float(s: &str) -> Option<f64> {
    match &decimal_floats(s)[..] {
        [v] => Some(*v),
        _ => None,
    }
}

/// One `data0..data15` row's 16 cells: whitespace-separated `atoi` tokens (no leading digits read 0, as in
/// `[MAP15]`), the first 16 kept, missing tokens zero. Mirrors the plugin's row parse, quirks included.
pub fn data_cells(value: &str) -> [u8; 16] {
    let mut cells = [0u8; 16];
    for (cell, token) in cells.iter_mut().zip(value.split_whitespace()) {
        let digits: String =
            token.trim_start_matches(['+', '-']).bytes().take_while(u8::is_ascii_digit).map(char::from).collect();
        let negative = token.starts_with('-');
        let mut v: i64 = digits.parse().unwrap_or(0);
        if negative {
            v = -v;
        }
        *cell = v as u8;
    }
    cells
}

/// The first section named `name` (ASCII case-insensitive), matching the plugin's section lookup.
pub fn find_section<'a>(sections: &'a [ini::Section], name: &str) -> Option<&'a ini::Section> {
    sections.iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

/// The first entry named `key` (ASCII case-insensitive) of `section`.
pub fn find_entry<'a>(section: &'a ini::Section, key: &str) -> Option<&'a str> {
    section.get(key)
}

/// Reads `file` from `folder` (matched ignoring case, as on Windows), decoded lossily.
fn read_ini(folder: &Path, file: &str) -> Result<Vec<ini::Section>, String> {
    let path = stage_files::in_dir(folder, file).ok_or_else(|| format!("{}: no {file}", folder.display()))?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    ini::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| format!("{}: {e}", path.display()))
}

/// A BTB stage folder: its path and its `track.ini`.
#[derive(Debug, Clone)]
pub struct Track {
    /// The `RX_CONTENT/Tracks/<folder>/` directory.
    pub folder: PathBuf,
    /// The folder's own name.
    pub name: String,
    /// The parsed `track.ini`.
    pub info: TrackInfo,
    /// Played as a circuit though its files do not say so ([`crate::circuit`]): its lines come from
    /// [`Track::stage_lines`] closed, and `info.circuit` is set.
    pub auto_circuit: bool,
}

impl Track {
    /// Opens the folder's `track.ini`.
    pub fn open(folder: &Path) -> Result<Track, String> {
        let sections = read_ini(folder, "track.ini")?;
        let info = TrackInfo::parse(&sections).ok_or_else(|| format!("{}: no [INFO]", folder.display()))?;
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Track { folder: folder.to_owned(), name, info, auto_circuit: false })
    }

    /// The first of `sources` edited after `CACHE/<cache>` was written, if any: the cache then describes older
    /// sources and is no reference for them (`Burgknop`'s objectlist.ini is 11 minutes younger than its cache; the pace
    /// notes of `Burgknop reverse` a day).
    pub fn source_newer_than_cache(&self, cache: &str, sources: &[&str]) -> Option<String> {
        let mtime = |path: PathBuf| std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let cached = mtime(self.folder.join("CACHE").join(cache))?;
        sources
            .iter()
            .find(|file| stage_files::in_dir(&self.folder, file).and_then(mtime).is_some_and(|source| source > cached))
            .map(|file| file.to_string())
    }

    /// The parsed `spawn.ini`.
    pub fn spawn(&self) -> Result<Spawn, String> {
        Spawn::parse(&read_ini(&self.folder, "spawn.ini")?)
    }

    /// The parsed `driveline.ini`: the declared count and the `K<i>` points in index order.
    pub fn driveline(&self) -> Result<Driveline, String> {
        Driveline::parse(&read_ini(&self.folder, "driveline.ini")?)
    }

    /// The same track played as a circuit ([`crate::circuit`]).
    pub fn into_auto_circuit(mut self) -> Track {
        self.auto_circuit = true;
        self.info.circuit = true;
        self
    }

    /// The drive line and the pace notes the stage's files are written from: the folder's, or the closed ring and its
    /// moved notes when the track plays as a circuit by itself ([`Track::auto_circuit`]).
    pub fn stage_lines(&self) -> Result<(Vec<DrivelinePoint>, Vec<PaceNote>), String> {
        let (line, notes) = (self.driveline()?, self.pace_notes()?);
        if !self.auto_circuit {
            return Ok((line.points, notes.notes));
        }
        let m = self.spawn()?.matrix;
        // The spawn's axes are the line's, y and z swapped.
        Ok(crate::circuit::close(&line.points, &notes.notes, [m[12], m[14], m[13]]))
    }

    /// The parsed `settings.ini`.
    pub fn settings(&self) -> Result<Settings, String> {
        Settings::parse(&read_ini(&self.folder, "settings.ini")?)
    }

    /// The parsed `objectlist.ini`: the `[Object_<i>]` placements in index order.
    pub fn objects(&self) -> Result<Vec<Object>, String> {
        Object::parse_all(&read_ini(&self.folder, "objectlist.ini")?)
    }

    /// The parsed `materials.ini`: the `MAT_<i>` names and their sections.
    pub fn materials(&self) -> Result<Materials, String> {
        Materials::parse(&read_ini(&self.folder, "materials.ini")?)
    }

    /// The parsed `mat.ini` surface grids: `[MAPS]` count maps of 256 cells, missing maps and rows zero.
    pub fn surface_maps(&self) -> Result<SurfaceMaps, String> {
        SurfaceMaps::parse(&read_ini(&self.folder, "mat.ini")?)
    }

    /// The parsed `pacenotes.ini`: the first `count` `[P<i>]` notes in file order. Surplus `[P<i>]` sections past
    /// `count` (as in `Kuri Bush 1`) are not notes; the plugin always reads `pacenotes.ini`, never the
    /// `pacenotes1_*` or `*TeamSumppu.ini` copies some folders keep (`Pirttikulma snow`'s copy holds a different
    /// count, 196 against the cache's 211).
    pub fn pace_notes(&self) -> Result<PaceNotes, String> {
        PaceNotes::parse(&read_ini(&self.folder, "pacenotes.ini")?)
    }
}

/// Whether `folder` is a BTB track folder: a `track.ini` with the `Objects.zip`, `Textures.zip` and
/// `objectlist.ini` of its scenery beside it (file names matched ignoring case).
pub fn is_track_folder(folder: &Path) -> bool {
    ["track.ini", "objectlist.ini", "Objects.zip", "Textures.zip"]
        .iter()
        .all(|file| stage_files::in_dir(folder, file).is_some())
}

/// Every `RX_CONTENT/Tracks/*` folder under the RSF install `root`: the ones with a `track.ini` open, the rest are
/// `Err` with the folder. Sorted by folder name.
pub fn scan(root: &Path) -> Vec<Result<Track, (PathBuf, String)>> {
    scan_dir(&stage_files::in_dir(root, "RX_CONTENT\\Tracks").unwrap_or_default())
}

/// Every folder in `dir` but the hidden ones (a converter's work in progress), one stage each: [`scan`]'s result for a folder that is not an RSF install.
pub fn scan_dir(dir: &Path) -> Vec<Result<Track, (PathBuf, String)>> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    folders.sort();
    folders.into_iter().map(|f| Track::open(&f).map_err(|e| (f, e))).collect()
}

/// The stage's surface, from `track.ini` `physics` (one folder writes `Gravel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Physics {
    Tarmac,
    Gravel,
    Snow,
}

impl Physics {
    /// Parses the `physics` value, ignoring case.
    pub fn parse(s: &str) -> Option<Physics> {
        match s.trim().to_ascii_lowercase().as_str() {
            "tarmac" => Some(Physics::Tarmac),
            "gravel" => Some(Physics::Gravel),
            "snow" => Some(Physics::Snow),
            _ => None,
        }
    }
}

/// The parsed `track.ini` `[INFO]`.
#[derive(Debug, Clone)]
pub struct TrackInfo {
    pub name: String,
    pub physics_raw: String,
    pub author: Option<String>,
    pub version: Option<String>,
    pub splashscreen: Option<String>,
    pub date: Option<String>,
    pub comment: Option<String>,
    pub length_km: Option<f64>,
    /// `countrycode`: an ISO code, on a few folders.
    pub country: Option<String>,
    /// `circuit=1` (ReRBR's own key, which the plugin does not know): the stage is a circuit. Its `driveline.ini` is a
    /// closed line (the last point repeats the first) and its `.trk` marks the line closed
    /// (`rbr_formats::trk::CLOSED_LINE_WORDS`, `notes/session.md`).
    pub circuit: bool,
    /// ReRBR closed courses with no timing or calls unless explicitly run with --laps.
    pub free_roam: bool,
    /// `latitude` and `longitude` (ReRBR's own keys, degrees north and east): where the stage lies, when its source says
    /// (an Assetto Corsa track's geotags).
    pub place: Option<[f64; 2]>,
    /// `weather_good` and `weather_bad` (ReRBR's own keys): the `TrackSettings.ini` sections of map 41's rows the stage's
    /// Good and Bad weathers take, where the stage's source states its own conditions (a DiRT Rally stage).
    pub weather_good: Option<String>,
    pub weather_bad: Option<String>,
    /// The whole `[INFO]` section, so unknown keys stay accessible.
    pub entries: RawEntries,
}

/// A converted stage's air (`[ReRbrAir]` of `settings.ini`): the share of the dawn and dusk valley mist (`mist`, 0 none
/// to 1 the renderer's), and the stage's north (`north`, a horizontal direction in the stage's frame), which a stage of
/// the plugin's never states. The haze's amount and colour are the weather's and the place's climate (from the
/// country), never the stage's: `fog_color`, `aerosol` and `reach`, which older stages state, are not read.
#[derive(Debug, Clone, PartialEq)]
pub struct Air {
    pub mist: Option<f32>,
    pub sky_tint: Option<f32>,
    pub north: Option<[f32; 3]>,
    /// The post grade's saturation and exposure scale (each 1 neutral, on top of the weather's), and the sun's colour as
    /// a tint of unit luminance (`saturation`, `exposure`, `sun_tint`).
    pub saturation: Option<f32>,
    pub exposure: Option<f32>,
    pub sun_tint: Option<[f32; 3]>,
    /// How many stops down a fully sunlit day is exposed under our sun lighting (`sun_stops`; the renderer's own 1.5 when absent).
    pub sun_stops: Option<f32>,
    /// A colour look-up table in `Textures.zip` (`grade`): a 32 x 256 PNG, x green, y blue * 16 + red, RGB, that the
    /// post pass applies last, to the display-coded frame; the renderer's own look when absent.
    pub grade: Option<String>,
    /// The stage's own sky, hour and date, each in place of the renderer's choice when the player names none: the cloud
    /// cover's word (`clouds`, as `viewer --clouds`), the local solar hour the drive starts at (`clock`, `HH:MM`), and
    /// the day of the year (`day`, 1 to 365).
    pub clouds: Option<String>,
    pub clock: Option<f32>,
    pub day: Option<f32>,
}

impl Air {
    /// The section of a `settings.ini`'s text.
    pub fn from_ini(text: &str) -> Option<Air> {
        Air::parse(&ini::parse(text).ok()?)
    }

    fn parse(sections: &[ini::Section]) -> Option<Air> {
        let air = find_section(sections, "ReRbrAir")?;
        let triple = |key| {
            find_entry(air, key).and_then(|v| match &decimal_floats(v)[..] {
                &[x, y, z] => Some([x as f32, y as f32, z as f32]),
                _ => None,
            })
        };
        let number = |key| find_entry(air, key).and_then(|v| v.trim().parse().ok());
        Some(Air {
            mist: number("mist"),
            sky_tint: number("sky_tint"),
            north: triple("north"),
            saturation: number("saturation"),
            exposure: number("exposure"),
            sun_tint: triple("sun_tint"),
            sun_stops: number("sun_stops"),
            grade: find_entry(air, "grade").map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()),
            clouds: find_entry(air, "clouds").map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()),
            clock: find_entry(air, "clock").and_then(|v| {
                let (h, m) = v.trim().split_once(':')?;
                Some(h.parse::<f32>().ok()? + m.parse::<f32>().ok()? / 60.0)
            }),
            day: number("day"),
        })
    }
}

impl TrackInfo {
    /// The parsed surface (`physics`).
    pub fn physics(&self) -> Option<Physics> {
        Physics::parse(&self.physics_raw)
    }

    pub(crate) fn parse(sections: &[ini::Section]) -> Option<TrackInfo> {
        let info = find_section(sections, "INFO")?;
        let get = |key: &str| find_entry(info, key).map(str::to_owned);
        let circuit = get("circuit").is_some_and(|v| v.trim() == "1");
        Some(TrackInfo {
            name: get("name").unwrap_or_default(),
            physics_raw: get("physics").unwrap_or_default(),
            author: get("author"),
            version: get("version"),
            splashscreen: get("splashscreen"),
            date: get("date"),
            comment: get("comment"),
            length_km: get("length").and_then(|l| l.parse().ok()),
            country: get("countrycode"),
            circuit,
            free_roam: circuit && get("free_roam").is_some_and(|v| v.trim() == "1"),
            place: match [get("latitude"), get("longitude")].map(|v| v.and_then(|v| v.trim().parse::<f64>().ok())) {
                [Some(lat), Some(lon)] => Some([lat, lon]),
                _ => None,
            },
            weather_good: get("weather_good").map(|w| w.trim().to_owned()).filter(|w| !w.is_empty()),
            weather_bad: get("weather_bad").map(|w| w.trim().to_owned()).filter(|w| !w.is_empty()),
            entries: info.entries.clone(),
        })
    }
}

/// The parsed `spawn.ini` `[SPAWN]`: the sixteen `m<i>` words and the three angles. Every folder in the install
/// keeps `m00..m11` identity, `m15` zero and `angleX`/`angleY` zero; the cache's start matrix and vectors carry
/// `m12/m13/m14` and `angleZ`.
#[derive(Debug, Clone)]
pub struct Spawn {
    pub matrix: [f64; 16],
    pub angles: [f64; 3],
}

impl Spawn {
    fn parse(sections: &[ini::Section]) -> Result<Spawn, String> {
        let spawn = find_section(sections, "SPAWN").ok_or("spawn.ini: no [SPAWN]")?;
        let number = |key: &str| {
            find_entry(spawn, key).and_then(|v| v.parse::<f64>().ok()).ok_or_else(|| format!("spawn.ini: bad {key}"))
        };
        let mut matrix = [0.0; 16];
        for (i, m) in matrix.iter_mut().enumerate() {
            *m = number(&format!("m{i:02}"))?;
        }
        let mut angles = [0.0; 3];
        for (angle, key) in angles.iter_mut().zip(["angleX", "angleY", "angleZ"]) {
            *angle = number(key)?;
        }
        Ok(Spawn { matrix, angles })
    }
}

/// One `driveline.ini` `K<i>` point: position, tangent, distance and the trailing word. The eighth value is zero
/// in every folder; the cache writes both `u16`s zero, so the builder only keeps the first seven.
#[derive(Debug, Clone)]
pub struct DrivelinePoint {
    pub position: [f64; 3],
    pub tangent: [f64; 3],
    pub distance: f64,
}

/// The parsed `driveline.ini`: the declared count and the points in `K<i>` index order.
#[derive(Debug, Clone)]
pub struct Driveline {
    pub count: usize,
    pub points: Vec<DrivelinePoint>,
}

impl Driveline {
    fn parse(sections: &[ini::Section]) -> Result<Driveline, String> {
        let driveline = find_section(sections, "DRIVELINE").ok_or("driveline.ini: no [DRIVELINE]")?;
        let count: usize =
            find_entry(driveline, "count").and_then(|v| v.parse().ok()).ok_or("driveline.ini: bad count")?;
        let mut points = Vec::with_capacity(count);
        for i in 0..count {
            let key = format!("K{i}");
            let value = find_entry(driveline, &key).ok_or_else(|| format!("driveline.ini: no {key}"))?;
            let numbers: Vec<f64> = value.split(',').map(|v| v.trim().parse().unwrap_or(0.0)).collect();
            if numbers.len() != 8 {
                return Err(format!("driveline.ini: {key} has {} values, want 8", numbers.len()));
            }
            points.push(DrivelinePoint {
                position: [numbers[0], numbers[1], numbers[2]],
                tangent: [numbers[3], numbers[4], numbers[5]],
                distance: numbers[6],
            });
        }
        Ok(Driveline { count, points })
    }
}

/// The parsed `settings.ini` `[SETTINGS]`.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The `sunDirection` triple, when it holds exactly three numbers.
    pub sun_direction: Option<[f64; 3]>,
    /// The whole `[SETTINGS]` section, so unknown keys stay accessible.
    pub entries: RawEntries,
    /// `[ReRbrGrass]` (ReRBR's own section, which the plugin does not know): a converted stage's grass.
    pub grass: Option<GrassFx>,
    /// `[ReRbrAir]` (ReRBR's own section): a converted stage's haze.
    pub air: Option<Air>,
}

/// A converted stage's grass (`[ReRbrGrass]` of `settings.ini`; Assetto Corsa's `[GRASS_FX]`): the grass grows on the
/// materials marked `ReRbrGrass=1`, where the ground's luminance is in range, drawn from an atlas of pieces.
#[derive(Debug, Clone, PartialEq)]
pub struct GrassFx {
    /// Let marked materials grow grass across the site, independent of the driveline.
    pub whole_track: bool,
    /// The atlas's file in `Textures.zip`; `None`: ReRBR's own blades.
    pub texture: Option<String>,
    /// The atlas's columns and rows of cells.
    pub grid: [u32; 2],
    /// The weight of the default group, the atlas's first row of cells, against the groups'.
    pub base: f32,
    /// CSP's `SHAPE_SIZE`; 0 when the stage gives none.
    pub size: f32,
    pub groups: Vec<GrassGroup>,
    /// The ground texel's linear luminance, lowest and highest, that grass grows on.
    pub luminance: [f32; 2],
    /// CSP's colour mask, `MASK_MAIN_THRESHOLD` and `MASK_RED_THRESHOLD`: how green the ground must be, and how far
    /// toward yellow and red the green may lean; `None` (stages converted before it): no colour test.
    pub mask: Option<[f32; 2]>,
    /// ReRBR's own `cover` (a PNG in `Textures.zip`, one byte a texel: 0 no grass, else grass, the value the class a
    /// converter gives) over the world rectangle `cover_rect` (`xmin, ymin, xmax, ymax`, stage axes: x and y of the
    /// `.trk`, row 0 at `ymin`); outside it there is none. `None` for both: no cover map.
    pub cover: Option<(String, [f32; 4])>,
    /// ReRBR's `tint` (a low-resolution RGB PNG in `Textures.zip` over the same `cover_rect`: the hue the grass takes
    /// from the ground under it, its brightest channel full) and `tint_mix` (0 to 1, default 0.6), how much of it.
    pub tint: Option<(String, f32)>,
    /// Its profiles from 1 (`[ReRbrGrass<n>]`, CSP's configurations as its adjustments blend them in on some meshes):
    /// this grass with the `base`, `size`, `luminance`, `mask` and group chances each gives, and no profiles.
    pub profiles: Vec<GrassFx>,
}

/// A group of atlas pieces and its weight.
#[derive(Debug, Clone, PartialEq)]
pub struct GrassGroup {
    pub chance: f32,
    pub pieces: Vec<GrassPiece>,
}

/// A piece of the atlas: `cell` (column from 1, row from 0 at the top, as CSP counts) and `size` in cells, its weight and
/// its drawn width and height in cells (`SIZE_MULT`, which overrides the default of its size).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrassPiece {
    pub cell: [u32; 2],
    pub size: [u32; 2],
    pub chance: f32,
    pub mult: [f32; 2],
}

impl GrassFx {
    fn parse(sections: &[ini::Section]) -> Option<GrassFx> {
        let grass = find_section(sections, "ReRbrGrass")?;
        let mut fx = GrassFx::parse_section(grass);
        fx.profiles = (1..)
            .map_while(|n| find_section(sections, &format!("ReRbrGrass{n}")))
            .map(|profile| fx.profile(profile))
            .collect();
        Some(fx)
    }

    /// This grass with what `section` (`[ReRbrGrass<n>]`) gives.
    fn profile(&self, section: &ini::Section) -> GrassFx {
        let given = GrassFx::parse_section(section);
        let has = |key: &str| find_entry(section, key).is_some();
        let mut groups = self.groups.clone();
        for (group, profile) in groups.iter_mut().zip(&given.groups) {
            group.chance = profile.chance;
        }
        GrassFx {
            base: if has("base") { given.base } else { self.base },
            size: if has("size") { given.size } else { self.size },
            luminance: if has("luminance") { given.luminance } else { self.luminance },
            mask: given.mask.or(self.mask),
            groups,
            profiles: Vec::new(),
            ..self.clone()
        }
    }

    fn parse_section(grass: &ini::Section) -> GrassFx {
        let number =
            |key: &str, default: f32| find_entry(grass, key).and_then(|v| v.trim().parse().ok()).unwrap_or(default);
        let list = |key: &str| -> Vec<f32> {
            find_entry(grass, key)
                .map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect())
                .unwrap_or_default()
        };
        let grid = match list("grid")[..] {
            [x, y] if x >= 1.0 && y >= 1.0 => [x as u32, y as u32],
            _ => [1, 1],
        };
        let luminance = match list("luminance")[..] {
            [low, high] => [low, high],
            _ => [0.0, f32::INFINITY],
        };
        let mask = match list("mask")[..] {
            [main, red] => Some([main, red]),
            _ => None,
        };
        let groups = (0..)
            .map_while(|n| find_entry(grass, &format!("group{n}")).map(|_| n))
            .map(|n| GrassGroup {
                chance: number(&format!("group{n}"), 0.0),
                pieces: (0..)
                    .map_while(|m| {
                        (!list(&format!("group{n}_piece{m}")).is_empty()).then(|| list(&format!("group{n}_piece{m}")))
                    })
                    .filter_map(|p| match p[..] {
                        [x, y, w, h, chance, ref mult @ ..] if x >= 1.0 && y >= 0.0 && w >= 1.0 && h >= 1.0 => {
                            let mult = if let [a, b] = mult[..] { [a, b] } else { [w, h] };
                            Some(GrassPiece { cell: [x as u32, y as u32], size: [w as u32, h as u32], chance, mult })
                        }
                        _ => None,
                    })
                    .collect(),
            })
            .collect();
        GrassFx {
            whole_track: find_entry(grass, "whole_track").map(str::trim) == Some("1"),
            texture: find_entry(grass, "texture").map(str::to_owned).filter(|t| !t.is_empty()),
            grid,
            base: number("base", 1.0),
            size: number("size", 0.0),
            groups,
            luminance,
            mask,
            cover: find_entry(grass, "cover")
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .zip(match list("cover_rect")[..] {
                    [x0, y0, x1, y1] if x1 > x0 && y1 > y0 => Some([x0, y0, x1, y1]),
                    _ => None,
                })
                .map(|(c, rect)| (c.to_owned(), rect)),
            tint: find_entry(grass, "tint")
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(|t| (t.to_owned(), number("tint_mix", 0.6).clamp(0.0, 1.0))),
            profiles: Vec::new(),
        }
    }
}

impl Settings {
    fn parse(sections: &[ini::Section]) -> Result<Settings, String> {
        let settings = find_section(sections, "SETTINGS").ok_or("settings.ini: no [SETTINGS]")?;
        let sun_direction = find_entry(settings, "sunDirection").and_then(|v| match &decimal_floats(v)[..] {
            &[x, y, z] => Some([x, y, z]),
            _ => None,
        });
        Ok(Settings {
            sun_direction,
            entries: settings.entries.clone(),
            grass: GrassFx::parse(sections),
            air: Air::parse(sections),
        })
    }
}

/// One parsed `objectlist.ini` `[Object_<i>]` placement.
#[derive(Debug, Clone)]
pub struct Object {
    pub index: usize,
    pub file: String,
    pub xform: String,
    pub clone_count: Option<u32>,
    pub lod_in: Option<f64>,
    /// `LODOut` with its decimal comma (`2679,576`).
    pub lod_out: Option<f64>,
    pub visible: Option<bool>,
    pub draw_instanced: Option<bool>,
    pub moveable: Option<bool>,
    pub shadow_caster: Option<bool>,
    /// `CollisionModel`: 0 none, -1 unknown, 2 collision (one `(3,0x16)` mesh per such object in `trk.trk`).
    pub collision_model: Option<i32>,
    /// `CollisionOnly=1` (ReRBR's own key, which the plugin does not know): a `Visible=0`, `CollisionModel=0` object
    /// whose faces still go to `col.col`, for a collision mesh that is never drawn (converted stages).
    pub collision_only: bool,
    /// `SunCascades=0` (ReRBR's own key): the object casts no shadow into the sun's near cascades, only into its far
    /// layer (converted stages' trees back from the road, whose foliage filled the cascades). Absent: it casts.
    pub sun_cascades: bool,
    /// `ReRbrInstanced=1` (ReRBR's own key): the renderer stores the mesh once and draws each placement as an instance.
    /// Absent: the placements are expanded into world-space vertices.
    pub instanced: bool,
    /// `colBox` as the plugin reads it ([`scan_col_box`]): `0,15, 1, 0,15` is (0, 15, 1).
    pub col_box: Option<[f32; 3]>,
    /// The whole section, so unknown keys stay accessible.
    pub entries: RawEntries,
}

/// `sscanf(value, "%f, %f, %f")` in the C locale: three numbers, each followed by a comma right after it, white
/// space free. `colBox=0,15, 1, 0,15` therefore reads (0, 15, 1) - the decimal commas are separators. `None` when
/// fewer than three read (the plugin then takes the mesh's bounding box).
pub fn scan_col_box(s: &str) -> Option<[f32; 3]> {
    let mut rest = s;
    let mut out = [0.0f32; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        if i > 0 {
            rest = rest.strip_prefix(',')?;
        }
        let rest_trimmed = rest.trim_start();
        let end = float_prefix(rest_trimmed)?;
        *slot = rest_trimmed[..end].parse().ok()?;
        rest = &rest_trimmed[end..];
    }
    Some(out)
}

/// `sscanf(s, "%f")` in the C locale, as the plugin reads `LODIn` and `LODOut`: `2679,576` is 2679.
pub fn scan_float(s: &str) -> Option<f32> {
    let s = s.trim_start();
    s[..float_prefix(s)?].parse().ok()
}

/// The length of the longest `[+-]digits[.digits][e[+-]digits]` prefix of `s`.
fn float_prefix(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let digits = |from: usize| b[from.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let int = digits(i);
    i += int;
    let mut frac = 0;
    if b.get(i) == Some(&b'.') {
        frac = digits(i + 1);
        if int > 0 || frac > 0 {
            i += 1 + frac;
        }
    }
    if int + frac == 0 {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        let exp = digits(i + 1 + sign);
        if exp > 0 {
            i += 1 + sign + exp;
        }
    }
    Some(i)
}

impl Object {
    fn flag(entries: &ini::Section, key: &str) -> Option<bool> {
        match find_entry(entries, key)? {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    fn parse(index: usize, section: &ini::Section) -> Object {
        let col_box = find_entry(section, "colBox").and_then(scan_col_box);
        Object {
            index,
            file: find_entry(section, "file").unwrap_or_default().to_owned(),
            xform: find_entry(section, "xform").unwrap_or_default().to_owned(),
            clone_count: find_entry(section, "cloneCount").and_then(|v| v.parse().ok()),
            lod_in: find_entry(section, "LODIn").and_then(scan_float).map(f64::from),
            lod_out: find_entry(section, "LODOut").and_then(scan_float).map(f64::from),
            visible: Self::flag(section, "Visible"),
            draw_instanced: Self::flag(section, "DrawInstanced"),
            moveable: Self::flag(section, "Moveable"),
            shadow_caster: Self::flag(section, "ShadowCaster"),
            collision_model: find_entry(section, "CollisionModel").and_then(|v| v.parse().ok()),
            collision_only: Self::flag(section, "CollisionOnly") == Some(true),
            sun_cascades: Self::flag(section, "SunCascades") != Some(false),
            instanced: Self::flag(section, "ReRbrInstanced") == Some(true),
            col_box,
            entries: section.entries.clone(),
        }
    }

    fn parse_all(sections: &[ini::Section]) -> Result<Vec<Object>, String> {
        let objects = find_section(sections, "OBJECTS").ok_or("objectlist.ini: no [OBJECTS]")?;
        let count: usize =
            find_entry(objects, "count").and_then(|v| v.parse().ok()).ok_or("objectlist.ini: bad count")?;
        // By lowercase name, the first of a name as `find_section` takes it: a search per object was quadratic
        // (Finland's 4.2 s, `notes/btb.md` "Load phases").
        let mut by_name = std::collections::HashMap::new();
        for s in sections {
            by_name.entry(s.name.to_ascii_lowercase()).or_insert(s);
        }
        (0..count)
            .map(|i| {
                by_name
                    .get(&format!("object_{i}"))
                    .map(|s| Self::parse(i, s))
                    .ok_or_else(|| format!("objectlist.ini: no [Object_{i}]"))
            })
            .collect()
    }
}

/// One `materials.ini` material section: the parsed lighting numbers plus every raw entry.
#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    /// `effectName` (`BTB_Diffuse`, `BTB_DiffuseSpecular`, `BTB_DiffuseVertLerp`, ...).
    pub effect: Option<String>,
    /// `techniqueName` (`Default`, `DefaultUp`, `Transparent`, `TransparentUp`).
    pub technique: Option<String>,
    /// `ambient` floats (`0.4,0.4,0.4,1.0` in every folder).
    pub ambient: Vec<f64>,
    /// `SpecularPower` with its decimal comma (`2,7` reads 2.7).
    pub specular_power: Option<f64>,
    /// `SpecularColor` with decimal commas (`0,4235294,0,4078431,0,2156863` reads 0.4235294, ...).
    pub specular_color: Vec<f64>,
    /// The whole section, so texture paths (`diffuseTexture`, `secondDiffuseTexture`, `normalTexture`, ...,
    /// absolute author paths the game never reads) and unknown keys stay accessible.
    pub entries: RawEntries,
}

impl Material {
    /// The first `*Texture` entry named `key`.
    pub fn texture(&self, key: &str) -> Option<&str> {
        self.entry(key)
    }

    /// The first entry named `key`, ignoring case.
    pub fn entry(&self, key: &str) -> Option<&str> {
        self.entries.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }
}

/// The parsed `materials.ini`: the `MAT_<i>` names in order and their sections.
#[derive(Debug, Clone)]
pub struct Materials {
    pub names: Vec<String>,
    pub sections: Vec<Material>,
}

impl Materials {
    fn parse(sections: &[ini::Section]) -> Result<Materials, String> {
        let materials = find_section(sections, "MATERIALS").ok_or("materials.ini: no [MATERIALS]")?;
        let count: usize =
            find_entry(materials, "count").and_then(|v| v.parse().ok()).ok_or("materials.ini: bad count")?;
        let mut names = Vec::with_capacity(count);
        for i in 0..count {
            names.push(
                find_entry(materials, &format!("MAT_{i}"))
                    .map(str::to_owned)
                    .ok_or_else(|| format!("materials.ini: no MAT_{i}"))?,
            );
        }
        let sections = names
            .iter()
            .map(|name| {
                find_section(sections, name)
                    .map(|s| Material {
                        name: name.clone(),
                        effect: find_entry(s, "effectName").map(str::to_owned),
                        technique: find_entry(s, "techniqueName").map(str::to_owned),
                        ambient: find_entry(s, "ambient").map(decimal_floats).unwrap_or_default(),
                        specular_power: find_entry(s, "SpecularPower").and_then(decimal_float),
                        specular_color: find_entry(s, "SpecularColor").map(decimal_floats).unwrap_or_default(),
                        entries: s.entries.clone(),
                    })
                    .ok_or_else(|| format!("materials.ini: no [{name}]"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Materials { names, sections })
    }
}

/// The parsed `mat.ini` `[MAP<i>]` grids: `[MAPS]` count maps of 256 cells in `data0..data15` row order. A missing
/// `[MAP<i>]` section (the `69[MAP1]` missing-newline quirk) or a missing `data<j>` row reads all zeros.
#[derive(Debug, Clone, Default)]
pub struct SurfaceMaps {
    pub count: usize,
    pub maps: Vec<[u8; 256]>,
    /// The maps in damp and in wet weather: ReRBR's own `damp<j>` and `wet<j>` rows (converted stages; the plugin
    /// does not know them), a missing row the `data<j>` row's cells.
    pub damp: Vec<[u8; 256]>,
    pub wet: Vec<[u8; 256]>,
    /// Each map's `texture=` path (the author's, absolute); `None` for a missing section or key.
    pub textures: Vec<Option<String>>,
}

impl SurfaceMaps {
    fn parse(sections: &[ini::Section]) -> Result<SurfaceMaps, String> {
        let header = find_section(sections, "MAPS").ok_or("mat.ini: no [MAPS]")?;
        let count: usize = find_entry(header, "count").and_then(|v| v.parse().ok()).ok_or("mat.ini: bad count")?;
        let mut out = SurfaceMaps { count, ..SurfaceMaps::default() };
        for i in 0..count {
            let map = find_section(sections, &format!("MAP{i}"));
            out.textures.push(map.and_then(|m| find_entry(m, "texture")).map(str::to_owned));
            let rows = |prefix: &str, under: [u8; 256]| {
                let mut cells = under;
                for row in 0..16 {
                    if let Some(value) = map.and_then(|m| find_entry(m, &format!("{prefix}{row}"))) {
                        cells[row * 16..(row + 1) * 16].copy_from_slice(&data_cells(value));
                    }
                }
                cells
            };
            let dry = rows("data", [0; 256]);
            out.maps.push(dry);
            out.damp.push(rows("damp", dry));
            out.wet.push(rows("wet", dry));
        }
        Ok(out)
    }
}

/// One `pacenotes.ini` `[P<i>]` note.
#[derive(Debug, Clone)]
pub struct PaceNote {
    /// The note call id.
    pub tag: u32,
    /// The driveline distance in metres.
    pub distance: f64,
    /// The note flags.
    pub flag: u32,
}

/// The parsed `pacenotes.ini` ([`rbr_formats::pacenote::notes::raw`]): the first `count` notes in file order.
#[derive(Debug, Clone)]
pub struct PaceNotes {
    pub notes: Vec<PaceNote>,
}

impl PaceNotes {
    fn parse(sections: &[ini::Section]) -> Result<PaceNotes, String> {
        let notes = rbr_formats::pacenote::notes::raw(sections).map_err(|e| format!("pacenotes.ini: {e}"))?;
        Ok(PaceNotes {
            notes: notes.into_iter().map(|(tag, flag, distance)| PaceNote { tag, distance, flag }).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_grass_section_reads_its_atlas_groups_and_luminance() {
        let ini =
            "[SETTINGS]\nsunDirection=0,-1,0\n\n[ReRbrGrass]\ntexture=a.dds\ngrid=8, 3\nbase=4\nluminance=0.005,0.25\n\
                   group0=0\ngroup1=2\ngroup1_piece0=1,1,1,1,1\ngroup1_piece1=4,1,2,2,0.5,0.6,1.5\nsize=6.5\nmask=0.3,0.01\n";
        let grass = GrassFx::parse(&rbr_formats::ini::parse(ini).unwrap()).unwrap();
        assert_eq!(
            (grass.texture.as_deref(), grass.grid, grass.base, grass.luminance, grass.size),
            (Some("a.dds"), [8, 3], 4.0, [0.005, 0.25], 6.5)
        );
        assert_eq!((grass.groups.len(), grass.mask), (2, Some([0.3, 0.01])));
        assert!(grass.groups[0].pieces.is_empty() && grass.groups[1].chance == 2.0);
        // A piece without `SIZE_MULT` is drawn its size in cells.
        assert_eq!(grass.groups[1].pieces[0], GrassPiece { cell: [1, 1], size: [1, 1], chance: 1.0, mult: [1.0, 1.0] });
        assert_eq!(grass.groups[1].pieces[1], GrassPiece { cell: [4, 1], size: [2, 2], chance: 0.5, mult: [0.6, 1.5] });
        assert!(GrassFx::parse(&rbr_formats::ini::parse("[SETTINGS]\n").unwrap()).is_none());
        assert!(!grass.whole_track);
        let full = format!("{ini}whole_track=1\n[ReRbrGrass1]\nbase=2\n");
        let full = GrassFx::parse(&rbr_formats::ini::parse(&full).unwrap()).unwrap();
        assert!(full.whole_track && full.profiles[0].whole_track);
        assert_eq!(grass.cover, None);
        let covered = format!("{ini}cover=c.png\ncover_rect=-10,-20,30,40\n");
        let covered = GrassFx::parse(&rbr_formats::ini::parse(&covered).unwrap()).unwrap();
        assert_eq!(covered.cover, Some(("c.png".to_owned(), [-10.0, -20.0, 30.0, 40.0])));
        // Without its rectangle the cover is not one.
        let bare = GrassFx::parse(&rbr_formats::ini::parse(&format!("{ini}cover=c.png\n")).unwrap()).unwrap();
        assert_eq!(bare.cover, None);
        assert_eq!(covered.tint, None);
        let tinted = format!("{ini}tint=t.png\ntint_mix=0.4\n");
        assert_eq!(
            GrassFx::parse(&rbr_formats::ini::parse(&tinted).unwrap()).unwrap().tint,
            Some(("t.png".to_owned(), 0.4))
        );
        // A profile gives its numbers and keeps the rest.
        let ini = format!("{ini}\n[ReRbrGrass1]\nbase=1\nmask=-0.05,0.01\ngroup0=0\ngroup1=0.5\n");
        let grass = GrassFx::parse(&rbr_formats::ini::parse(&ini).unwrap()).unwrap();
        let profile = &grass.profiles[..];
        assert_eq!(
            (profile.len(), profile[0].base, profile[0].size, profile[0].mask),
            (1, 1.0, 6.5, Some([-0.05, 0.01]))
        );
        assert_eq!((profile[0].groups[1].chance, profile[0].groups[1].pieces.len()), (0.5, 2));
    }

    use super::*;

    #[test]
    fn the_info_section_reads_the_stages_own_weathers() {
        let info = |text: &str| TrackInfo::parse(&rbr_formats::ini::parse(text).unwrap()).unwrap();
        let own = info("[INFO]\nname=a\nweather_good=41M_hazy_clear\nweather_bad= \n");
        assert_eq!((own.weather_good.as_deref(), own.weather_bad), (Some("41M_hazy_clear"), None));
    }

    #[test]
    fn the_info_section_reads_the_place_when_both_coordinates_are_given() {
        let place = |text: &str| TrackInfo::parse(&rbr_formats::ini::parse(text).unwrap()).unwrap().place;
        assert_eq!(place("[INFO]\nname=a\nlatitude=37.9033\nlongitude=-104.8217\n"), Some([37.9033, -104.8217]));
        assert_eq!(place("[INFO]\nname=a\nlatitude=37.9\n"), None);
    }

    #[test]
    fn the_air_section_reads_the_mist_and_north() {
        let ini = "[SETTINGS]\nsunDirection=0,-1,0\n\n[ReRbrAir]\nfog_color=0.7, 0.6, 0.5\naerosol=0.3\nreach=20\nmist=0.5\nsky_tint=0.4\nnorth=0, 0, 1\nsaturation=0.75\nexposure=1.1\nsun_tint=1.1, 1.0, 0.8\nsun_stops=0\ngrade=g.png\nclouds=partly\nclock=14:30\nday=290\n";
        let air = Air::parse(&rbr_formats::ini::parse(ini).unwrap()).unwrap();
        assert_eq!(air.mist, Some(0.5));
        assert_eq!((air.sky_tint, air.north), (Some(0.4), Some([0.0, 0.0, 1.0])));
        assert_eq!((air.saturation, air.exposure, air.sun_tint), (Some(0.75), Some(1.1), Some([1.1, 1.0, 0.8])));
        assert_eq!(air.sun_stops, Some(0.0));
        assert_eq!(air.grade.as_deref(), Some("g.png"));
        assert_eq!((air.clouds.as_deref(), air.clock, air.day), (Some("partly"), Some(14.5), Some(290.0)));
        assert!(Air::parse(&rbr_formats::ini::parse("[SETTINGS]\n").unwrap()).is_none());
    }

    #[test]
    fn a_folder_of_stages_and_an_rsf_install_list_the_same_stage_folders() {
        let root = std::env::temp_dir().join(format!("rbr-btb-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let tracks = root.join("RX_CONTENT/Tracks");
        for name in ["B", "A"] {
            std::fs::create_dir_all(tracks.join(name)).unwrap();
            std::fs::write(tracks.join(name).join("track.ini"), "[INFO]\nname=x\n").unwrap();
        }
        std::fs::write(tracks.join("stray.txt"), "").unwrap();
        let names = |found: Vec<Result<Track, (PathBuf, String)>>| -> Vec<PathBuf> {
            found.into_iter().map(|t| t.map_or_else(|(f, _)| f, |t| t.folder)).collect()
        };
        assert_eq!(names(scan(&root)), [tracks.join("A"), tracks.join("B")]);
        assert_eq!(names(scan_dir(&tracks)), names(scan(&root)));
        assert!(scan_dir(&root.join("missing")).is_empty());
        assert!(scan(&root.join("missing")).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn decimal_commas_and_points_read_as_floats() {
        assert_eq!(decimal_floats("2679,576"), vec![2679.576]);
        assert_eq!(decimal_floats("0,4235294,0,4078431,0,2156863"), vec![0.4235294, 0.4078431, 0.2156863]);
        assert_eq!(decimal_floats("-0.843359,-0.503774,0.186968"), vec![-0.843359, -0.503774, 0.186968]);
        assert_eq!(decimal_floats("2,7"), vec![2.7]);
        assert_eq!(decimal_floats("16"), vec![16.0]);
        assert!(decimal_floats("").is_empty());
        assert_eq!(decimal_float("2679,576"), Some(2679.576));
        assert_eq!(decimal_float("2"), Some(2.0));
        assert_eq!(decimal_float("0,15, 1"), None);
        assert_eq!(scan_float("2679,576"), Some(2679.0));
        assert_eq!(scan_float(" 12.5"), Some(12.5));
    }

    #[test]
    fn data_rows_read_atoi_style() {
        let cells = data_cells("69 69 69[MAP1]");
        assert_eq!(cells[..3], [69, 69, 69]);
        assert_eq!(data_cells("[MAP15] 45")[..2], [0, 45]);
        assert_eq!(data_cells("34[MAP110]")[0], 34);
        assert_eq!(data_cells(""), [0; 16]);
        let cells = data_cells("1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17");
        assert_eq!(cells, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
        assert_eq!(data_cells("-3")[0], 253);
    }

    #[test]
    fn glued_section_headers_are_not_sections() {
        // `data15=...69[MAP1]` (no newline): `[MAP1]` is not a section, the row keeps its 69.
        let sections = ini::parse("[MAPS]\ncount=2\n[MAP0]\ndata0=1\ndata15=69 69[MAP1]\ntexture=x\n").unwrap();
        assert_eq!(sections.len(), 2);
        let maps = SurfaceMaps::parse(&sections).unwrap();
        assert_eq!(maps.count, 2);
        assert_eq!(&maps.maps[0][240..], &[69, 69, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..]);
        assert_eq!(maps.maps[1], [0u8; 256]);
    }

    #[test]
    fn damp_and_wet_rows_default_to_the_dry_ones() {
        let sections = ini::parse("[MAPS]\ncount=1\n[MAP0]\ndata0=37 37\ndata1=1\ndamp0=38 38\nwet1=3\n").unwrap();
        let maps = SurfaceMaps::parse(&sections).unwrap();
        assert_eq!([maps.maps[0][0], maps.maps[0][1], maps.maps[0][16]], [37, 37, 1]);
        assert_eq!([maps.damp[0][0], maps.damp[0][1], maps.damp[0][16]], [38, 38, 1]);
        assert_eq!([maps.wet[0][0], maps.wet[0][1], maps.wet[0][16]], [37, 37, 3]);
    }

    #[test]
    fn first_section_and_first_key_win() {
        let sections = ini::parse("[MAPS]\ncount=1\n[MAP0]\ndata0=1 1\ndata0=2 2\n[MAP0]\ndata0=3 3\n").unwrap();
        let maps = SurfaceMaps::parse(&sections).unwrap();
        assert_eq!(maps.maps[0][0], 1);
    }

    #[test]
    fn ini_sections_are_first_match_case_insensitive() {
        let sections = ini::parse("[SpAwN]\nM00=1\n").unwrap();
        assert!(find_section(&sections, "spawn").is_some());
        assert_eq!(find_entry(&sections[0], "m00"), Some("1"));
    }

    #[test]
    fn pace_notes_stop_at_count() {
        let sections = ini::parse(
            "[PACENOTES]\ncount=1\n[P0]\ntype=21\ndistance=204.0017\nflag=0\n[P1]\ntype=13\ndistance=1\nflag=0\n",
        )
        .unwrap();
        let notes = PaceNotes::parse(&sections).unwrap();
        assert_eq!(notes.notes.len(), 1);
        assert_eq!((notes.notes[0].tag, notes.notes[0].flag), (21, 0));
        assert!((notes.notes[0].distance - 204.0017).abs() < 1e-9);
    }

    #[test]
    fn col_box_reads_like_sscanf() {
        assert_eq!(scan_col_box("0,15, 1, 0,15"), Some([0.0, 15.0, 1.0]));
        assert_eq!(scan_col_box("0.3, 3, 0.3"), Some([0.3, 3.0, 0.3]));
        assert_eq!(scan_col_box("1e1, 2 , 3"), None);
        assert_eq!(scan_col_box("1, 2"), None);
        let section =
            ini::Section { name: "Object_0".into(), entries: vec![("colBox".into(), "0,15, 1, 0,15".into())] };
        assert_eq!(Object::parse(0, &section).col_box, Some([0.0, 15.0, 1.0]));
    }

    #[test]
    fn objects_cast_into_the_sun_cascades_unless_told_not_to() {
        let object = |entries: &[(&str, &str)]| {
            let entries = entries.iter().map(|&(k, v)| (k.into(), v.into())).collect();
            Object::parse(0, &ini::Section { name: "Object_0".into(), entries })
        };
        // Every retail BTB object writes `ShadowCaster=0`, and casts: only ReRBR's own key leaves the cascades.
        assert!(object(&[("ShadowCaster", "0")]).sun_cascades);
        assert!(object(&[("SunCascades", "1")]).sun_cascades);
        assert!(!object(&[("SunCascades", "0")]).sun_cascades);
    }

    #[test]
    fn objects_are_instanced_only_when_they_ask() {
        let object = |entries: &[(&str, &str)]| {
            let entries = entries.iter().map(|&(k, v)| (k.into(), v.into())).collect();
            Object::parse(0, &ini::Section { name: "Object_0".into(), entries })
        };
        // BTB's own `DrawInstanced` (community stages set it) is not the key.
        assert!(!object(&[("DrawInstanced", "1")]).instanced);
        assert!(!object(&[]).instanced);
        assert!(!object(&[("ReRbrInstanced", "0")]).instanced);
        assert!(object(&[("ReRbrInstanced", "1")]).instanced);
    }
}

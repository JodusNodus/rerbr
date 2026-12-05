//! Loads one stage from `Maps/` into plain CPU data: meshes to draw, and the textures they use.
//!
//! Everything is read through `rbr-formats`: the `.lbs` file (geometry, object lanes, sky dome, clouds),
//! the stage `.ini` texture list, `TextureFilenameMap.dat`, the `*_textures.rbz` archives and their
//! `.dds` files. [`load`] reads the geometry and the texture names. [`Stage::load_textures`] reads the
//! texture files for one [`Selection`] of weather and wear, so the same geometry can be checked against
//! every selection.
//!
//! Each draw carries its render state ([`DrawState`]): which textures, the address modes, the second
//! texture blend, the alpha test, culling and depth. Sources are in `notes/formats.md` "Shaders and vertex layouts".
//! The texture chain: `notes/formats.md` "Stage geometry" and `notes/formats.md` "Textures and sprites".

use crate::atmosphere::Atmosphere;
use glam::{Vec2, Vec3};
use rbr_formats::{ini, lbs, stage_files, stage_textures, trk};
use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::particles::ground::Ground;
pub use crate::puddles::Roads;

mod btb;
mod mesh;
pub mod placed;
mod textures;

use mesh::{
    block_mesh, camera_mesh, cell_bounds, face_mesh, interactive_mesh, object_mesh, sky_fields, start_pose, water_mesh,
};
use textures::{texture_name, texture_names};

pub use mesh::{
    Address, Bounds, Draw, DrawState, FaceRole, Highlight, Image, Layer, Layers, Light, Lod, Mesh, NormalMap, Shade,
    Sheen, StageTexture, Surface, Vertex, CLOSE_DISTANCE, LOD_BAND, LOD_DISTANCE, MIP_MAP_BIAS,
};
pub use placed::Placed;

/// Flat RGBA fill for water while its retail texture keys remain unresolved. This is a viewer stand-in,
/// not the game's water texture.
pub const WATER_STAND_IN: [u8; 4] = [64, 150, 184, 112];

/// The stage `viewer` opens when none is named.
pub const DEFAULT_STAGE: &str = "track-10_O";

/// Object items' alpha test: texels with `alpha <= OBJECT_ALPHA_REF / 255` are dropped (`alpha > 60/255`
/// passes, `notes/formats.md` "Shaders and vertex layouts", object lanes).
pub const OBJECT_ALPHA_REF: u8 = 60;
/// First runtime handle assigned to the `(1,6)` visibility records.
pub const INTERACTIVE_HANDLE_BASE: u32 = 0x9c40;

/// Weather folder of the stage textures (`<track>_textures\<weather>\`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Weather {
    #[default]
    Dry,
    Damp,
    Wet,
}

impl Weather {
    pub const ALL: [Weather; 3] = [Weather::Dry, Weather::Damp, Weather::Wet];

    pub fn as_str(self) -> &'static str {
        match self {
            Weather::Dry => "dry",
            Weather::Damp => "damp",
            Weather::Wet => "wet",
        }
    }

    /// How wet the stage is: 0 dry, 0.5 damp, 1 wet (ours).
    pub fn wetness(self) -> f32 {
        match self {
            Weather::Dry => 0.0,
            Weather::Damp => 0.5,
            Weather::Wet => 1.0,
        }
    }

    /// Parses `dry`, `damp` or `wet` (any case).
    pub fn parse(text: &str) -> Option<Weather> {
        Weather::ALL.into_iter().find(|w| w.as_str().eq_ignore_ascii_case(text))
    }

    /// The weather folders a texture is read from, in order: this one, then the drier ones. Ours: the install lacks
    /// some `damp` and `wet` folders and files (the Arctic and Australia stages, track-4 and the stage and yard maps
    /// 71 to 89), and the reconstructed loader has no fallback. The game does not ask for them there: the season table
    /// gives wetness 0 to every row of those maps (`notes/gameplay.md` "Weather"; `tests/stage_data.rs` checks it). So a snow
    /// stage with only its `dry` set uses that set in every weather, and a `wet` request on a stage with only a `damp`
    /// set uses the `damp` one.
    pub fn fallbacks(self) -> &'static [Weather] {
        match self {
            Weather::Dry => &[Weather::Dry],
            Weather::Damp => &[Weather::Damp, Weather::Dry],
            Weather::Wet => &[Weather::Wet, Weather::Damp, Weather::Dry],
        }
    }
}

/// Wear folder of the ground textures (`<track>_textures\<weather>\<wear>\`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Wear {
    #[default]
    New,
    Normal,
    Worn,
}

impl Wear {
    pub const ALL: [Wear; 3] = [Wear::New, Wear::Normal, Wear::Worn];

    pub fn as_str(self) -> &'static str {
        match self {
            Wear::New => "new",
            Wear::Normal => "normal",
            Wear::Worn => "worn",
        }
    }

    /// Parses `new`, `normal` or `worn` (any case).
    pub fn parse(text: &str) -> Option<Wear> {
        Wear::ALL.into_iter().find(|w| w.as_str().eq_ignore_ascii_case(text))
    }
}

/// The weather and wear whose texture folders are read, and the weather row's sky (`None`: picked by the weather).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub weather: Weather,
    pub wear: Wear,
    pub sky: Option<Sky>,
}

/// A season row's sky words (`viewer --sky`, the launcher's weather row): with the stage's map and letter they name its
/// `TrackSettings.ini` section (`rsf::WeatherRow`), its sun, light, clouds and fog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sky {
    /// The map and track letter the section was named by.
    pub map: u32,
    pub letter: u32,
    pub cloud_letter: u32,
    pub preset: u32,
    pub cloud: u32,
}

impl Sky {
    /// The words of a section name such as `21O_E_heavyfog_heavycloud`.
    pub fn parse(section: &str) -> Option<Sky> {
        let id = section.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
        let row = rbr_formats::rsf::WeatherRow::parse(id, section)?;
        Some(Sky { map: id, letter: row.letter, cloud_letter: row.cloud_letter, preset: row.preset, cloud: row.cloud })
    }

    /// The section it was parsed from, for a stage that takes its sky from another map (a BTB stage's, `sky_map`): the
    /// stage's own name has a letter of its own.
    pub fn named(self) -> Option<String> {
        rbr_formats::rsf::WeatherRow::section_name(self.map, self.letter, self.cloud_letter, self.preset, self.cloud)
    }

    /// The section it names for stage `name` (`track-21_O`).
    pub fn section(self, name: &str) -> Option<String> {
        let (map, letter) = stage_files::parts(name)?;
        let letter = rbr_formats::rsf::LETTERS.iter().position(|&l| l == letter)? as u32;
        rbr_formats::rsf::WeatherRow::section_name(map, letter, self.cloud_letter, self.preset, self.cloud)
    }
}

/// Which texture source a reference uses: the stage, global clouds, a car's own textures
/// (`Cars\<car>\textures`, loaded by [`crate::car`]), a stage shadow stream, or a renderer-only fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextureSet {
    Stage,
    Clouds,
    Car,
    /// A stage shadow stream (`ShadowTexture<N>`), a single-channel light map.
    Shadow,
    /// The renderer's flat water fill; not a retail texture.
    WaterStandIn,
    /// A stage specular map (`SpecularTexture<N>`), for slots 6 and 8.
    Specular,
    /// A stage character's texture (`SGS\textures`, loaded by [`crate::characters`]).
    Character,
    /// A fence texture (`Textures/fence.dat`, named by the stage's `.fnc`; [`crate::fences`]).
    Fence,
}

/// A texture index in one of the texture sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextureRef {
    pub set: TextureSet,
    pub index: u32,
}

impl TextureRef {
    fn stage(index: u32) -> TextureRef {
        TextureRef { set: TextureSet::Stage, index }
    }

    fn clouds(index: u32) -> TextureRef {
        TextureRef { set: TextureSet::Clouds, index }
    }

    fn shadow(index: u32) -> TextureRef {
        TextureRef { set: TextureSet::Shadow, index }
    }

    fn specular(index: u32) -> TextureRef {
        TextureRef { set: TextureSet::Specular, index }
    }

    fn water_stand_in() -> TextureRef {
        TextureRef { set: TextureSet::WaterStandIn, index: 0 }
    }
}

/// Where a mesh is placed: at its stored position, or moved with the camera. The global clouds are drawn
/// at infinity with the view's rotation only, so they never move with the camera's position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    World,
    Camera,
}

/// A loaded stage: its meshes, the texture names it uses, and (after [`Stage::load_textures`]) the
/// texture files for one selection.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub name: String,
    /// Weather and wear: picks the global sky and the texture folders.
    pub selection: Selection,
    /// Sorted by layer: sky, solid, then blended (drawn in this order).
    pub meshes: Vec<Mesh>,
    /// A BTB stage's instanced placements (`ReRbrInstanced`): drawn after the solid meshes, with their own draws
    /// ([`Stage::draws`] counts them with the meshes').
    pub placed: Placed,
    /// `(1,6)` interactive objects expanded once per visibility record. Their vertices stay in object space so the
    /// viewer can replace the load placement with a live solid pose.
    pub interactive: Vec<InteractiveInstance>,
    /// Track name, file name and ground flag of each texture a draw uses.
    pub texture_names: BTreeMap<TextureRef, TextureName>,
    /// Texture files for `selection`, from [`Stage::load_textures`].
    pub textures: BTreeMap<TextureRef, StageTexture>,
    /// `Textures\start_clock_digits.dds` when a draw shows the start board's clock face ([`crate::start_board`]),
    /// from [`Stage::load_textures`].
    pub start_digits: Option<Vec<u8>>,
    /// The off-road ground is snow's ([`crate::puddles::mark_ground`]); the grass field leaves it bare.
    pub snow_ground: bool,
    /// A converted stage's grass (Assetto Corsa's `[GRASS_FX]`), grown on its marked materials in place of the grass
    /// field's choice by colour ([`crate::grass`]).
    pub grass_fx: Option<GrassFx>,
    /// The collision ground for `selection` (`.col`, and the `.mat` entry for its weather), when marking the surfaces
    /// built it ([`load`] in the wet, [`Stage::mark_surfaces`]), for the particles to take rather than build again
    /// ([`crate::particles::Drawn::load`]).
    pub collision: Option<Arc<Ground>>,
    /// The car start location, if the stage has one.
    pub start: Option<Pose>,
    /// The light and haze (`Maps/TrackSettings.ini`), a renderer choice of section (`atmosphere`).
    pub atmosphere: Atmosphere,
    /// The driveline's points (`.trk`), in stage space; empty without one. Ours: the renderer bakes its reflection
    /// probes along it (`renderer::probes`).
    pub driveline: Vec<Vec3>,
    /// Where the road is, where the collision surfaces do not tell it from the ground about it (a BTB stage's): only
    /// that ground takes the wet film. `None`: the surfaces tell.
    pub roads: Option<Roads>,
    pub report: LoadReport,
}

/// A converted stage's grass: its settings, its atlas's texture, where the stage ships one, and the triangles it grows
/// nowhere under.
#[derive(Debug, Clone, PartialEq)]
pub struct GrassFx {
    pub settings: rbr_btb::track::GrassFx,
    pub texture: Option<TextureRef>,
    pub occluders: Vec<GrassOccluder>,
    /// Where it grows at all, where the stage ships a cover map ([`rbr_btb::track::GrassFx::cover`]).
    pub cover: Option<Arc<Cover>>,
}

/// A converted stage's cover map: a byte a texel over a world rectangle, 0 where no grass grows.
#[derive(Debug, Clone, PartialEq)]
pub struct Cover {
    /// `xmin, zmin, xmax, zmax`, stage metres.
    pub rect: [f32; 4],
    pub size: [usize; 2],
    pub texels: Vec<u8>,
    /// The hue the grass takes from the ground, where the stage ships one.
    pub tint: Option<Tint>,
}

/// A cover map's colour map: RGB texels (the brightest channel full) over the cover's rectangle, and how much of it the
/// grass takes (0 to 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Tint {
    pub size: [usize; 2],
    pub rgb: Vec<u8>,
    pub mix: f32,
}

impl Cover {
    /// The grass's hue at stage `xz` (bilinear over the colour map, brightest channel 255), white without a map or
    /// outside it: white mixed with the ground's by [`Tint::mix`].
    pub fn hue(&self, xz: Vec2) -> [u8; 3] {
        let Some(tint) = &self.tint else { return [255; 3] };
        let [x0, z0, x1, z1] = self.rect;
        let (w, h) = (tint.size[0], tint.size[1]);
        let f = Vec2::new((xz.x - x0) / (x1 - x0) * w as f32, (xz.y - z0) / (z1 - z0) * h as f32) - 0.5;
        let (low, t) = (f.floor(), f - f.floor());
        let texel = |dx: f32, dy: f32| {
            let (i, j) =
                ((low.x + dx).clamp(0.0, w as f32 - 1.0) as usize, (low.y + dy).clamp(0.0, h as f32 - 1.0) as usize);
            let at = (j * w + i) * 3;
            tint.rgb.get(at..at + 3).map_or(Vec3::ONE, |c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0)
        };
        let ground = texel(0.0, 0.0).lerp(texel(1.0, 0.0), t.x).lerp(texel(0.0, 1.0).lerp(texel(1.0, 1.0), t.x), t.y);
        let hue = Vec3::ONE.lerp(ground / ground.max_element().max(1e-3), tint.mix);
        (hue / hue.max_element() * 255.0).round().to_array().map(|c| c as u8)
    }

    /// The texel at stage `xz` (nearest); 0 outside the rectangle.
    pub fn at(&self, xz: Vec2) -> u8 {
        let [x0, z0, x1, z1] = self.rect;
        let (u, v) = ((xz.x - x0) / (x1 - x0), (xz.y - z0) / (z1 - z0));
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            return 0;
        }
        let (i, j) = ((u * self.size[0] as f32) as usize, (v * self.size[1] as f32) as usize);
        self.texels.get(j * self.size[0] + i).copied().unwrap_or(0)
    }

    /// Whether grass grows at stage `xz` or a texel off it (the four ways): the map's edge falls anywhere in its
    /// texel, so at half a metre a texel the nearest alone leaves up to that bare beside a road.
    pub fn reaches(&self, xz: Vec2) -> bool {
        self.class(xz) != 0
    }

    /// The class the grass takes at stage `xz`: its texel's, or on an empty texel the grass it reaches from
    /// ([`Self::reaches`]) the most of its four neighbours' (an empty texel's 0 read as all tall pieces, so every cover
    /// map's edge beside a road was a band of tall tufts whatever its grass).
    pub fn class(&self, xz: Vec2) -> u8 {
        let [x0, z0, x1, z1] = self.rect;
        let texel = Vec2::new((x1 - x0) / self.size[0] as f32, (z1 - z0) / self.size[1] as f32);
        match self.at(xz) {
            0 => [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                .into_iter()
                .map(|d| self.at(xz + d * texel))
                .max()
                .unwrap_or(0),
            own => own,
        }
    }
}

/// A world triangle of a material the grass grows nowhere under (CSP's `OCCLUDING_MATERIALS`): `texture`, where only
/// its opaque texels hide it (`OCCLUDING_MATERIALS_ALPHA`), read at `uv`.
#[derive(Debug, Clone, PartialEq)]
pub struct GrassOccluder {
    pub p: [Vec3; 3],
    pub uv: [[f32; 2]; 3],
    pub texture: Option<TextureRef>,
}

/// A texture's name in its set: the track whose archive holds it, the `[TextureInfo]` file name, and
/// whether it is a ground texture (wear folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureName {
    pub track: String,
    pub file_name: String,
    pub ground: bool,
}

/// A position and a unit heading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub forward: Vec3,
}

/// One `(1,6)` visibility record and its draw data. `handle` is `0x9c40 +` the record's file-order index.
#[derive(Debug, Clone, PartialEq)]
pub struct InteractiveInstance {
    pub handle: u32,
    /// The load-time object-to-world matrix, as four columns in the `.lbs` record.
    pub placement: [f32; 16],
    /// Local vertices and draws for this instance.
    pub mesh: Arc<Mesh>,
    /// The visibility cell its position lies in ([`Mesh::cell`]).
    pub cell: Option<Bounds>,
}

/// One pose from the awake physics list. The live channel serializes these as three position and four
/// quaternion floats after the `handle`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteractivePose {
    pub handle: u32,
    pub position: [f32; 3],
    pub orientation: [f32; 4],
}

/// The original assigns each `.lbs` visibility record a runtime handle in file order.
pub fn interactive_handle(index: u32) -> u32 {
    INTERACTIVE_HANDLE_BASE + index
}

/// The file-order visibility index for an interactive solid handle.
pub fn interactive_record_index(handle: u32) -> Option<u32> {
    handle.checked_sub(INTERACTIVE_HANDLE_BASE)
}

/// The stage's map number from its name (`track-33_N` is map 33, also in a stage folder's path).
pub fn map_number(stage: &str) -> Option<u32> {
    stage_files::parts(stage).map(|(map, _)| map)
}

/// The retail map whose presentation (the sky's sections, the wind, the particles' map entry) a stage takes: a BTB
/// stage's is `rbr_btb::stage::SKY_MAP`, any other stage's its own number. A BTB stage's site is its own ([`btb_track`]).
pub fn sky_map(stage: &str) -> Option<u32> {
    if btb::is_btb(stage) {
        Some(rbr_btb::stage::SKY_MAP)
    } else {
        map_number(stage)
    }
}

/// The BTB stage folder of `stage` and its `track.ini`, when it is a BTB stage's: its place and country for the clock.
pub fn btb_track(stage: &str) -> Option<rbr_btb::track::Track> {
    btb::track(stage)
}

/// What loading skipped or could not find. Counts only: loading never stops on bad data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadReport {
    /// Requests for textures with no readable `.dds`, for the selection last loaded.
    pub missing_textures: Vec<String>,
    /// Requests for textures read from a drier weather's folder, because the stage's own folder lacks them
    /// ([`Weather::fallbacks`]).
    pub fallback_textures: Vec<String>,
    /// Triangles with an index outside its vertex buffer, or outside the draw's range. Dropped.
    pub bad_triangles: usize,
    /// Render chunks on a slot with no known vertex layout, or on an empty view. Dropped.
    pub skipped_draws: usize,
    /// Water items read from `(1,8)`.
    pub water_items_parsed: usize,
    /// Water items emitted as stand-in draws.
    pub water_items_drawn: usize,
    /// Water items that had no usable triangles and were withheld.
    pub water_items_not_drawn: usize,
    /// Reflection items read from `(1,7)`.
    pub reflection_items_parsed: usize,
    /// Reflection items drawn (zero while their runtime texture and state remain unresolved).
    pub reflection_items_drawn: usize,
    /// Reflection items withheld because their runtime texture and render state remain unresolved.
    pub reflection_items_not_drawn: usize,
    /// Named objects parsed from `(1,6)`.
    pub interactive_objects_parsed: usize,
    /// Interactive geometry records parsed from `(1,6)`.
    pub interactive_draw_items_parsed: usize,
    /// Interactive records emitted as meshes.
    pub interactive_draw_items_drawn: usize,
    /// Parsed interactive records withheld because their flags, vertex layout or texture keys are unresolved.
    pub interactive_draw_items_not_drawn: usize,
    /// Visibility records parsed from `(1,6)`.
    pub interactive_instances_parsed: usize,
    /// Per-instance meshes emitted from supported `(1,6)` objects.
    pub interactive_instances_drawn: usize,
    /// Instances withheld with an unsupported object draw record.
    pub interactive_instances_withheld: usize,
    /// Number of withheld instances by `.lbs` object name.
    pub interactive_withheld_by_class: BTreeMap<String, usize>,
}

/// Load failure. Bad texture data is a report entry, not an error.
#[derive(Debug)]
pub enum Error {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Lbs(lbs::Error),
    Ini {
        path: PathBuf,
        line: usize,
        message: &'static str,
    },
    /// A BTB track folder that does not load ([`btb`]).
    Btb(String),
    FilenameMap(stage_textures::Error),
    NoGeometry,
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Error::Lbs(e) => write!(f, "lbs: {e}"),
            Error::Ini { path, line, message } => write!(f, "{}:{line}: {message}", path.display()),
            Error::Btb(e) => write!(f, "btb: {e}"),
            Error::FilenameMap(e) => write!(f, "TextureFilenameMap.dat: {e}"),
            Error::NoGeometry => write!(f, "no geometry chunk"),
        }
    }
}

impl std::error::Error for Error {}

impl Stage {
    /// The render state of every draw: the meshes' and the instanced groups'.
    pub fn states(&self) -> impl Iterator<Item = &DrawState> {
        self.meshes.iter().flat_map(|m| &m.draws).map(|d| &d.state).chain(self.placed.groups.iter().map(|g| &g.state))
    }

    /// Draws over all meshes and instanced groups.
    pub fn draw_count(&self) -> usize {
        self.meshes.iter().map(|m| m.draws.len()).sum::<usize>() + self.placed.groups.len()
    }

    /// Triangles over all draws, an instanced group's once per placement.
    pub fn triangle_count(&self) -> usize {
        let baked: usize = self.meshes.iter().flat_map(|m| &m.draws).map(|d| d.indices.len() / 3).sum();
        baked + self.placed.triangle_count()
    }
}

#[cfg(test)]
mod interactive_tests {
    use super::*;

    #[test]
    fn handles_map_to_visibility_records_in_file_order() {
        assert_eq!(interactive_record_index(INTERACTIVE_HANDLE_BASE - 1), None);
        for index in [0, 1, 35, 13_702] {
            assert_eq!(interactive_record_index(interactive_handle(index)), Some(index));
        }
    }
}

/// The global clouds set (`Tracks.ini` `[General]` `CloudsFilename`), in `Maps`.
const CLOUDS_TRACK: &str = "Clouds";

/// Loads stage `name` (for example `track-10_O`, or a stage folder's path, `rbr_formats::stage_files`) from `maps`
/// for `selection`: its geometry, object lanes, sky faces and the global clouds, and the names of the textures they
/// use. Weather picks the clouds and wear picks the ground textures. No texture file is read yet
/// ([`Stage::load_textures`]).
pub fn load(maps: &Path, name: &str, selection: Selection) -> Result<Stage, Error> {
    if btb::is_btb(name) {
        return btb::load(maps, name, selection);
    }
    let lbs_bytes = read(&stage_files::file_in(maps, name, "lbs"))?;
    // Some RSF stages (299, 300) keep their geometry, object lanes and visibility entries in a `.lb2` beside the
    // `.lbs`, framed as `.lbs` chunks; RSF's plugin loads them from there (its `lbsloading.log`).
    let lb2_path = stage_files::file_in(maps, name, "lb2");
    let lb2_bytes = if lb2_path.is_file() { read(&lb2_path)? } else { Vec::new() };
    let mut lbs = lbs::parse(&lbs_bytes).map_err(Error::Lbs)?;
    lbs.chunks.extend(lbs::parse(&lb2_bytes).map_err(Error::Lbs)?.chunks);
    let sections = ini_sections(&stage_files::file_in(maps, name, "ini"))?;
    let track = stage_files::name(name);

    let geometry = lbs
        .chunks
        .iter()
        .find_map(|chunk| match chunk {
            lbs::Chunk::Geometry(geometry) => Some(geometry),
            _ => None,
        })
        .ok_or(Error::NoGeometry)?;
    let start = lbs.chunks.iter().find_map(|chunk| match chunk {
        lbs::Chunk::StartLocation(location) => start_pose(location),
        _ => None,
    });

    // The visibility cells: cell `i` holds block `i` and object lane `i` (`crate::visibility`).
    let cells: Vec<Bounds> = lbs
        .chunks
        .iter()
        .find_map(|chunk| match chunk {
            lbs::Chunk::Visibility(visibility) => Some(visibility.entries.iter().map(cell_bounds).collect()),
            _ => None,
        })
        .unwrap_or_default();

    let mut report = LoadReport::default();
    let mut meshes: Vec<Mesh> = geometry.blocks.iter().map(|block| block_mesh(block, &mut report)).collect();
    for (mesh, cell) in meshes.iter_mut().zip(&cells) {
        mesh.cell = Some(*cell);
    }
    let mut interactive_instances = Vec::new();
    let mut interactive_index = 0u32;
    for chunk in &lbs.chunks {
        match chunk {
            lbs::Chunk::Objects(objects) => {
                for (index, lane) in objects.lanes.iter().enumerate() {
                    for item in lane.runs.iter().flatten() {
                        meshes.push(Mesh { cell: cells.get(index).copied(), ..object_mesh(item, &mut report) });
                    }
                }
            }
            lbs::Chunk::Interactive(interactive) => {
                report.interactive_objects_parsed += interactive.objects.len();
                // Each record shows while the cell its position lies in does (`visibility::cell_at`).
                for object in &interactive.objects {
                    report.interactive_instances_parsed += object.visibility.len();
                    let count = object.draws.len();
                    report.interactive_draw_items_parsed += count;
                    let supported = !object.draws.is_empty()
                        && object.draws.iter().all(|draw| {
                            draw.flags == 0x15
                                && draw.vertex_size == 24
                                && draw
                                    .texture0
                                    .is_some_and(|key| texture_name(&sections, track, "Texture", key).is_some())
                                && draw.texture1.is_none()
                        });
                    if !supported {
                        report.interactive_draw_items_not_drawn += count;
                        let class = String::from_utf8_lossy(object.name).into_owned();
                        report.interactive_instances_withheld += object.visibility.len();
                        *report.interactive_withheld_by_class.entry(class).or_default() += object.visibility.len();
                        interactive_index += object.visibility.len() as u32;
                        continue;
                    }
                    let mesh = Arc::new(interactive_mesh(object, &mut report));
                    if mesh.draws.is_empty() {
                        report.interactive_draw_items_not_drawn += count;
                        let class = String::from_utf8_lossy(object.name).into_owned();
                        report.interactive_instances_withheld += object.visibility.len();
                        *report.interactive_withheld_by_class.entry(class).or_default() += object.visibility.len();
                        interactive_index += object.visibility.len() as u32;
                        continue;
                    }
                    report.interactive_draw_items_drawn += count;
                    for visibility in &object.visibility {
                        let position = Vec3::from_slice(&visibility.matrix[12..15]);
                        interactive_instances.push(InteractiveInstance {
                            handle: interactive_handle(interactive_index),
                            placement: visibility.matrix,
                            cell: crate::visibility::cell_at(&cells, position).copied(),
                            mesh: Arc::clone(&mesh),
                        });
                        report.interactive_instances_drawn += 1;
                        interactive_index += 1;
                    }
                }
            }
            lbs::Chunk::Water(water) => {
                for item in water.faces.iter().flat_map(|face| &face.items) {
                    report.water_items_parsed += 1;
                    let mesh = water_mesh(item, &mut report);
                    if mesh.draws.is_empty() {
                        report.water_items_not_drawn += 1;
                    } else {
                        report.water_items_drawn += 1;
                    }
                    meshes.push(mesh);
                }
            }
            lbs::Chunk::Reflection(reflection) => {
                let count: usize = reflection.faces.iter().map(|face| face.items.len()).sum();
                report.reflection_items_parsed += count;
                // Block17 builds and submits these as reflection draw items, but its runtime texture
                // lookup and render-state values are not resolved here. Keep every item counted and
                // withhold it until those inputs are proven.
                report.reflection_items_not_drawn += count;
            }
            lbs::Chunk::Sky(sky) => {
                meshes.extend(sky.items.iter().map(|item| face_mesh(item, &mut report)));
            }
            _ => {}
        }
    }
    // The clouds go first: the capture draws them right after the sky dome, before the sky faces and the
    // stage, with no depth test, so everything drawn later covers them (`global_clouds`).
    let sky = selection.sky.and_then(|sky| sky.section(name));
    let collision = mark_wet_roads(&mut meshes, maps, name, selection, None, None);
    let atmosphere = Atmosphere::load(name, selection.weather.as_str(), sky.as_deref());
    meshes.splice(0..0, global_clouds(maps, selection.weather, atmosphere.cloud_name.as_deref(), &mut report)?);
    meshes.sort_by_key(|mesh| mesh.layer);

    let texture_names = texture_names(maps, track, &sections, &meshes, &interactive_instances)?;
    Ok(Stage {
        name: name.to_owned(),
        selection,
        meshes,
        placed: Placed::default(),
        interactive: interactive_instances,
        texture_names,
        textures: BTreeMap::new(),
        start_digits: None,
        snow_ground: false,
        grass_fx: None,
        collision,
        start,
        atmosphere,
        driveline: driveline(maps, name),
        roads: None,
        report,
    })
}

/// Ours: in the wet and the damp the roads take the film by their surface ([`crate::puddles::mark_roads`]); dry, only
/// the grass field needs them ([`Stage::mark_surfaces`]). Returns the collision ground loaded for it
/// ([`Stage::collision`]), none when dry. `roads`: [`Stage::roads`]; `loaded`: the collision ground when it is
/// already loaded for `selection`.
fn mark_wet_roads(
    meshes: &mut [Mesh],
    maps: &Path,
    name: &str,
    selection: Selection,
    roads: Option<&Roads>,
    loaded: Option<Arc<Ground>>,
) -> Option<Arc<Ground>> {
    if selection.weather == Weather::Dry {
        return loaded;
    }
    let collision = loaded.or_else(|| collision(maps, name, selection));
    if let Some(marking) = marking(collision.as_ref(), maps, name, selection) {
        let triangles = crate::puddles::ground_triangles(meshes, &marking, roads);
        crate::puddles::mark_roads(meshes, &triangles, roads.is_none());
        mark_sheen(meshes, roads);
    }
    collision
}

/// The sheen's own marks ([`crate::puddles::mark_sheen`]) on a converted stage with a sheen draw.
fn mark_sheen(meshes: &mut [Mesh], roads: Option<&Roads>) {
    let sheen = |m: &Mesh| m.draws.iter().any(|d| d.state.surface.is_some_and(|s| s.sheen.is_some()));
    if let Some(roads) = roads.filter(|_| meshes.iter().any(sheen)) {
        crate::puddles::mark_sheen(meshes, roads);
    }
}

/// Stage `name`'s collision ground for `selection` ([`Stage::collision`]).
fn collision(maps: &Path, name: &str, selection: Selection) -> Option<Arc<Ground>> {
    crate::particles::load_ground(maps, name, selection).map(Arc::new)
}

/// The collision ground to mark the surfaces by: the `weather`'s, or the dry entry's where the `.mat` has none for the
/// weather (460M): only the kind of surface counts.
pub(crate) fn marking(
    weather: Option<&Arc<Ground>>,
    maps: &Path,
    name: &str,
    selection: Selection,
) -> Option<Arc<Ground>> {
    let dry = || collision(maps, name, Selection { weather: Weather::Dry, ..selection });
    weather.filter(|g| g.has_surfaces()).cloned().or_else(dry)
}

impl Stage {
    /// Marks the roads in dry weather too (in the wet and the damp [`load`] has; kept out of the dry load without the
    /// grass: about a second more on the larger stages, 621), then the off-road ground ([`crate::puddles::mark_ground`]),
    /// for the grass field (`Enhance::grass`, [`crate::grass`]: `grass`) or a BTB road sheen ([`Stage::has_sheen`]: the roads only). One load of the collision ground and one lookup of the
    /// surface under each ground triangle for both: each its own took 0.6 s more on 580.
    pub fn mark_surfaces(&mut self, maps: &Path, grass: bool) {
        if self.collision.is_none() {
            self.collision = collision(maps, &self.name, self.selection);
        }
        let Some(marking) = marking(self.collision.as_ref(), maps, &self.name, self.selection) else { return };
        let triangles = crate::puddles::ground_triangles(&self.meshes, &marking, self.roads.as_ref());
        if self.selection.weather == Weather::Dry {
            crate::puddles::mark_roads(&mut self.meshes, &triangles, self.roads.is_none());
            mark_sheen(&mut self.meshes, self.roads.as_ref());
        }
        if grass {
            self.snow_ground = crate::puddles::mark_ground(&mut self.meshes, &triangles);
        }
    }

    /// Whether a draw has a BTB road sheen ([`Surface::sheen`]), which needs the roads marked ([`Stage::mark_surfaces`]).
    pub fn has_sheen(&self) -> bool {
        self.meshes.iter().flat_map(|m| &m.draws).any(|d| d.state.surface.is_some_and(|s| s.sheen.is_some()))
    }
}

/// The points of `name`'s driveline (`.trk`, physics axes) in stage space; none when it does not load.
fn driveline(maps: &Path, name: &str) -> Vec<Vec3> {
    let Some(trk) = std::fs::read(stage_files::file_in(maps, name, "trk")).ok().and_then(|b| trk::parse(&b).ok())
    else {
        return Vec::new();
    };
    let records = trk.chunks.into_iter().find_map(|c| match c.payload {
        trk::ChunkPayload::DriveLine(d) => Some(d.records),
        _ => None,
    });
    records.unwrap_or_default().iter().map(|r| Vec3::new(r.vectors[0].x, r.vectors[0].z, r.vectors[0].y)).collect()
}

/// The global cloud faces for `weather` and the section's `CloudName`, camera-anchored (drawn at infinity). Each
/// face is one item of a `Clouds.lbs` chunk ([`cloud_shows`]). They are in the sky layer: the capture draws the
/// clouds after the sky dome and before the stage, without depth test or write, so the stage covers them.
///
/// The global sky dome in `skyboxes.lbs` is not drawn: its vertex colour is unused, because `SkyDome`
/// computes the colour from the scattering constants (`c41`-`c66`), which are not reproduced yet.
fn global_clouds(
    maps: &Path,
    weather: Weather,
    cloud_name: Option<&str>,
    report: &mut LoadReport,
) -> Result<Vec<Mesh>, Error> {
    let mut meshes = Vec::new();
    let clouds_bytes = read(&maps.join(format!("{CLOUDS_TRACK}.lbs")))?;
    let clouds = lbs::parse(&clouds_bytes).map_err(Error::Lbs)?;
    for chunk in &clouds.chunks {
        let lbs::Chunk::Clouds(face) = chunk else {
            continue;
        };
        if !cloud_shows(&face_stem(face.name), weather, cloud_name) {
            continue;
        }
        for item in &face.items {
            let state = DrawState {
                textures: [item.texture0.map(TextureRef::clouds), item.texture1.map(TextureRef::clouds)],
                shadow: None,
                address: [Address::Clamp; 2],
                second_texture: item.texture1.is_some(),
                alpha_ref: Some(0),
                mip_bias: false,
                ground: false,
                grass: None,
                cull_back: false,
                blend: true,
                depth_test: false,
                depth_write: false,
                shade: None,
                specular: None,
                surface: None,
            };
            meshes.push(camera_mesh(&item.buffers, sky_fields(item.flags), Layer::Sky, state, report));
        }
    }
    Ok(meshes)
}

/// The upper-case file stem of a face name: `MAPS/GLOBAL/SKYBOXES NEW TECH/US_CLEAR.KSH` gives `US_CLEAR`.
fn face_stem(name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name);
    stage_textures::stem(&name).to_ascii_uppercase()
}

/// Whether the cloud face `stem` is drawn: the one the stage's `TrackSettings.ini` section names (`CloudName`,
/// for example `Us_precipitation02_pc` for the face `US_PRECIPITATION02_PC`; the names match, the game's lookup is
/// not traced), else, with no section, a guess from the face names for `weather`.
fn cloud_shows(stem: &str, weather: Weather, cloud_name: Option<&str>) -> bool {
    if let Some(name) = cloud_name {
        return stem.eq_ignore_ascii_case(name);
    }
    let faces: &[&str] = match weather {
        Weather::Dry => &["US_CLEAR"],
        Weather::Damp => &["US_CLOUDED", "US_PARTLY_CLOUDED"],
        Weather::Wet => &["US_OVERCAST", "US_PRECIPITATION"],
    };
    faces.contains(&stem)
}

fn ini_sections(path: &Path) -> Result<Vec<ini::Section>, Error> {
    let bytes = read(path)?;
    ini::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| Error::Ini {
        path: path.to_owned(),
        line: e.line,
        message: e.message,
    })
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    std::fs::read(path).map_err(|source| Error::Io { path: path.to_owned(), source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_numbers_come_from_stage_names() {
        assert_eq!(map_number("track-33_N"), Some(33));
        assert_eq!(map_number("track-4_E"), Some(4));
        assert_eq!(map_number("tanner"), None);
        assert_eq!(map_number("/rsf/Maps/101-Autiovaara II/track-101_O"), Some(101));
    }

    #[test]
    fn a_sky_names_its_section_for_the_stage() {
        let sky = Sky::parse("21O_E_heavyfog_heavycloud").unwrap();
        assert_eq!(sky.section("track-21_O").as_deref(), Some("21O_E_heavyfog_heavycloud"));
        // The same words on another variant or map name that one's section; the cloud letter only on O and S.
        assert_eq!(sky.section("/rsf/Maps/129-Peyregrosse/track-129_O").as_deref(), Some("129O_E_heavyfog_heavycloud"));
        assert_eq!(sky.section("track-21_M").as_deref(), Some("21M_heavyfog_heavycloud"));
        assert_eq!(Sky::parse("54E_crisp_clear").unwrap().section("track-54_E").as_deref(), Some("54E_crisp_clear"));
        assert_eq!(Sky::parse("21O_E_sunny_heavycloud"), None);
        assert_eq!(sky.section("tanner"), None);
        assert_eq!(sky.named().as_deref(), Some("21O_E_heavyfog_heavycloud"));
        assert_eq!(
            Sky::parse("41O_M_heavyrain_heavycloud").unwrap().named().as_deref(),
            Some("41O_M_heavyrain_heavycloud")
        );
    }

    #[test]
    fn selection_names_parse_in_any_case() {
        assert_eq!(Weather::parse("Wet"), Some(Weather::Wet));
        assert_eq!(Wear::parse("NORMAL"), Some(Wear::Normal));
        assert_eq!(Weather::parse("snow"), None);
        assert_eq!(Wear::parse("used"), None);
    }

    #[test]
    fn levels_of_detail_follow_the_capture() {
        // Frames 175 and 250 of the capture (track-54_E, `RenderQuality = low`, its switch at 200 m): blocks up to
        // 128 m from the eye drew only their near chunks, 187 and 198 m both, 203-428 m only the far ones; list 2 at
        // every distance. The same rule at high's 600 m.
        let shown = |d: f32| (Lod::Near.shows(d), Lod::Far.shows(d), Lod::Always.shows(d));
        let high = LOD_DISTANCE - 200.0;
        assert_eq!(shown(high + 128.0), (true, false, true));
        assert_eq!(shown(high + 187.0), (true, true, true));
        assert_eq!(shown(high + 198.0), (true, true, true));
        assert_eq!(shown(high + 203.0), (false, true, true));
        assert_eq!(shown(high + 428.0), (false, true, true));
        assert_eq!([1, 2, 3].map(Lod::of_list), [Lod::Near, Lod::Always, Lod::Far]);
    }

    #[test]
    fn the_section_names_the_cloud_face() {
        assert!(cloud_shows("US_PRECIPITATION02_PC", Weather::Wet, Some("Us_precipitation02_pc")));
        assert!(!cloud_shows("US_PRECIPITATION", Weather::Wet, Some("Us_precipitation02_pc")));
        assert!(!cloud_shows("US_OVERCAST", Weather::Wet, Some("Us_precipitation02_pc")));
        assert!(cloud_shows("US_CLEAR02", Weather::Wet, Some("Us_clear02")));
        // No section: the weather's faces.
        assert!(cloud_shows("US_OVERCAST", Weather::Wet, None));
        assert!(cloud_shows("US_PRECIPITATION", Weather::Wet, None));
        assert!(!cloud_shows("US_CLEAR", Weather::Wet, None));
        assert!(cloud_shows("US_CLEAR", Weather::Dry, None));
    }

    #[test]
    fn a_cover_map_reads_its_texel_and_is_empty_outside_its_rectangle() {
        // 2 x 2 texels over x 10..14, z -4..0: row 0 at the lowest z.
        let cover = Cover { rect: [10.0, -4.0, 14.0, 0.0], size: [2, 2], texels: vec![1, 0, 3, 2], tint: None };
        let at = |x: f32, z: f32| cover.at(Vec2::new(x, z));
        assert_eq!([at(11.0, -3.0), at(13.0, -3.0), at(11.0, -1.0), at(13.0, -1.0)], [1, 0, 3, 2]);
        assert_eq!([at(9.9, -3.0), at(14.0, -3.0), at(11.0, -4.1), at(11.0, 0.0)], [0, 0, 0, 0]);
    }

    #[test]
    fn an_empty_texel_takes_the_class_of_the_grass_beside_it() {
        // 3 x 1 texels over x 0..3: empty, fine, empty; and one empty texel alone.
        let cover = Cover { rect: [0.0, 0.0, 3.0, 1.0], size: [3, 1], texels: vec![0, 254, 0], tint: None };
        let class = |x: f32| cover.class(Vec2::new(x, 0.5));
        assert_eq!([class(0.5), class(1.5), class(2.5)], [254, 254, 254]);
        assert!(cover.reaches(Vec2::new(0.5, 0.5)));
        let bare = Cover { rect: [0.0, 0.0, 1.0, 1.0], size: [1, 1], texels: vec![0], tint: None };
        assert_eq!(bare.class(Vec2::new(0.5, 0.5)), 0);
        assert!(!bare.reaches(Vec2::new(0.5, 0.5)));
    }

    #[test]
    fn a_cover_maps_hue_follows_its_colour_map_by_its_mix() {
        // One texel of olive (brightest channel 255) over the whole rectangle, then none.
        let mut cover = Cover { rect: [0.0, 0.0, 4.0, 4.0], size: [1, 1], texels: vec![255], tint: None };
        assert_eq!(cover.hue(Vec2::new(1.0, 1.0)), [255; 3]);
        cover.tint = Some(Tint { size: [1, 1], rgb: vec![200, 255, 100], mix: 1.0 });
        assert_eq!(cover.hue(Vec2::new(1.0, 1.0)), [200, 255, 100]);
        cover.tint.as_mut().unwrap().mix = 0.0;
        assert_eq!(cover.hue(Vec2::new(1.0, 1.0)), [255; 3]);
    }
}

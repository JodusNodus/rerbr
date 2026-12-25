//! Loads one car for drawing: its `.sgc` meshes, placed by their world matrices, each face drawn
//! with the diffuse texture its material names in `<car>_shaders.ini`.
//!
//! Everything is read through `rbr-formats`: `Cars/Cars.ini` (the car's files), the model (`sgc`),
//! its part sections (`<car>.ini`, `car_parts`), the material sections (`<car>_shaders.ini`), the
//! shader settings (for the class names) and the DDS textures. Placement goes through [`coords`].
//!
//! Milestone 3 draws the base diffuse texture times the vertex colour (white, since the model has
//! none), unlit. Glass is alpha blended (see [`Pass`]). Milestone 5 keeps the base texture only: the
//! dirt layer is zero at the stage start, and the rest is open (`notes/formats.md` "Shaders and vertex layouts").
//! The shader classes drawn with the base texture only are listed in [`CarReport::base_only_shaders`].
//! The damageable panels keep their deformation data ([`Car::damage`], [`crate::damage`]): [`Car::dent`] dents them and
//! sets the scrape amount, which `CarPaint` and `CarPaintInt` faces blend their scrape texture in by. Each window part
//! also gets its crack overlays (`Textures\WS_Broken.dds` projected as `ProjectUVs` does), which [`Car::crack`] keeps
//! for the cracks a car has taken.
//!
//! A node's world matrix is relative to its parent's, so interior parts are placed through their
//! parents (`sgc::chained_worlds`), and each mesh's transform block is composed under it as the loader
//! does ([`coords::part_to_car`]): the wheels turn by pi so their rims face out. The side doors and their
//! interior panels are hinged bodies at rest, placed by [`coords::hinged_panel_to_car`].
//!
//! Not drawn (see [`Skip`]): ghost parts, the overlay layers `texture_*`, the shadow planes `Plane_*`,
//! the interior set `i_*` (the game draws it only in the in-car views), parts the car shows only in some
//! states and hidden at the start (`Switch = true`, [`lights::shown_at_start`]), gravel and snow wheels and spare wheels (the tarmac ones stay at the same
//! nodes), and parts the 1.02 loader does not build (`k_`, `d_`). Wheels have no physics: they sit at their
//! rest places ([`WheelPlaces`]), their brake discs at theirs.

use crate::coords;
use crate::damage::{self, Cracks, Dents, MeshDamage, Zones};
use crate::lights::{self, LampPoint};
use crate::parallel::in_parallel;
use crate::stage::{Draw, FaceRole, Mesh, Pose, Selection, Shade, Stage, StageTexture, TextureRef, TextureSet, Vertex};
use glam::{Mat4, Vec3};
use rbr_formats::data::Data;
use rbr_formats::ini::Section;
use rbr_formats::sgc;
use rbr_formats::{car_parts, cars, rsf};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};

pub mod cabin;
mod files;
pub mod finish;
mod lamp_parts;
mod meshes;
mod parts;
mod shading;
pub mod tyre;
mod wheels;

use files::{folder, read_bytes, read_ini, resolve, Textures};
pub use lamp_parts::{LampParts, LightPod};
use meshes::{build_meshes, crack_overlays, in_draw_order};
pub(crate) use parts::wheel_of;
use parts::{brake_disc_of, detach_part, ghost_part_for, hinge_side, interior_part_for, part_for};
use shading::{class_finish, list_for, pass_for, role, scrape_texture, shade_for, FaceStyle, List, Order, Pass};
pub use wheels::{wheel_at_rest, wheel_places, WheelPlaces};

/// Vertex colour of every car vertex: white, as the model has none, so the texture is drawn as it is. The alpha is the
/// scrape amount ([`crate::damage`]), 0 until the car is damaged.
const UNDAMAGED: [u8; 4] = [255, 255, 255, 0];
/// Name prefix of the ghost parts, which only the ghost car uses ([`Set::Ghost`]; its body without one,
/// [`share_parts`]).
const GHOST_PREFIX: &str = "ghost_";
/// Name prefix of the overlay layers (dirt and scrape maps, milestone 5).
const OVERLAY_PREFIX: &str = "texture_";
/// Name prefix of the shadow planes: decals under the car, drawn with the shadow texture (milestone 5).
const PLANE_PREFIX: &str = "Plane_";
/// Interior parts that the 1.02 loader does not build (rbr-recomp `notes/formats/sgc.md`, section 9).
const LOADER_DROPS: [&str; 4] = ["i_wing", "i_bumper", "i_window_lf", "i_window_rf"];
/// The placeholder box (a 2.3 m cube round the cabin) the loader files under a kind that no draw list takes
/// (HedgeHog3D 0x1001e090 names it kind 10; `FUN_1001e430` adds kinds 0 to 9 to the lists).
const PREMOVE_PART: &str = "pc_e_premove";
/// Name prefixes of parts the loader never builds as geometry: `k_` (the broken-window parts; `k_windscreen` is
/// read into a damage object and freed) and `d_` (rbr-recomp `notes/formats/sgc.md`, section 9).
const UNBUILT_PREFIXES: [&str; 2] = ["k_", "d_"];
/// Name prefix of the interior set. The loader keeps its shaders in their own lists, and `CHH_Car::Render` draws
/// either the interior lists (mode 0, the in-car views) or the exterior ones (rbr-recomp `notes/formats/sgc.md`, section 9).
/// [`load`] reads the exterior set or the interior one, for the viewer's cockpit view.
const INTERIOR_PREFIX: &str = "i_";
/// The crew some RSF models hold as an interior part (the Fiesta Rally2, the i20 Rally2 and the i20 WRC 2020 and 2021,
/// of the installed models): a static driver and co-driver, helmets and all, which the game draws with the rest of the
/// interior. Ours: never drawn: the cockpit eye sits behind `Cam_internal` and would look at the back of the driver's
/// helmet, and the cockpit has the game's own crew ([`crate::views::CarView::crew`]).
const BAKED_CREW: &str = "i_drivers";
/// Wheels and spare wheels (and their straps) come in surface variants. The loader builds those whose name has
/// its surface; the fitted tyre's are drawn ([`load_fitted`]), the tarmac ones where none is given.
const SURFACE_PARTS: [&str; 2] = ["_wheel_", "sparewheel"];
const SURFACE: &str = rbr_formats::sgc::DRAWN_TYRE_CLASS;
/// The crack texture's name in reports, and the class whose shaders draw it (`CHH_Car::InitDamage`, HH 0x10017f50:
/// VS 0x2e and PS 0x11, `CarTextureNoDirt`). The texture is ours ([`crate::crack_decal`]), in place of the game's
/// `Textures\WS_Broken.dds`.
const CRACK_TEXTURE: &str = "crack decal (ours, in place of Textures\\WS_Broken.dds)";
const CRACK_SHADER: &str = "CarTextureNoDirt";

/// Why a model mesh is not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// No `<car>.ini` section of that name.
    NoSection,
    /// A ghost part.
    Ghost,
    /// Not in the ghost set ([`Set::Ghost`]).
    NotGhost,
    /// An overlay layer (dirt or scrape map).
    Overlay,
    /// A shadow plane, a decal under the car.
    Plane,
    /// An interior part the 1.02 loader does not build.
    LoaderDrops,
    /// The model's own crew in the interior set ([`BAKED_CREW`]).
    BakedCrew,
    /// The interior set, drawn only in the in-car views.
    Interior,
    /// Not in the interior set ([`Set::Interior`]): the outside views' parts.
    Exterior,
    /// A switch part (`Switch = true`) whose box is not in its `Predicate` state at the start ([`lights::shown_at_start`]):
    /// the lit lights and the like.
    Switched,
    /// A wheel or spare wheel of another tyre class than the fitted one's.
    SurfaceWheel,
    /// No `FaceBlock` keys, so no shader slot: planes, premove parts and the like.
    NoShaderSlots,
}

impl Display for Skip {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Skip::NoSection => "no section in <car>.ini",
            Skip::Ghost => "ghost part",
            Skip::NotGhost => "not a ghost part",
            Skip::Overlay => "overlay layer (milestone 5)",
            Skip::Plane => "shadow plane (decal, milestone 5)",
            Skip::LoaderDrops => "not built by the 1.02 loader",
            Skip::BakedCrew => "the model's own crew (no crew in the cockpit)",
            Skip::Switched => "switch part hidden at the start (Switch = true)",
            Skip::Interior => "interior set (in-car views only)",
            Skip::Exterior => "exterior set (outside views only)",
            Skip::SurfaceWheel => "wheel of another tyre class",
            Skip::NoShaderSlots => "no FaceBlock keys",
        })
    }
}

/// Failure to load a car. Missing textures and skipped parts are reports, not errors.
#[derive(Debug)]
pub enum Error {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Cars(cars::Error),
    /// No `Cars.ini` entry whose folder has this name.
    UnknownCar(String),
    /// A file the car's entries name is not in the install or the patch.
    Missing(String),
    Ini {
        path: PathBuf,
        line: usize,
        message: &'static str,
    },
    Sgc(sgc::Error),
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Error::Cars(e) => write!(f, "{e}"),
            Error::UnknownCar(name) => write!(f, "no car named {name} in Cars.ini"),
            Error::Missing(path) => write!(f, "{path}: not in the install or the patch"),
            Error::Ini { path, line, message } => write!(f, "{}:{line}: {message}", path.display()),
            Error::Sgc(e) => write!(f, "model: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// What loading a car drew and what it left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarReport {
    /// The car-parts light options applied for a night drive, by folder name.
    pub night_options: Vec<String>,
    /// Light groups left as installed at night, each with why.
    pub night_skipped: Vec<String>,
    /// Why the installed parts are kept instead at night, when they are.
    pub night_veto: Option<String>,
    /// Model meshes drawn.
    pub meshes_drawn: usize,
    /// Model meshes not drawn, with the reason.
    pub skipped: Vec<(String, Skip)>,
    /// Requests for diffuse textures with no readable DDS (drawn plain).
    pub missing_textures: Vec<String>,
    /// Triangles with an index outside their mesh, or a face range outside the list. Dropped.
    pub bad_triangles: usize,
    /// Shader classes of drawn faces. Each is drawn with its base texture only.
    pub base_only_shaders: BTreeSet<String>,
    /// Shader classes of drawn faces that the car's shader settings do not define.
    pub unknown_shaders: BTreeSet<String>,
    /// The tyre class of the wheels drawn (`tarmac`, `gravel`, `snow`): the fitted tyre's where the model has its
    /// four wheels, else the tarmac ones.
    pub wheel_class: String,
    /// The wheels whose rubber is ours ([`tyre`]): the four, or none.
    pub tyres_made: usize,
    /// Why the model's own tyres are kept, where ours were asked for: the first wheel that cannot be cut, and why.
    pub tyres_kept: Option<String>,
}

/// A car's meshes in stage space, and its textures. The textures are in [`TextureSet::Car`], so they
/// never share a key with the stage's own.
#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    pub name: String,
    pub meshes: Vec<Mesh>,
    /// Per mesh, what damage does to it.
    pub damage: Vec<MeshDamage>,
    /// The lamps' records and points (the exterior set only), which the playback switches and lights the stage by
    /// ([`lights`]).
    pub lamp_points: Vec<LampPoint>,
    pub textures: BTreeMap<TextureRef, StageTexture>,
    pub report: CarReport,
}

impl Car {
    /// Gives the car's lamps the colours and intensities its description states (ours, [`lights::CarLights`]), its
    /// headlights of no stated ones those of its `year`: the records and the lit parts' glow.
    pub fn set_lights(&mut self, stated: &lights::CarLights, year: Option<u32>) {
        stated.apply(&mut self.lamp_points, year);
        for (mesh, damage) in self.meshes.iter_mut().zip(&self.damage) {
            for shade in mesh.draws.iter_mut().filter_map(|draw| draw.state.shade.as_mut()) {
                // A lens glows as the lamp it is the lens of (`light_lenses`), any other part as its own lamp.
                let lens = lights::Kind::from_number(u32::from(shade.glow_kind & !lights::LENS));
                if let (Some(glow), Some(lamp)) = (shade.glow, damage.lamp) {
                    let own = damage.extra.map_or((lamp.kind, lamp.lamp), |extra| (lights::Kind::Front, extra));
                    let lamp = (lens.unwrap_or(own.0), own.1);
                    shade.glow = Some(stated.glow(glow, lamp, &self.lamp_points, year));
                }
            }
        }
    }
}

/// The placement of a car at a stage pose (see [`coords::car_to_stage`]). `None` puts the car at the
/// origin with its front along `-z`.
pub fn placement_at(pose: Option<Pose>) -> Mat4 {
    match pose {
        Some(pose) => coords::car_to_stage(pose.position, pose.forward),
        None => Mat4::IDENTITY,
    }
}

/// Which of a car's sets a load builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    /// The exterior set, which the outside views draw.
    Exterior,
    /// The interior set (`i_*`), loaded as the exterior is. `CHH_Car::Render` draws these instead of the exterior in
    /// the in-car views (the cockpit camera; rbr-recomp `notes/formats/sgc.md`, section 9).
    Interior,
    /// The ghost set (`ghost_*`, one `GhostCar` mesh per car), which the ghost car is drawn with (`E09_LoadGhostCar`
    /// 0x466910). [`crate::ghost`] gives it the ghost's look.
    Ghost,
}

/// Loads car `name` (its `Cars.ini` folder, for example `XSARA`, matched ignoring case) from `data`
/// (the install, with the 1.02 patch over it when set), the meshes of `set`, with its model-space positions mapped by
/// `placement`.
///
/// `lamps` are the car-parts light options mounted (headlights, extra lights and pods), the way RSF's picker takes them
/// over the model, in memory; `true` is all of them, for a stage the lamps light (dusk and night). A vetoed car, or one
/// with no night option, loads as installed. The ghost set ignores `lamps`.
pub fn load(data: &Data, name: &str, placement: Mat4, set: Set, lamps: impl Into<LampParts>) -> Result<Car, Error> {
    load_fitted(data, name, placement, set, lamps, None)
}

/// [`load`] with the tyres `fitted` (ours, [`tyre`]): the exterior set draws the model's wheels of the tyre's class
/// (its tarmac, gravel or snow set; the tarmac one where the model lacks the class's four), and with
/// [`tyre::Fitted::ours`] each wheel whose rubber can be cut from the model takes a tyre made for the kind. `None`
/// is the tarmac wheels as modelled.
pub fn load_fitted(
    data: &Data,
    name: &str,
    placement: Mat4,
    set: Set,
    lamps: impl Into<LampParts>,
    fitted: Option<tyre::Fitted>,
) -> Result<Car, Error> {
    let lamps = lamps.into();
    match set {
        Set::Exterior => load_set(data, name, placement, part_for, set, lamps, fitted),
        Set::Interior => load_set(data, name, placement, interior_part_for, set, lamps, None),
        Set::Ghost => load_set(data, name, placement, ghost_part_for, set, LampParts::Installed, None),
    }
}

/// The file of `dos_path`'s name in the "lights on" car-parts option `option` ([`rbr_formats::rsf::headlights_on`]),
/// when it ships one.
fn option_ini(option: &Path, dos_path: &str) -> Option<Vec<Section>> {
    let path = cars::resolve(option, dos_path.rsplit(['\\', '/']).next()?)?;
    rbr_formats::ini::parse(&String::from_utf8_lossy(&std::fs::read(path).ok()?)).ok()
}

/// The model's files with its night options over them.
struct NightApplied {
    parts: Vec<Section>,
    settings: Vec<Section>,
    applied: Vec<String>,
    skipped: Vec<String>,
    veto: Option<String>,
}

/// The model's car-parts night options over its `.ini` and `_settings.ini` (see [`rsf::night_options`]),
/// in memory: the headlights' option, then with `extras` each extra. Option-less models, and unreadable or disagreeing
/// options, keep the installed files.
fn night_overlays(model: &Path, parts: Vec<Section>, settings: Vec<Section>, extras: bool) -> NightApplied {
    let mut pick = rsf::night_options(model);
    if !extras {
        pick.extras.clear();
    }
    if !pick.options().is_empty() {
        let files = |dirs: &[PathBuf]| -> Result<Vec<rsf::OptionFiles>, String> {
            dirs.iter().map(|dir| rsf::read_option_files(dir)).collect()
        };
        let merged = files(&pick.headlights)
            .and_then(|heads| files(&pick.extras).map(|extras| (heads, extras)))
            .and_then(|(heads, extras)| rsf::merge_night_options(&parts, &settings, &heads, &extras));
        match merged {
            Ok(merged) => {
                let applied = pick.options().iter().map(|d| option_name(d)).collect();
                let mut skipped = pick.skipped;
                skipped.extend(merged.skipped);
                return NightApplied { parts: merged.parts, settings: merged.settings, applied, skipped, veto: None };
            }
            Err(veto) => {
                return NightApplied { parts, settings, applied: Vec::new(), skipped: pick.skipped, veto: Some(veto) };
            }
        }
    }
    NightApplied { parts, settings, applied: Vec::new(), skipped: pick.skipped, veto: None }
}

/// An option folder's name for the load report.
fn option_name(dir: &Path) -> String {
    dir.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned()
}

/// A car's files as [`load_set`] reads them, before any mesh is built.
struct Source {
    model: Vec<sgc::Element>,
    needles: Vec<rbr_formats::car_gauges::Needle>,
    /// The part sections, with the light options mounted over them.
    parts: Vec<Section>,
    /// The material sections (`<car>_shaders.ini`).
    shaders: Vec<Section>,
    /// The shader settings (`<settings>_clear.ini`).
    settings: Vec<Section>,
    /// The shader classes the settings define.
    classes: BTreeSet<String>,
    /// The lamps' records and points (the exterior set only).
    lamp_points: Vec<LampPoint>,
    /// What the light options did, when any are mounted: the options applied, the groups skipped and the veto.
    night: Option<(Vec<String>, Vec<String>, Option<String>)>,
}

/// Ours: gives `set` the part a model leaves out because another of its parts holds the same faces (`docs/cars.md` "The
/// model"), by renaming that part's meshes and sections: the interior set's body is the exterior's, the exterior's
/// cabin the interior's, the ghost the exterior's body. A set draws no part of another's prefix, so it loses nothing.
/// A model with the part of its own keeps it.
fn share_parts(set: Set, model: &mut [sgc::Element], sections: &mut [Section]) {
    let (own, from, to) = match set {
        Set::Exterior => ("e_internal", "i_internal", "e_internal"),
        Set::Interior => ("i_body", "e_body", "i_body"),
        Set::Ghost => (GHOST_PREFIX, "e_body", "ghost_external"),
    };
    let mut names: Vec<&mut String> = model
        .iter_mut()
        .filter_map(|element| match element {
            sgc::Element::Mesh(mesh) => Some(&mut mesh.node.name),
            _ => None,
        })
        .collect();
    if names.iter().any(|name| name.starts_with(own)) {
        return;
    }
    names.extend(sections.iter_mut().map(|section| &mut section.name));
    for name in names {
        if let Some(rest) = name.strip_prefix(from) {
            *name = format!("{to}{rest}");
        }
    }
}

/// Reads car `name`'s model and the files the meshes of `set` are built from.
fn read_source(data: &Data, name: &str, set: Set, lamps: LampParts) -> Result<Source, Error> {
    let entry = entry(data, name)?;
    let exterior = set == Set::Exterior;

    let model_path = resolve(data, &entry.file_name)?;
    let mut model = sgc::parse(&read_bytes(&model_path)?).map_err(Error::Sgc)?;
    let needles = crate::needles::of_model(&model_path);
    let parts = read_ini(data, &entry.ini_file)?;
    let settings_file = entry.ini_file.replace(".ini", "_settings.ini");
    // The mounted options' files stand in for the model's, in memory (the exterior and the interior
    // sets alike), before any mesh is built: visibility, lamp switches and points all use the merged
    // files. With none only the headlights' colour and points come from the "lights on" option.
    let (mut parts, lit_settings, night) = match model_path.parent().filter(|_| lamps != LampParts::Installed) {
        Some(model) => {
            let settings = if exterior { read_ini(data, &settings_file)? } else { Vec::new() };
            let applied = night_overlays(model, parts, settings, lamps == LampParts::All);
            let report = (applied.applied, applied.skipped, applied.veto);
            (applied.parts, Some(applied.settings), Some(report))
        }
        None => (parts, None, None),
    };
    share_parts(set, &mut model, &mut parts);
    let shaders = read_ini(data, &entry.shader_file)?;
    let settings = read_ini(data, &format!("{}_clear.ini", entry.shader_settings))?;
    let classes: BTreeSet<String> = settings.iter().map(|s| s.name.clone()).collect();

    let lamp_points = if exterior {
        let settings = match lit_settings {
            Some(settings) => settings,
            None => read_ini(data, &settings_file)?,
        };
        let on = model_path.parent().and_then(rbr_formats::rsf::headlights_on);
        let on_ini = |file: &str| on.as_deref().and_then(|on| option_ini(on, file)).unwrap_or_default();
        let beam = lights::headlight_colour(&on_ini(&settings_file));
        let parts = lights::with_headlight_points(&parts, &on_ini(&entry.ini_file));
        lights::lamp_points(&settings, &parts, beam)
    } else {
        Vec::new()
    };
    Ok(Source { model, needles, parts, shaders, settings, classes, lamp_points, night })
}

/// The meshes `part` admits, each with its part section.
fn load_set(
    data: &Data,
    name: &str,
    placement: Mat4,
    part: for<'a> fn(&str, &'a [Section], &str) -> Result<&'a Section, Skip>,
    set: Set,
    lamps: LampParts,
    fitted: Option<tyre::Fitted>,
) -> Result<Car, Error> {
    let Source { model, needles, parts, shaders, settings, classes, lamp_points, night } =
        read_source(data, name, set, lamps)?;

    let chained = sgc::chained_worlds(&model);
    // The fitted tyre's wheels, where the model has the four with their parts; else its tarmac ones.
    let class = fitted
        .map(|fitted| fitted.kind.class())
        .filter(|class| {
            ["lf", "rf", "lb", "rb"].iter().all(|side| part(&format!("e_wheel_{class}_{side}"), &parts, class).is_ok())
        })
        .and_then(|class| Some((class, wheel_places(&model, &chained, class)?)));
    let (class, places) = match class {
        Some((class, places)) => (class, Some(places)),
        None => (SURFACE, wheel_places(&model, &chained, SURFACE)),
    };
    // The side doors' hinge point: the exterior door's node translation.
    let hinge = |side: &str| {
        let door = format!("e_door_{side}");
        model.iter().find_map(|e| match e {
            sgc::Element::Mesh(m) if m.node.name == door => {
                let w = chained[&m.node.id];
                Some([w[0][3], w[1][3], w[2][3]])
            }
            _ => None,
        })
    };
    let mut textures = Textures::new(data);
    let mut report = CarReport::default();
    if let Some((applied, skipped, veto)) = night {
        report.night_options = applied;
        report.night_skipped = skipped;
        report.night_veto = veto;
    }
    // The car's shaders in the order the loader creates them: one per class and material, at its first face
    // (`FUN_1001e430`). Each list draws its shaders in that order.
    let mut ranks: Vec<(String, String)> = Vec::new();
    let mut groups: Vec<(Order, Mesh, MeshDamage)> = Vec::new();
    // A mesh's placement in the car: its node's world matrix after its transform block (`coords::part_to_car`). The
    // side doors are hinged bodies at rest (`coords::hinged_panel_to_car`); their hinge point and side also hang them
    // open by the hinge angle (`MeshDamage::hinge`). A drawn wheel sits at its rest place.
    let placed = |mesh: &sgc::Mesh| {
        let world = chained.get(&mesh.node.id).copied().unwrap_or(mesh.node.world);
        let block = mesh.node.transform.words();
        let swung = hinge_side(&mesh.node.name).and_then(|(s, side)| Some((hinge(s)?, side)));
        let transform = match swung {
            Some((hinge, side)) => coords::hinged_panel_to_car(world, block, hinge, side),
            None => coords::part_to_car(world, block),
        };
        let wheel = wheel_of(&mesh.node.name).filter(|(c, _)| *c == class).map(|(_, k)| k);
        let transform = match (wheel, places) {
            (Some(k), Some(places)) => wheel_at_rest(k, &places, transform),
            _ => transform,
        };
        (transform, swung, wheel)
    };
    // Ours: the rubber each drawn wheel holds, to cut from its meshes, and the tyre's fit for the one made in its
    // place (`tyre::shell`).
    let mut cuts: HashMap<i32, Vec<bool>> = HashMap::new();
    let mut fits: [Option<(tyre::shell::Fit, &str)>; 4] = [None; 4];
    if fitted.is_some_and(|fitted| fitted.ours) && set == Set::Exterior {
        for (k, fit) in fits.iter_mut().enumerate() {
            let wheel: Vec<(&sgc::Mesh, Mat4, &Section)> = model
                .iter()
                .filter_map(|element| match element {
                    sgc::Element::Mesh(mesh) => Some(mesh),
                    _ => None,
                })
                .filter(|mesh| placed(mesh).2 == Some(k))
                .filter_map(|mesh| Some((mesh, placed(mesh).0, part(&mesh.node.name, &parts, class).ok()?)))
                .collect();
            let meshes: Vec<(&sgc::Mesh, Mat4)> = wheel.iter().map(|(mesh, matrix, _)| (*mesh, *matrix)).collect();
            // Each face's texture at a low mip and whether its alpha is its opacity, for what its triangles show.
            let tones: Vec<Vec<(Option<files::Tones>, bool)>> = wheel
                .iter()
                .map(|(_, _, part)| {
                    car_parts::face_blocks(part)
                        .iter()
                        .map(|face| {
                            let tones = car_parts::diffuse_path(&shaders, &face.material).and_then(|path| {
                                let key = textures.key(path);
                                textures.tones(key)
                            });
                            (tones, car_parts::opacity_channel(&shaders, &face.material))
                        })
                        .collect()
                })
                .collect();
            let look = |m: usize, triangle: usize| {
                let mesh = meshes[m].0;
                let face = mesh.faces.iter().position(|face| {
                    let first = face.start_index as usize / 3;
                    (first..first + face.prim_count as usize).contains(&triangle)
                });
                let Some((Some(tones), blended)) = face.and_then(|face| tones[m].get(face)) else {
                    return tyre::shell::Look::Dark;
                };
                let uv = |corner: usize| mesh.uvs.get(usize::from(mesh.triangles[triangle][corner])).copied();
                let (Some(a), Some(b), Some(c)) = (uv(0), uv(1), uv(2)) else { return tyre::shell::Look::Dark };
                tyre::shell::look([a, b, c], &|uv| tones.at(uv), *blended)
            };
            let rubber = match tyre::shell::find(&meshes, &look) {
                Ok(rubber) => rubber,
                Err(why) => {
                    report.tyres_kept = Some(format!("{class} wheel {}: {why}", ["lf", "rf", "lb", "rb"][k]));
                    break;
                }
            };
            // The class the wheel's first face is lit as, for a car with no tyre class.
            let lit_as = wheel.iter().find_map(|(_, _, part)| car_parts::face_blocks(part).into_iter().next());
            *fit = Some((rubber.fit, lit_as.map_or("", |face| classes.get(&face.shader).map_or("", String::as_str))));
            cuts.extend(wheel.iter().zip(rubber.cut).map(|((mesh, _, _), cut)| (mesh.node.id, cut)));
        }
        // The four are made or kept together, so that a car's tyres match.
        if report.tyres_kept.is_some() {
            (cuts, fits) = (HashMap::new(), [None; 4]);
        }
    }
    for element in &model {
        let sgc::Element::Mesh(mesh) = element else {
            continue;
        };
        let part = match part(&mesh.node.name, &parts, class) {
            Ok(part) => part,
            Err(reason) => {
                report.skipped.push((mesh.node.name.clone(), reason));
                continue;
            }
        };
        let (mut transform, swung, wheel) = placed(mesh);
        let hub = brake_disc_of(&mesh.node.name);
        // The disc may be modelled at another tyre class's height (Fiesta WRC 2014, #26).
        // Centre its geometry on the wheel's roll axis, keeping its depth inside the rim.
        if let (Some(k), Some(places)) = (hub, places) {
            if let Some(centre) = model_centre(mesh, transform) {
                let shift = places.rest[k] - centre;
                transform = Mat4::from_translation(Vec3::new(0.0, shift.y, shift.z)) * transform;
            }
        }
        let cut = cuts.get(&mesh.node.id).map(|cut| tyre::shell::without(mesh, cut));
        let mesh = cut.as_ref().unwrap_or(mesh);
        let faces = car_parts::face_blocks(part);
        for face in &faces {
            if !classes.contains(&face.shader) {
                report.unknown_shaders.insert(face.shader.clone());
            }
            report.base_only_shaders.insert(face.shader.clone());
        }
        let face_styles = face_styles(mesh, &faces, &shaders, &settings, &mut textures, &mut ranks);
        let built = build_meshes(mesh, placement * transform, &face_styles);
        report.bad_triangles += built.bad_triangles;
        if !built.meshes.is_empty() {
            report.meshes_drawn += 1;
        }
        let lamp = lights::Switch::of_part(part, &parts)
            .or_else(|| lights::Switch::of_drawn(part, model_centre(mesh, transform)?, &lamp_points));
        let tags = MeshDamage {
            lamp,
            extra: lamp.and_then(|lamp| lamp.extra(part, model_centre(mesh, transform)?, &lamp_points)),
            detach: detach_part(&mesh.node.name),
            hinge: swung,
            wheel,
            hub,
            mirror: cabin::Mirror::of_part(&mesh.node.name),
            window: damage::window_slot(&mesh.node.name),
            steering: mesh.node.name.eq_ignore_ascii_case("i_steeringwheel"),
            needle: needles.iter().position(|n| n.node.eq_ignore_ascii_case(&mesh.node.name)),
            wiper: crate::glass::WIPERS.iter().any(|w| w.eq_ignore_ascii_case(&mesh.node.name)),
            ..MeshDamage::default()
        };
        groups.extend(tag_meshes(built.meshes, &tags, &mesh.node.name, &faces, &ranks, placement));
        if let Some(window) = damage::window_slot(&mesh.node.name) {
            let style = FaceStyle {
                texture: Some(textures.generated(CRACK_TEXTURE, crate::crack_decal::dds)),
                scrape: None,
                normal: None,
                shade: shade_for(&settings, CRACK_SHADER).map(|shade| Shade { role: FaceRole::Crack, ..shade }),
                pass: Pass::Crack,
                order: (List::Transparent, usize::MAX),
            };
            groups.extend(crack_overlays(mesh, window, transform, placement, style));
        }
    }
    light_lenses(&mut groups, &ranks, &lamp_points, placement);
    light_needles(&mut groups, &mut textures);
    if let Some(fitted) = fitted {
        for (k, (fit, lit_as)) in fits.iter().enumerate().filter_map(|(k, fit)| Some((k, fit.as_ref()?))) {
            let shade = tyre::shade(&settings, lit_as);
            groups.push(tyre::drawn(fitted.kind, k, fit, placement, shade, &mut textures, &mut ranks));
            report.tyres_made += 1;
        }
    }
    report.wheel_class = class.to_owned();
    let (meshes, damage) = in_draw_order(groups).into_iter().unzip();

    Ok(Car { name: name.to_owned(), meshes, damage, lamp_points, textures: textures.finish(&mut report), report })
}

/// The draw style of each of `mesh`'s faces, from the part's `faces` and the car's `shaders` and shader `settings`.
/// Allocates the textures' keys in `textures` and each new shader and material's rank in `ranks`.
// The style expressions are kept as they were when they read the car's files by value.
#[allow(clippy::needless_borrow)]
fn face_styles(
    mesh: &sgc::Mesh,
    faces: &[car_parts::FaceBlock],
    shaders: &[Section],
    settings: &[Section],
    textures: &mut Textures,
    ranks: &mut Vec<(String, String)>,
) -> Vec<FaceStyle> {
    (0..mesh.faces.len())
        .map(|i| {
            let (shader, material) = faces.get(i).map_or(("", ""), |b| (b.shader.as_str(), b.material.as_str()));
            let texture = car_parts::diffuse_path(&shaders, material).map(|dos_path| textures.key(dos_path));
            let opacity = car_parts::opacity_channel(&shaders, material);
            let scrape = scrape_texture(shader)
                .and_then(|name| car_parts::friendly_path(&shaders, name))
                .map(|dos_path| textures.key(dos_path));
            let normal = car_parts::bump_path(&shaders, material).map(|dos_path| textures.key(dos_path));
            let rank = match ranks.iter().position(|(s, m)| s == shader && m == material) {
                Some(rank) => rank,
                None => {
                    ranks.push((shader.to_owned(), material.to_owned()));
                    ranks.len() - 1
                }
            };
            FaceStyle {
                texture,
                scrape,
                normal,
                shade: shade_for(&settings, shader).map(|shade| Shade {
                    role: role(
                        shader,
                        opacity,
                        crate::dirt::spatter(&mesh.node.name),
                        shade.fresnel_max * shade.kf > 0.0,
                    ),
                    dirt: crate::dirt::body(&mesh.node.name, shader),
                    grime: crate::dirt::grime(&mesh.node.name, shader),
                    finish: car_parts::finish(&shaders, material).or_else(|| class_finish(shader)),
                    ..shade
                }),
                pass: pass_for(shader, opacity),
                order: (list_for(shader, opacity), rank),
            }
        })
        .collect()
}

/// Tags the meshes `built` from one part with the part's `tags` (its damage, lamp and window roles) and its lit lamp's
/// glow, and the window's flag.
fn tag_meshes(
    built: Vec<(Order, Mesh, MeshDamage)>,
    tags: &MeshDamage,
    part_name: &str,
    faces: &[car_parts::FaceBlock],
    ranks: &[(String, String)],
    placement: Mat4,
) -> Vec<(Order, Mesh, MeshDamage)> {
    let MeshDamage { lamp, extra, detach, hinge: swung, wheel, hub, mirror, window, steering, needle, wiper, .. } =
        *tags;
    // A lit lamp's part's area along the car (its lamp's axis), over all its meshes.
    let along = placement.transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
    let lit_area: f32 = built
        .iter()
        .map(|(_, placed, _)| {
            let positions: Vec<Vec3> = placed.vertices.iter().map(|v| Vec3::from(v.position)).collect();
            lights::projected_area(&positions, &placed.indices, along)
        })
        .sum();
    // A brake disc's lit part follows the brake lamp's box but is the hot disc, not a lamp: it keeps its own texture.
    let disc = part_name.to_ascii_lowercase().contains("brakedisc");
    // Of a lit part with lamp and body classes only the lamp's faces glow, not a pod's or bar's housing.
    let lamp_faces = faces.iter().any(|f| lights::lamp_class(&f.shader));
    let body_faces = faces.iter().any(|f| !lights::lamp_class(&f.shader));
    built
        .into_iter()
        .map(|(order, mut placed, effect)| {
            let glows = !(lamp_faces && body_faces) || lights::lamp_class(&ranks[order.1].0);
            if let Some(switch) = lamp.filter(|switch| switch.lit && !switch.glass && glows && !disc) {
                for shade in placed.draws.iter_mut().filter_map(|draw| draw.state.shade.as_mut()) {
                    let kind = extra.map_or(switch.kind, |_| lights::Kind::Front);
                    shade.glow = Some(lights::Switch { kind, ..switch }.glow(lit_area));
                    shade.glow_kind = if switch.steady { switch.kind.number() as u8 } else { 0 };
                }
            }
            // A window part's blended faces are its pane, whatever their class: the Clio Rally3's `i_window_*` are
            // `CarTextureNoDirt` (ours, 2026-12-22: lit as the cabin they darkened the view through them by a third).
            if window.is_some() {
                for draw in &mut placed.draws {
                    let blend = draw.state.blend;
                    if let Some(shade) = draw.state.shade.as_mut() {
                        let pane = blend && matches!(shade.role, FaceRole::Body | FaceRole::Lens);
                        if shade.role == FaceRole::Glass || pane {
                            shade.role = FaceRole::Window;
                        }
                    }
                }
            }
            (
                order,
                placed,
                MeshDamage {
                    lamp,
                    extra,
                    detach,
                    hinge: swung,
                    wheel,
                    hub,
                    mirror,
                    window,
                    steering,
                    needle,
                    wiper,
                    ..effect
                },
            )
        })
        .collect()
}

/// Ours: the lamp faces the game draws at a lamp with no switched lit part (`lights::bare`: the game shows it by its
/// flare, which we do not draw) glow as its lens while it is lit (`lights::lens_of`, `lights::LENS`): `CarLight`
/// faces, and `CarGlass` ones but the windows' (the 208 R2's, ADAM R2's and Clio Rally3's pods are a glass lens over
/// a `CarPaint` bulb, which cannot be told from a housing), drawn always or, at a tail or brake lamp, as the other
/// one's unlit faces (the Delta HF 4WD's unlit brake faces lie on its tail lamps' glass). `groups` are the car's
/// meshes at `placement`, `ranks` their shader classes, `points` the lamps in the model.
fn light_lenses(
    groups: &mut [(Order, Mesh, MeshDamage)],
    ranks: &[(String, String)],
    points: &[LampPoint],
    placement: Mat4,
) {
    let positions = |mesh: &Mesh| mesh.vertices.iter().map(|v| Vec3::from(v.position)).collect::<Vec<_>>();
    let glows = |mesh: &Mesh| mesh.draws.iter().any(|d| d.state.shade.is_some_and(|s| s.glow.is_some()));
    let along = placement.transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
    let lit: Vec<(lights::Kind, Vec<Vec3>)> = groups
        .iter()
        .filter_map(|(_, mesh, damage)| {
            let switch = damage.lamp.filter(|s| s.lit && !s.glass && !s.steady && glows(mesh))?;
            let vertices = positions(mesh);
            let area = lights::projected_area(&vertices, &mesh.indices, along);
            (area >= lights::SHOWN_AREA).then_some((switch.kind, vertices))
        })
        .collect();
    let lit: Vec<(lights::Kind, &[Vec3])> = lit.iter().map(|(kind, vertices)| (*kind, vertices.as_slice())).collect();
    let placed: Vec<LampPoint> =
        points.iter().map(|p| LampPoint { position: placement.transform_point3(p.position), ..p.clone() }).collect();
    let bare = lights::bare(&placed, &lit);
    for (order, mesh, damage) in groups.iter_mut() {
        let lens =
            |(class, _): &(String, String)| class == "CarLight" || class == "CarGlass" && damage.window.is_none();
        let red = |kind| matches!(kind, lights::Kind::Tail | lights::Kind::Brake);
        let at_rest = damage.lamp.is_none_or(|s| !s.lit && !s.glass && red(s.kind));
        if !at_rest || !ranks.get(order.1).is_some_and(lens) {
            continue;
        }
        let vertices = positions(mesh);
        let Some(point) = lights::lens_of(&vertices, &bare) else {
            continue;
        };
        // Of another lamp's unlit faces only the tail's and the brake's share a red lens.
        if damage.lamp.is_some_and(|s| s.kind == point.light.kind || !red(point.light.kind)) {
            continue;
        }
        let switch =
            lights::Switch { kind: point.light.kind, lamp: point.light.lamp, lit: true, glass: false, steady: true };
        let glow = switch.glow(lights::projected_area(&vertices, &mesh.indices, along));
        for shade in mesh.draws.iter_mut().filter_map(|draw| draw.state.shade.as_mut()) {
            shade.glow = Some(glow);
            shade.glow_kind = switch.kind.number() as u8 | lights::LENS;
        }
        damage.lamp.get_or_insert(switch);
    }
}

/// Ours: a needle ([`MeshDamage::needle`]) in a car whose dials are lit from behind (a mesh of its set wears a texture
/// with a glow mask) is lit as they are: on a texture with no mask of its own, wholly. A model's needles often share a
/// plain colour with unlit parts, and stood black before their lit faces.
fn light_needles(groups: &mut [(Order, Mesh, MeshDamage)], textures: &mut Textures) {
    let worn = |mesh: &Mesh| mesh.draws.iter().filter_map(|draw| draw.state.textures[0]).collect::<Vec<_>>();
    let lit = |(_, mesh, damage): &(Order, Mesh, MeshDamage)| {
        damage.needle.is_none() && worn(mesh).into_iter().any(|key| textures.glows(key))
    };
    if !groups.iter().any(lit) {
        return;
    }
    for (_, mesh, _) in groups.iter_mut().filter(|(_, _, damage)| damage.needle.is_some()) {
        for key in mesh.draws.iter_mut().filter_map(|draw| draw.state.textures[0].as_mut()) {
            if !textures.glows(*key) {
                *key = textures.backlit(*key);
            }
        }
    }
}

impl Car {
    /// Keeps the crack overlays of the cracks `cracks` has taken, and drops the others.
    pub fn crack(&mut self, cracks: &Cracks) {
        let (meshes, damage) = std::mem::take(&mut self.meshes)
            .into_iter()
            .zip(std::mem::take(&mut self.damage))
            .filter(|(_, d)| d.crack.is_none_or(|c| cracks.shows(c)))
            .unzip();
        self.meshes = meshes;
        self.damage = damage;
    }

    /// Adds the inner side of its glass ([`Shade::glass`], not the crack overlays) as meshes of their own, wound the
    /// other way and drawn before any of the glass (ours): the far window seen
    /// through the near one tints and reflects too, where the game culls its back faces, and the near pane, blended
    /// after it, stays over it.
    pub fn add_inner_glass(&mut self) {
        let glass = |draw: &Draw| draw.state.shade.is_some_and(|shade| shade.glass());
        let Some(first) = self.meshes.iter().position(|mesh| mesh.draws.iter().any(glass)) else {
            return;
        };
        let (meshes, damage): (Vec<Mesh>, Vec<MeshDamage>) = (self.meshes.iter().zip(&self.damage))
            .filter(|(mesh, effect)| effect.crack.is_none() && mesh.draws.iter().any(glass))
            .map(|(mesh, effect)| {
                let mut indices = Vec::new();
                let draws = (mesh.draws.iter().filter(|draw| glass(draw)))
                    .map(|draw| {
                        let start = indices.len();
                        let faces = mesh.indices[draw.indices.clone()].chunks_exact(3);
                        indices.extend(faces.flat_map(|t| [t[0], t[2], t[1]]));
                        Draw { indices: start..indices.len(), ..draw.clone() }
                    })
                    .collect();
                let vertices = mesh.vertices.iter().map(|v| Vertex { normal: v.normal.map(|n| -n), ..*v }).collect();
                (Mesh { vertices, indices, draws, ..mesh.clone() }, effect.clone())
            })
            .unzip();
        self.meshes.splice(first..first, meshes);
        self.damage.splice(first..first, damage);
    }

    /// The windows that have crack overlays.
    pub fn windows(&self) -> [bool; damage::WINDOWS.len()] {
        let mut present = [false; damage::WINDOWS.len()];
        for crack in self.damage.iter().filter_map(|d| d.crack) {
            present[crack.window] = true;
        }
        present
    }

    /// Dents the damageable panels and sets their scrape amount for the damage handler's `zones`.
    pub fn dent(&mut self, zones: &Zones) {
        for (mesh, damage) in self.meshes.iter_mut().zip(&self.damage) {
            let Some(dents) = &damage.dents else {
                continue;
            };
            for (vertex, (offset, scrape)) in mesh.vertices.iter_mut().zip(dents.under(zones)) {
                vertex.position = (Vec3::from(vertex.position) + offset).to_array();
                vertex.color[3] = damage::scrape_byte(scrape);
            }
        }
    }

    /// The box around the car's meshes, or `None` when it has none.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.meshes
            .iter()
            .filter_map(|mesh| mesh.bounds)
            .map(|b| (b.center - b.half_extent, b.center + b.half_extent))
            .reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
    }

    /// The car as a stage of its own, with `selection`, no start location and no track names, and its
    /// report.
    pub fn into_stage(self, selection: Selection) -> (Stage, CarReport) {
        let stage = Stage {
            name: self.name,
            selection,
            meshes: self.meshes,
            placed: Default::default(),
            interactive: Vec::new(),
            texture_names: BTreeMap::new(),
            textures: self.textures,
            backlight: None,
            start_digits: None,
            snow_ground: false,
            relief_grains: Default::default(),
            grass_fx: None,
            collision: None,
            start: None,
            atmosphere: Default::default(),
            driveline: Vec::new(),
            roads: None,
            people: Vec::new(),
            water: None,
            report: Default::default(),
        };
        (stage, self.report)
    }

    /// Every load numbers its car textures from 0: moves this car's past the car textures already in `stage`, so a
    /// second set (the interior, [`Set::Interior`]) added to it doesn't replace the first one's.
    pub fn after_textures_of(mut self, stage: &Stage) -> Car {
        let base =
            stage.textures.keys().filter(|key| key.set == TextureSet::Car).map(|key| key.index + 1).max().unwrap_or(0);
        let moved = |key: TextureRef| match key.set {
            TextureSet::Car => TextureRef { index: key.index + base, ..key },
            _ => key,
        };
        for draw in self.meshes.iter_mut().flat_map(|mesh| mesh.draws.iter_mut()) {
            let state = &mut draw.state;
            for texture in state.textures.iter_mut().chain([&mut state.specular]) {
                *texture = texture.map(moved);
            }
            if let Some(normal) = state.surface.as_mut().and_then(|surface| surface.normal.as_mut()) {
                normal.texture = moved(normal.texture);
            }
        }
        self.textures = self.textures.into_iter().map(|(key, texture)| (moved(key), texture)).collect();
        self
    }

    /// The car at the stage start: its lamp parts in their start state (front and tail lights on, brake and reverse lights
    /// off).
    pub fn at_rest(mut self) -> Car {
        let rest = lights::Inputs::default();
        let (meshes, damage) = std::mem::take(&mut self.meshes)
            .into_iter()
            .zip(std::mem::take(&mut self.damage))
            .filter(|(_, d)| d.lamp.is_none_or(|lamp| lamp.shown(rest)))
            .unzip();
        self.meshes = meshes;
        self.damage = damage;
        self
    }

    /// Adds the car's meshes and textures to `stage`, keeping the meshes sorted by layer.
    pub fn add_to_stage(self, stage: &mut Stage) -> CarReport {
        stage.meshes.extend(self.meshes);
        stage.meshes.sort_by_key(|mesh| mesh.layer);
        stage.textures.extend(self.textures);
        self.report
    }
}

/// The sections of car `name`'s `<car>.ini`: its parts, and the `Cam_*` camera sections.
pub fn part_sections(data: &Data, name: &str) -> Result<Vec<Section>, Error> {
    read_ini(data, &entry(data, name)?.ini_file)
}

/// Car `name`'s `.ini` sections with the `[Cam_*]` sections of the `<ini>_personal.ini` beside it in their place:
/// RallySimFans keeps the player's camera places for a car there (`notes/formats.md` "RSF cars"). Whether RSF's plugin
/// reads it at load is not traced; ours takes it as the car's camera, unless it looks more than [`PERSONAL_YAW_MAX`]
/// to the side ([`looks_ahead`]).
pub fn camera_sections(data: &Data, name: &str) -> Result<Vec<Section>, Error> {
    let ini_file = entry(data, name)?.ini_file;
    let mut sections = read_ini(data, &ini_file)?;
    let personal = ini_file.rsplit_once('.').map(|(stem, _)| format!("{stem}_personal.ini"));
    let over = personal.filter(|p| data.resolve(p).is_some()).map(|p| read_ini(data, &p)).transpose()?;
    for section in over.unwrap_or_default().into_iter().filter(|s| s.name.starts_with("Cam_") && looks_ahead(s)) {
        match sections.iter_mut().find(|s| s.name.eq_ignore_ascii_case(&section.name)) {
            Some(old) => *old = section,
            None => sections.push(section),
        }
    }
    Ok(sections)
}

/// The most a `_personal.ini` camera may look to the side of the car's front, degrees. The 43 installed ones look
/// within 5 degrees of it but the Porsche 911 GT3 RS (2010) RGT pack's `Cam_internal`, which looks 60 degrees left
/// (2026-11-01).
pub const PERSONAL_YAW_MAX: f32 = 30.0;

/// Whether the camera section `section` looks within [`PERSONAL_YAW_MAX`] of the car's front (`-z`) from `Pos` to
/// `Target`; true without them.
fn looks_ahead(section: &Section) -> bool {
    let vector = |key| -> Option<Vec3> {
        let v = section.get(key)?.split_whitespace().map(str::parse).collect::<Result<Vec<f32>, _>>().ok()?;
        Some(Vec3::from_slice(v.get(..3)?))
    };
    let Some(look) = vector("Pos").zip(vector("Target")).map(|(pos, target)| target - pos) else { return true };
    look.x.atan2(-look.z).abs() <= PERSONAL_YAW_MAX.to_radians()
}

/// Car `name`'s `.sgc` model (the in-car glass reads its windscreen and wipers, `crate::glass`).
pub(crate) fn model(data: &Data, name: &str) -> Result<Vec<sgc::Element>, Error> {
    sgc::parse(&read_bytes(&model_file(data, name)?)?).map_err(Error::Sgc)
}

/// Where car `name`'s node or mesh `node` (ignoring case) sits in the model frame (`sgc::chained_worlds`), or `None`
/// without one.
pub fn node_place(data: &Data, name: &str, node: &str) -> Result<Option<Vec3>, Error> {
    let model = model(data, name)?;
    let chained = sgc::chained_worlds(&model);
    Ok(model
        .iter()
        .filter_map(|e| match e {
            sgc::Element::Mesh(m) => Some(&m.node),
            sgc::Element::Node(n) => Some(n),
            _ => None,
        })
        .find(|n| n.name.eq_ignore_ascii_case(node))
        .map(|n| coords::affine(chained.get(&n.id).copied().unwrap_or(n.world)).w_axis.truncate()))
}

/// Car `name`'s `.sgc` file.
pub(crate) fn model_file(data: &Data, name: &str) -> Result<PathBuf, Error> {
    resolve(data, &entry(data, name)?.file_name)
}

/// The centre of `mesh`'s bounds in the car's model space, its vertices placed by `transform`.
fn model_centre(mesh: &sgc::Mesh, transform: Mat4) -> Option<Vec3> {
    let points = mesh.vertices.iter().map(|v| transform.transform_point3(Vec3::from(v.position)));
    let (low, high) = points.fold(None, |bounds: Option<(Vec3, Vec3)>, p| {
        Some(bounds.map_or((p, p), |(low, high)| (low.min(p), high.max(p))))
    })?;
    Some((low + high) / 2.0)
}

/// Car `name`'s `Cars/Cars.ini` entry (its folder, matched ignoring case), with `Data::with_car`'s car in its slot.
fn entry(data: &Data, name: &str) -> Result<cars::CarEntry, Error> {
    let text = data.read("Cars\\Cars.ini").ok_or_else(|| Error::Missing("Cars\\Cars.ini".to_owned()))?;
    data.car_slots(cars::parse(&String::from_utf8_lossy(&text)).map_err(Error::Cars)?)
        .into_iter()
        .find(|e| folder(&e.file_name).is_some_and(|f| f.eq_ignore_ascii_case(name)))
        .ok_or_else(|| Error::UnknownCar(name.to_owned()))
}

/// Why the mesh `name` is not drawn, or the part section it is drawn with.
/// Ours: an interior panel of a detachable part that the game leaves undented (no morph target: COROLLA's `i_door_l`
/// and `i_door_r`, rbr-recomp `notes/car-damage-visuals.md` section 6) dents with its exterior twin, each vertex as the nearest
/// vertex of the twin's largest damageable mesh. Both sets must be at the same placement.
pub fn follow_dents(interior: &[Mesh], interior_damage: &mut [MeshDamage], exterior: &[Mesh], damage: &[MeshDamage]) {
    for (mesh, effect) in interior.iter().zip(interior_damage) {
        let Some(part) = effect.detach.filter(|_| effect.dents.is_none() && effect.crack.is_none()) else {
            continue;
        };
        let twin = exterior
            .iter()
            .zip(damage)
            .filter(|(_, d)| d.detach == Some(part) && d.crack.is_none())
            .filter_map(|(m, d)| Some((m, d.dents.as_ref()?)))
            .max_by_key(|(m, _)| m.vertices.len());
        let Some((twin, dents)) = twin else { continue };
        // Each vertex's nearest over the machine's threads (the RSF Clio Rally3's cabin took 12 s on one).
        let vertices = in_parallel(&mesh.vertices, |v| {
            let p = Vec3::from(v.position);
            let nearest = twin.vertices.iter().enumerate().min_by(|(_, a), (_, b)| {
                p.distance_squared(Vec3::from(a.position)).total_cmp(&p.distance_squared(Vec3::from(b.position)))
            })?;
            dents.vertices.get(nearest.0).copied()
        });
        let vertices = vertices.into_iter().flatten().collect::<Vec<_>>();
        if vertices.len() == mesh.vertices.len() {
            effect.dents = Some(Dents { panel: dents.panel.clone(), vertices });
        }
    }
}

#[cfg(test)]
mod tests;

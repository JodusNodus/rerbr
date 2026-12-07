//! Hand edits of a built stage: props placed and generated objects removed, kept in a JSON file beside the stage's
//! sources (never in the stage folder, which a rebuild replaces). The viewer's edit mode writes it; `rbr-track-maker build
//! --edits FILE` applies it, so the build stays the only way into the stage.
//!
//! # Format
//!
//! Version 1 has `props` and `remove`; version 2 (this build's, written by [`Edits::save`]) adds the sections below, and a
//! version 1 file reads as a version 2 file with them empty. All positions are map metres `(e, n)`. The build applies, in
//! this order: the generated objects, the `remove` discs and the entries' removals, the overrides, the additions.
//!
//! Addressing a generated object is by position, never by id: an override names a class and a point and matches the
//! nearest generated object of that class within `radius` metres (buildings 4, trees and shrubs 1.5; a point inside a
//! building's footprint matches it first). A building may also be named by its OSM way id (`osm`). An entry that matches
//! nothing prints a warning line (`edits: ... matched nothing`).
//!
//! - `building_edits`: `{e, n, osm?, radius?, remove?, to?: [e, n], yaw?, size?: [w, d], eave?, storeys?, roof?, pitch?,
//!   walls?, colour?}`. `to` moves the building's centre; `yaw` is the compass heading (degrees clockwise from north) its
//!   `w` side runs along; `size` replaces the footprint by a `w` x `d` rectangle (metres); `eave` is the wall height to the
//!   eaves over the highest ground at the walls, `storeys` the same in floors of 2.8 m (`eave` wins); `roof` is `slate`,
//!   `terracotta`, `fibre_cement` or `metal`; `pitch` the roof's slope in degrees (0 is flat); `walls` is `stone`, `render`,
//!   `brick` or `cladding`; `colour` (`"#rrggbb"`) the colour of `render`, `cladding` or `brick` walls, named or the
//!   building's own (a colour alone tints a brick, rendered or clad building; stone keeps its colours). A hand colour
//!   draws as typed, where the default brick draws as `#3f241e` (its 106, 60, 50 after the built-in walls' 0.6 gain): type
//!   the colour as it should look on screen. Unnamed fields keep what the build made (OSM tags, LiDAR roof fit).
//! - `building_adds`: `{e, n, yaw?, size?: [w, d], eave?, storeys?, roof?, pitch?, walls?, colour?}`: a new building drawn by
//!   the same code (defaults: 10 x 8 m, 2 storeys, slate, 35 degrees, stone). It collides within 30 m of the road.
//! - `tree_edits`: `{e, n, class?: "tree" | "shrub", radius?, remove?, to?: [e, n], kind?, species?, height?, crown?}`;
//!   `kind` is `conifer`, `broadleaf` or `shrub`, `height` and `crown` (crown radius) metres. `species` is free text the
//!   build keeps for the species work and does not draw.
//! - `tree_adds`: `{e, n, kind?, species?, height?, crown?}` (defaults by kind).
//! - `hedges`: `{line: [[e, n], ...], type?, height?, width?, trimmed?}`: drops the generated shrubs within `width`
//!   metres of the line, then stands a shrub every 1.2 m (0.9 trimmed) along it, `height` tall (default 1.8) and `width` wide
//!   (default 1.2). `type` (hawthorn, beech, ...) is kept as text. `trimmed` makes the shrubs even.
//! - `remove_osm`: `[way id, ...]`: the OSM hedge ways of these ids are dropped with their shrubs (their fill and the
//!   LiDAR's within 1.6 m of the line); understorey, ground cover and hand rows stay.
//! - `patches`: `{polygon: [[e, n], ...], ground: "lawn" | "pasture" | "gravel" | "dirt"}`: drops the verge grass and the
//!   shrubs inside and draws the ground: `gravel` and `dirt` a tan or brown cover and the loose surface id of the yards
//!   (`--yards`) under it, `lawn` and `pasture` a green tint (the surface stays the ground's).
//! - `covers`: `{polygon: [[e, n], ...], kind: "bracken" | "bramble" | "scrub", density?, height?: [lo, hi]}`: low ground
//!   cover on a bank or verge, seeded at build time as shrub cards inside the polygon (no collision), drawn as dead
//!   bracken, bare bramble or leaf-off scrub; `density` 0..1 (default 1) thins it, `height` (metres) replaces the kind's
//!   range. It keeps the shrubs' clearances from the line and the paved edge.
//! - `trims`: `{polygon: [[e, n], ...], max_height, min_height?, trimmed?}`: every placed shrub (whatever its source)
//!   whose centre is inside the polygon is drawn `max_height` tall at most (`min_height` at least, 0 without it);
//!   `trimmed` draws it as a trimmed hedge (the `#neat` atlas). Trees are untouched. The build applies trims at draw
//!   time, after every other edit, so they see everything the edits place.
//! - `overgrown`: `{polygon: [[e, n], ...], height?: [lo, hi]}`: an untrimmed hedge row with most of its shrubs inside is drawn
//!   as an overgrown row (a low foot under small tree crowns and standards) whatever its LiDAR height; `height` (metres)
//!   replaces the small crowns' range. Trimmed rows inside are left alone (a warning).
//! - `overhang`: `{e, n, radius?}`: the trees standing within `radius` (default 3 m) of the point keep their boughs over
//!   the road. Without it the build moves a near tree whose model reaches low over the asphalt back, narrows it, or
//!   leaves it out.
//! - `fences`: `{line: [[e, n], ...], type?: "wood_post_wire" | "concrete_post_wire" | "mesh" | "picket" | "post_rail" | "tape"
//!   | "bars" | "rally_tape" | "net", height?}`: a post fence along the polyline (default wood posts and wire, 1.2 m); `post_rail` is a paddock fence
//!   (square timber posts, three boards, the top one at `height`), `tape` an electric fence (white plastic posts at most
//!   1.05 m, two white tapes), `bars` a galvanised tubular bar fence or field gate (round posts 3 m apart, five tubes from
//!   0.25 m to `height`), `rally_tape` a rally's red and white barrier tape on wooden stakes and `net` its orange safety
//!   net (at most 1.2 m, both: `height` is the stakes'); posts within 15 m of the road collide (a rally's stakes never),
//!   wires, boards, tapes, nets and tubes never.
//! - `poles`: `{line: [[e, n], ...], type?: "wood" | "concrete" | "none", height?, wires?, lamp?}`: a utility pole at each
//!   point (default wood, 8 m), wires between consecutive points unless `wires` is false, a lamp head reaching over the
//!   road on each with `lamp`. A pole within 3 m of a surveyed one
//!   replaces it (keeping its spans); `none` removes the surveyed poles within 3 m of each point. A pole on the paved road
//!   is left out.
//! - `walls`: `{line: [[e, n], ...], type?: "drystone" | "mortared_stone" | "concrete" | "rendered", height?, thickness?}`:
//!   a wall drawn like the OSM walls (default drystone, 1.2 m high, 0.4 m thick); within 15 m of the road it collides.
//! - `parapets`: `{e, n, left?: "stone" | "railing" | "none", right?: the same, colour?}`: the bridge whose deck lies within
//!   30 m of the point takes these parapets, left and right as driven (the route's direction); a side not named keeps the
//!   stone parapet. `railing` is a steel railing (posts every 2 m, rails at 0.35, 0.68 and 1.0 m) in `colour`
//!   (`"#rrggbb"`, default a weathered green) that keeps the parapet's collision; `none` leaves the side open, without
//!   collision.
//! - `model_tints`: `{id, tint: [r, g, b]}`: every library model `id` in the stage (placed here or substituted by the build)
//!   draws with its texture's colour multiplied by `tint` (each 0 to 1.5).
//!
//! Several files merge ([`Edits::load_many`]): in the order of their names, entries of all files side by side, and a
//! warning for each pair of entries that address the same thing. Of two files of one name only the later path's is
//! read: a draft named as a file the stage holds stands in for it.
//!
//! Positions are map metres (`e`, `n`) in the stage's projected frame (EPSG:3812 for the Belgian stages), not route
//! distances or stage-local metres, so an edit stays where it was put when the route, the origin or the generated objects
//! change. Heights are not stored: the build settles every prop on its ground.

pub mod lambert;
pub mod seating;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file's format version (1 is read too: it has no `building_edits` and the rest).
pub const VERSION: u32 = 2;

/// The props index file's format version.
pub const INDEX_VERSION: u32 = 1;

/// A stage's edits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Edits {
    pub version: u32,
    /// The stage these edits were made on (the track folder's name), for display only.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stage: String,
    /// The command that rebuilds the stage with these edits (program and arguments), run by the editor's Bake.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bake: Vec<String>,
    #[serde(default)]
    pub props: Vec<Prop>,
    #[serde(default)]
    pub remove: Vec<Remove>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub building_edits: Vec<BuildingEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub building_adds: Vec<BuildingAdd>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tree_edits: Vec<TreeEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tree_adds: Vec<TreeAdd>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hedges: Vec<Hedge>,
    /// OSM hedge ways dropped by their id, with the shrubs standing for them (`remove_osm`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_osm: Vec<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patches: Vec<Patch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covers: Vec<Cover>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trims: Vec<Trim>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overgrown: Vec<Overgrown>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overhang: Vec<Overhang>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fences: Vec<Fence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub poles: Vec<Poles>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walls: Vec<Wall>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_tints: Vec<ModelTint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parapets: Vec<Parapet>,
}

/// How far an override's point may be from a generated building, metres.
pub const BUILDING_RADIUS: f64 = 4.;
/// And from a tree or a shrub.
pub const TREE_RADIUS: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Roof {
    Slate,
    Terracotta,
    FibreCement,
    Metal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Walls {
    Stone,
    Render,
    Brick,
    Cladding,
}

/// What a building looks like; every field is optional (an override keeps what it leaves out; an addition takes defaults).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Style {
    /// Wall height to the eaves over the highest ground at the walls, metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eave: Option<f64>,
    /// Floors of 2.8 m, when `eave` is not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storeys: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roof: Option<Roof>,
    /// Roof slope, degrees; 0 is flat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walls: Option<Walls>,
    /// `"#rrggbb"`, for render and cladding walls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

impl Style {
    pub fn is_empty(&self) -> bool {
        *self == Style::default()
    }

    /// The wall colour as RGB.
    pub fn rgb(&self) -> Option<[u8; 3]> {
        hex_rgb(self.colour.as_deref()?)
    }
}

/// `"#rrggbb"` as RGB.
pub fn hex_rgb(text: &str) -> Option<[u8; 3]> {
    let c = text.strip_prefix('#')?;
    let v = u32::from_str_radix(c, 16).ok().filter(|_| c.len() == 6)?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// An override of a generated building, found by `(e, n)` (within `radius`, default [`BUILDING_RADIUS`]) or by its OSM way
/// id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BuildingEdit {
    pub e: f64,
    pub n: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub osm: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remove: bool,
    /// The new centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[f64; 2]>,
    /// Compass heading (degrees clockwise from north) of the `w` side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f64>,
    /// `[w, d]` metres: the footprint becomes this rectangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    #[serde(flatten)]
    pub style: Style,
}

/// A new building: the centre `(e, n)`, the heading of its `w` side, its size `[w, d]` (default 10 x 8).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BuildingAdd {
    pub e: f64,
    pub n: f64,
    #[serde(default)]
    pub yaw: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    #[serde(flatten)]
    pub style: Style,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeKind {
    Conifer,
    #[default]
    Broadleaf,
    Shrub,
}

/// A broadleaf's leaf state in November, as a hand entry sets it (`tree_edits`' `leaves`; every `tree_adds` tree is
/// full): without one the draw rolls it by the tree's place, and some hand trees drew leafless where the video has full
/// crowns (Theux s2700-2800 right).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Leaves {
    Full,
    Half,
    Bare,
}

/// What an override looks for: trees (conifers and broadleaves) or shrubs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeClass {
    #[default]
    Tree,
    Shrub,
}

/// An override of a generated tree or shrub, found by `(e, n)` and `class` within `radius` (default [`TREE_RADIUS`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TreeEdit {
    pub e: f64,
    pub n: f64,
    #[serde(default)]
    pub class: TreeClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remove: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TreeKind>,
    /// Free text kept for the species work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub species: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// Crown radius, metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crown: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaves: Option<Leaves>,
}

/// A new tree or shrub; height and crown default by kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TreeAdd {
    pub e: f64,
    pub n: f64,
    #[serde(default)]
    pub kind: TreeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub species: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crown: Option<f64>,
}

impl TreeAdd {
    /// Height and crown radius, metres, the entry's or the kind's default.
    pub fn size(&self) -> (f64, f64) {
        let (h, c) = match self.kind {
            TreeKind::Conifer => (18., 2.5),
            TreeKind::Broadleaf => (12., 4.),
            TreeKind::Shrub => (1.8, 0.9),
        };
        (self.height.unwrap_or(h), self.crown.unwrap_or(c))
    }
}

fn default_hedge_height() -> f64 {
    1.8
}

fn default_hedge_width() -> f64 {
    1.2
}

/// A hedge along a polyline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hedge {
    pub line: Vec<[f64; 2]>,
    /// Free text (hawthorn, beech, ...).
    #[serde(default, rename = "type", skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(default = "default_hedge_height")]
    pub height: f64,
    #[serde(default = "default_hedge_width")]
    pub width: f64,
    #[serde(default)]
    pub trimmed: bool,
}

impl Hedge {
    /// Whether `(e, n)` lies within the hedge's width of its line.
    pub fn covers(&self, e: f64, n: f64) -> bool {
        self.line.windows(2).any(|s| segment_distance(s[0], s[1], [e, n]) <= self.width)
            || (self.line.len() == 1 && (self.line[0][0] - e).hypot(self.line[0][1] - n) <= self.width)
    }
}

/// The distance from `p` to the segment `a`-`b`.
pub fn segment_distance(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0. { ((q[0] * d[0] + q[1] * d[1]) / l2).clamp(0., 1.) } else { 0. };
    (q[0] - t * d[0]).hypot(q[1] - t * d[1])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ground {
    #[default]
    Lawn,
    Pasture,
    Gravel,
    Dirt,
}

impl Ground {
    /// Whether the patch gives the ground a loose surface (the yards' gravel or dirt id) and not only a look.
    pub fn loose(self) -> bool {
        matches!(self, Ground::Gravel | Ground::Dirt)
    }
}

/// A ground patch: the verge grass and the shrubs inside the polygon are dropped and the ground is drawn as `ground`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub polygon: Vec<[f64; 2]>,
    #[serde(default)]
    pub ground: Ground,
}

impl Patch {
    pub fn contains(&self, e: f64, n: f64) -> bool {
        polygon_contains(&self.polygon, e, n)
    }
}

/// Whether `(e, n)` is inside the polygon (even-odd rule).
pub fn polygon_contains(p: &[[f64; 2]], e: f64, n: f64) -> bool {
    let mut inside = false;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        if (a[1] > n) != (b[1] > n) && e < a[0] + (n - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// What grows on a [`Cover`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverKind {
    Bracken,
    Bramble,
    Scrub,
}

fn default_density() -> f64 {
    1.
}

/// Ground cover inside a polygon: shrub cards seeded by the build.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    pub polygon: Vec<[f64; 2]>,
    pub kind: CoverKind,
    /// The share of the kind's full seeding kept, 0..1.
    #[serde(default = "default_density")]
    pub density: f64,
    /// Heights `[lo, hi]` (metres) in place of the kind's own range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<[f64; 2]>,
}

impl Cover {
    pub fn contains(&self, e: f64, n: f64) -> bool {
        polygon_contains(&self.polygon, e, n)
    }
}

/// A height trim over a polygon: every placed shrub whose centre is inside is drawn `max_height` tall at most
/// (`min_height` at least, 0 without it), and `trimmed` draws it as a trimmed hedge (the `#neat` atlas). Trees are
/// untouched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trim {
    pub polygon: Vec<[f64; 2]>,
    /// The drawn height at most (metres).
    pub max_height: f64,
    /// The drawn height at least (metres); none means 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_height: Option<f64>,
    /// Whether the shrubs read as a trimmed hedge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trimmed: bool,
    /// The trimmed hedge's species, free text (beech, hornbeam, conifer, ...); empty: any.
    #[serde(default, rename = "type", skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

impl Trim {
    pub fn contains(&self, e: f64, n: f64) -> bool {
        polygon_contains(&self.polygon, e, n)
    }

    /// The drawn height's `[lo, hi]` (metres): the missing minimum is 0, the ends the right way round.
    pub fn range(&self) -> [f64; 2] {
        let (lo, hi) = (self.min_height.unwrap_or(0.), self.max_height);
        if hi < lo {
            [hi, lo]
        } else {
            [lo, hi]
        }
    }
}

/// A stretch of field hedge let grow beyond what the survey saw: its row is drawn as bushes and small trees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overgrown {
    pub polygon: Vec<[f64; 2]>,
    /// The small crowns' height range `[lo, hi]` (metres); none keeps the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<[f64; 2]>,
}

impl Overgrown {
    pub fn contains(&self, e: f64, n: f64) -> bool {
        polygon_contains(&self.polygon, e, n)
    }
}

/// Trees that stand with their boughs over the road: the ones within `radius` of the point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overhang {
    pub e: f64,
    pub n: f64,
    #[serde(default = "default_overhang_radius")]
    pub radius: f64,
}

fn default_overhang_radius() -> f64 {
    3.
}

impl Overhang {
    pub fn contains(&self, e: f64, n: f64) -> bool {
        (e - self.e).hypot(n - self.n) <= self.radius
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FenceType {
    #[default]
    WoodPostWire,
    ConcretePostWire,
    Mesh,
    Picket,
    PostRail,
    Tape,
    Bars,
    /// A rally's red and white barrier tape on stakes.
    RallyTape,
    /// A rally's orange plastic safety net on stakes.
    Net,
}

fn default_fence_height() -> f64 {
    1.2
}

/// A fence along a polyline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fence {
    pub line: Vec<[f64; 2]>,
    #[serde(default, rename = "type")]
    pub kind: FenceType,
    #[serde(default = "default_fence_height")]
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoleType {
    #[default]
    Wood,
    Concrete,
    /// Removes the surveyed poles near each point.
    #[serde(rename = "none")]
    Remove,
}

fn default_pole_height() -> f64 {
    8.
}

fn yes() -> bool {
    true
}

/// Utility poles, one at each point of the line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Poles {
    pub line: Vec<[f64; 2]>,
    #[serde(default, rename = "type")]
    pub kind: PoleType,
    /// Metres.
    #[serde(default = "default_pole_height")]
    pub height: f64,
    /// Wires between consecutive poles.
    #[serde(default = "yes")]
    pub wires: bool,
    /// A lamp head on each pole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lamp: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallType {
    #[default]
    Drystone,
    MortaredStone,
    Concrete,
    Rendered,
}

fn default_wall_thickness() -> f64 {
    0.4
}

/// A wall along a polyline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub line: Vec<[f64; 2]>,
    #[serde(default, rename = "type")]
    pub kind: WallType,
    #[serde(default = "default_fence_height")]
    pub height: f64,
    /// Metres.
    #[serde(default = "default_wall_thickness")]
    pub thickness: f64,
}

/// What stands along one side of a bridge's deck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParapetType {
    #[default]
    Stone,
    Railing,
    None,
}

/// How far (m) a [`Parapet`]'s point may lie from the deck of the bridge it names.
pub const PARAPET_RADIUS: f64 = 30.;

/// The parapets of the bridge nearest `(e, n)` (within [`PARAPET_RADIUS`] of its deck), left and right as driven.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parapet {
    pub e: f64,
    pub n: f64,
    #[serde(default)]
    pub left: ParapetType,
    #[serde(default)]
    pub right: ParapetType,
    /// `"#rrggbb"`, a railing's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

/// A colour for every drawn library model of one id: its texture times `tint`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelTint {
    pub id: String,
    pub tint: [f64; 3],
}

impl ModelTint {
    /// The tint with each component in 0 to 1.5.
    pub fn factors(&self) -> [f64; 3] {
        self.tint.map(|c| c.clamp(0., 1.5))
    }
}

/// A placed prop: what, where, and the compass heading its front faces (degrees clockwise from north; a sign's plate
/// faces that way, a stack's long side runs across it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prop {
    pub e: f64,
    pub n: f64,
    #[serde(default)]
    pub yaw: f64,
    #[serde(flatten)]
    pub kind: Kind,
}

/// What a prop is. The words match the `--props` hand list's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// A plate on a post.
    Sign {
        #[serde(default)]
        shape: Shape,
        #[serde(default)]
        plate: Plate,
        #[serde(default)]
        symbol: Symbol,
    },
    /// A red and white chevron board; `right`: the arrow points to the right.
    Chevron {
        #[serde(default)]
        right: bool,
    },
    /// A white marker post with a black band.
    Marker,
    /// A slim lamp post with a head over the road.
    Lamp,
    /// A log stack `len` metres long.
    Logs {
        #[serde(default = "default_logs")]
        len: u8,
    },
    /// Round bales.
    Bales {
        #[serde(default = "default_count")]
        count: u8,
        #[serde(default)]
        pyramid: bool,
        #[serde(default)]
        wrap: Wrap,
    },
    Bench,
    Bollard,
    PostBox,
    WasteBasket,
    /// A model from the props library ([`Index`]), by its id, scaled by `scale` over the index's own size.
    Model {
        id: String,
        #[serde(default = "default_scale")]
        scale: f64,
    },
}

fn default_scale() -> f64 {
    1.
}

fn default_logs() -> u8 {
    4
}

fn default_count() -> u8 {
    1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Warning,
    Diamond,
    Round,
    Rect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Plate {
    #[default]
    White,
    Blue,
    Yellow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Symbol {
    #[default]
    Bar,
    Bend,
    None,
    /// No parking: with a `round` `blue` plate, a red rim and one red stripe.
    NoParking,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wrap {
    #[default]
    White,
    Green,
    Black,
    Straw,
}

/// A disc on the ground within which the build drops the generated objects of the listed classes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Remove {
    pub e: f64,
    pub n: f64,
    /// Radius, metres.
    pub r: f64,
    #[serde(default = "Class::all")]
    pub what: Vec<Class>,
}

/// The generated objects a [`Remove`] disc can drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// Trees (conifers, broadleaves).
    Trees,
    /// Shrubs, hedges' shrubs and the understorey.
    Shrubs,
    /// Verge grass strips and tufts.
    Grass,
    /// Generated props (OSM furniture, listed signs, poles' lamps), not the ones these edits place.
    Props,
    /// Generated fences (OSM, PICC, the `--fences` list): the line is cut where it crosses the disc. Not in [`Class::all`].
    Fences,
    /// Generated walls (OSM, PICC), cut the same way. Not in [`Class::all`].
    Walls,
    /// Generated guard rails (OSM, the `--guardrails` list), cut the same way. Not in [`Class::all`].
    Guardrails,
}

impl Class {
    pub fn all() -> Vec<Class> {
        vec![Class::Trees, Class::Shrubs, Class::Grass, Class::Props]
    }
}

impl Remove {
    /// Whether the disc drops an object of `class` at `(e, n)`.
    pub fn drops(&self, class: Class, e: f64, n: f64) -> bool {
        self.what.contains(&class) && (e - self.e).hypot(n - self.n) <= self.r
    }
}

/// An entry seen while merging: what it is, the points that identify it, the tolerance and its OSM way.
type Seen = (&'static str, Vec<[f64; 2]>, f64, Option<i64>);

impl Edits {
    pub fn new(stage: &str) -> Edits {
        Edits { version: VERSION, stage: stage.to_owned(), ..Edits::default() }
    }

    /// Whether any disc drops an object of `class` at `(e, n)`, or a patch drops the grass or shrub there.
    pub fn drops(&self, class: Class, e: f64, n: f64) -> bool {
        self.remove.iter().any(|r| r.drops(class, e, n))
            || (matches!(class, Class::Grass | Class::Shrubs) && self.patches.iter().any(|p| p.contains(e, n)))
    }

    pub fn from_json(text: &str) -> Result<Edits, String> {
        let edits: Edits = serde_json::from_str(text).map_err(|e| format!("edits: {e}"))?;
        if !(1..=VERSION).contains(&edits.version) {
            return Err(format!("edits: version {} (this build reads 1 to {VERSION})", edits.version));
        }
        Ok(Edits { version: VERSION, ..edits })
    }

    pub fn to_json(&self) -> String {
        let versioned = Edits { version: VERSION, ..self.clone() };
        serde_json::to_string_pretty(&versioned).expect("edits serialise")
    }

    pub fn load(path: &Path) -> Result<Edits, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Edits::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The files `paths` name: a directory stands for its `*.json` files; all sorted by file name, so the merge order is
    /// fixed. Of two files of one name the later path's stands in for the earlier.
    pub fn files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
        let mut files: Vec<PathBuf> = Vec::new();
        for p in paths {
            let named = if p.is_dir() {
                let read = std::fs::read_dir(p).map_err(|e| format!("{}: {e}", p.display()))?;
                read.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|f| f.is_file() && f.extension().is_some_and(|x| x == "json"))
                    .collect()
            } else {
                vec![p.clone()]
            };
            files.retain(|f| named.iter().all(|n| n.file_name() != f.file_name()));
            files.extend(named);
        }
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        Ok(files)
    }

    /// The merge of the files `paths` name (see [`Edits::files`]) and the warnings for conflicting entries.
    pub fn load_many(paths: &[PathBuf]) -> Result<(Edits, Vec<String>), String> {
        let parts = Edits::files(paths)?
            .iter()
            .map(|f| {
                Ok((
                    f.file_name().map_or_else(|| f.display().to_string(), |n| n.to_string_lossy().into()),
                    Edits::load(f)?,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Edits::merge(parts))
    }

    /// Entries of all `parts` (name, edits) side by side in the order given. Entries of two parts that address the same thing
    /// (a building by OSM way or within [`BUILDING_RADIUS`], a tree within [`TREE_RADIUS`] of one of the same class, props
    /// and additions within 0.3 m, lines and polygons with the same ends) each give a warning naming the files.
    pub fn merge(parts: Vec<(String, Edits)>) -> (Edits, Vec<String>) {
        let mut out = Edits::new("");
        let mut warnings = Vec::new();
        // The entries so far, by kind: (file, a name, points that identify it, tolerance).
        let mut seen: Vec<(String, Seen)> = Vec::new();
        for (file, e) in parts {
            if out.stage.is_empty() {
                out.stage = e.stage.clone();
            }
            if out.bake.is_empty() {
                out.bake = e.bake.clone();
            }
            let mut mine: Vec<Seen> = Vec::new();
            let ends = |l: &[[f64; 2]]| vec![l[0], l[l.len() - 1]];
            mine.extend(e.props.iter().map(|p| ("prop", vec![[p.e, p.n]], 0.3, None)));
            mine.extend(
                e.building_edits
                    .iter()
                    .map(|b| ("building edit", vec![[b.e, b.n]], b.radius.unwrap_or(BUILDING_RADIUS), b.osm)),
            );
            mine.extend(e.building_adds.iter().map(|b| ("building add", vec![[b.e, b.n]], 0.3, None)));
            mine.extend(e.tree_edits.iter().map(|t| {
                (
                    if t.class == TreeClass::Shrub { "shrub edit" } else { "tree edit" },
                    vec![[t.e, t.n]],
                    t.radius.unwrap_or(TREE_RADIUS),
                    None,
                )
            }));
            mine.extend(e.tree_adds.iter().map(|t| ("tree add", vec![[t.e, t.n]], 0.3, None)));
            for (name, lines) in [
                ("hedge", e.hedges.iter().map(|h| &h.line).collect::<Vec<_>>()),
                ("fence", e.fences.iter().map(|h| &h.line).collect()),
                ("wall", e.walls.iter().map(|h| &h.line).collect()),
            ] {
                mine.extend(lines.into_iter().filter(|l| !l.is_empty()).map(|l| (name, ends(l), 1., None)));
            }
            mine.extend(
                e.patches.iter().filter(|p| !p.polygon.is_empty()).map(|p| ("patch", ends(&p.polygon), 1., None)),
            );
            mine.extend(
                e.covers.iter().filter(|p| !p.polygon.is_empty()).map(|p| ("cover", ends(&p.polygon), 1., None)),
            );
            mine.extend(e.trims.iter().filter(|p| !p.polygon.is_empty()).map(|p| ("trim", ends(&p.polygon), 1., None)));
            for (name, pts, tol, osm) in &mine {
                for (other, (oname, opts, otol, oosm)) in &seen {
                    let same = *other != file
                        && oname == name
                        && match (osm, oosm) {
                            (Some(a), Some(b)) => a == b,
                            _ => {
                                pts.len() == opts.len()
                                    && pts
                                        .iter()
                                        .zip(opts)
                                        .all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) <= tol.max(*otol))
                            }
                        };
                    if same {
                        warnings.push(format!(
                            "edits: {name} at {:.1}, {:.1} is in both {other} and {file} (both apply, {file} last)",
                            pts[0][0], pts[0][1]
                        ));
                    }
                }
            }
            seen.extend(mine.into_iter().map(|m| (file.clone(), m)));
            out.props.extend(e.props);
            out.remove.extend(e.remove);
            out.building_edits.extend(e.building_edits);
            out.building_adds.extend(e.building_adds);
            out.tree_edits.extend(e.tree_edits);
            out.tree_adds.extend(e.tree_adds);
            out.hedges.extend(e.hedges);
            out.remove_osm.extend(e.remove_osm);
            out.patches.extend(e.patches);
            out.covers.extend(e.covers);
            out.trims.extend(e.trims);
            out.overgrown.extend(e.overgrown);
            out.overhang.extend(e.overhang);
            out.fences.extend(e.fences);
            out.poles.extend(e.poles);
            out.walls.extend(e.walls);
            out.model_tints.extend(e.model_tints);
            out.parapets.extend(e.parapets);
        }
        (out, warnings)
    }

    /// Writes the file through a temporary one beside it, so a crash never leaves it half written.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json() + "\n").map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The props library: the models a stage's edits can place, from local asset folders (never committed). The index file
/// sits in the library's folder; `path`s are relative to it. `rbr-track-maker props-index` writes it; the viewer's edit mode
/// lists it; the build draws the models it names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub version: u32,
    pub models: Vec<Model>,
}

/// One model of the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// Stable id the edits refer to, e.g. `polyhaven/park_bench_01`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Grouping in the editor's palette (e.g. `furniture`, `farm`, `vehicles`, `nature`, `roadworks`, `rally`).
    pub category: String,
    /// The model file (glTF or GLB), relative to the index's folder.
    pub path: String,
    /// Metres per model unit, so that `scale` 1 in an edit gives the real size.
    #[serde(default = "default_scale")]
    pub unit: f64,
    /// The scaled model's box (metres): width across its front, depth along its front, height. The overlay draws it and
    /// the build's collider is it.
    pub size: [f64; 3],
    /// Whether it collides near the road (a bench does, a tuft of flowers does not).
    #[serde(default = "default_true")]
    pub collides: bool,
    pub licence: String,
    /// The credit line the stage carries (authors, source).
    pub credit: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
}

fn default_true() -> bool {
    true
}

impl Index {
    pub fn get(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn from_json(text: &str) -> Result<Index, String> {
        let index: Index = serde_json::from_str(text).map_err(|e| format!("props index: {e}"))?;
        if index.version != INDEX_VERSION {
            return Err(format!("props index: version {} (this build reads {INDEX_VERSION})", index.version));
        }
        Ok(index)
    }

    pub fn load(path: &Path) -> Result<Index, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Index::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The model file of `model` for an index loaded from `index_path`.
    pub fn file(index_path: &Path, model: &Model) -> std::path::PathBuf {
        index_path.parent().unwrap_or(Path::new(".")).join(&model.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_round_trips_and_defaults_fill_in() {
        let text = r#"{
            "version": 1,
            "props": [
                {"kind": "sign", "e": 748900.5, "n": 621700.25, "yaw": 90, "shape": "round", "plate": "blue"},
                {"kind": "bales", "e": 1, "n": 2, "count": 6, "wrap": "green"},
                {"kind": "marker", "e": 3, "n": 4},
                {"kind": "sign", "e": 5, "n": 6, "shape": "round", "plate": "blue", "symbol": "no_parking"}
            ],
            "remove": [{"e": 10, "n": 20, "r": 3}, {"e": 0, "n": 0, "r": 1, "what": ["trees"]}]
        }"#;
        let edits = Edits::from_json(text).unwrap();
        assert_eq!(edits.props[0].kind, Kind::Sign { shape: Shape::Round, plate: Plate::Blue, symbol: Symbol::Bar });
        assert_eq!(edits.props[1].kind, Kind::Bales { count: 6, pyramid: false, wrap: Wrap::Green });
        assert_eq!(edits.props[2].yaw, 0.);
        let no_parking = Kind::Sign { shape: Shape::Round, plate: Plate::Blue, symbol: Symbol::NoParking };
        assert_eq!(edits.props[3].kind, no_parking);
        assert_eq!(edits.remove[0].what, Class::all());
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
    }

    #[test]
    fn a_disc_drops_only_its_classes_within_its_radius() {
        let mut edits = Edits::new("TM_test");
        edits.remove.push(Remove { e: 0., n: 0., r: 2., what: vec![Class::Trees] });
        assert!(edits.drops(Class::Trees, 1., 1.));
        assert!(!edits.drops(Class::Trees, 2., 1.));
        assert!(!edits.drops(Class::Shrubs, 0., 0.));
        edits.remove.push(Remove { e: 50., n: 0., r: 2., what: vec![Class::Walls] });
        assert!(edits.drops(Class::Walls, 50., 1.) && !edits.drops(Class::Fences, 50., 1.));
        assert!(!edits.drops(Class::Walls, 1., 1.));
    }

    #[test]
    fn a_model_prop_and_an_index_read() {
        let edits = Edits::from_json(
            r#"{"version": 1, "props": [{"kind": "model", "e": 1, "n": 2, "yaw": 10, "id": "polyhaven/park_bench_01"}]}"#,
        )
        .unwrap();
        assert_eq!(edits.props[0].kind, Kind::Model { id: "polyhaven/park_bench_01".into(), scale: 1. });
        let index = Index::from_json(
            r#"{"version": 1, "models": [{"id": "polyhaven/park_bench_01", "name": "Park bench", "category": "furniture",
            "path": "polyhaven/park_bench_01/lo/park_bench_01.gltf", "size": [1.8, 0.7, 0.9], "licence": "CC0 1.0",
            "credit": "Poly Haven"}]}"#,
        )
        .unwrap();
        let bench = index.get("polyhaven/park_bench_01").unwrap();
        assert!(bench.collides && bench.unit == 1.);
        assert_eq!(
            Index::file(Path::new("/lib/props-index.json"), bench),
            Path::new("/lib/polyhaven/park_bench_01/lo/park_bench_01.gltf")
        );
    }

    #[test]
    fn a_version_1_file_reads_as_version_2_and_keeps_its_content() {
        let v1 =
            r#"{"version": 1, "props": [{"kind": "marker", "e": 3, "n": 4}], "remove": [{"e": 1, "n": 2, "r": 3}]}"#;
        let edits = Edits::from_json(v1).unwrap();
        assert_eq!(edits.version, VERSION);
        assert_eq!((edits.props.len(), edits.remove.len()), (1, 1));
        assert!(edits.building_edits.is_empty() && edits.hedges.is_empty());
        // An empty v2 file writes none of the new sections.
        let text = Edits::new("x").to_json();
        assert!(!text.contains("building") && !text.contains("hedges") && !text.contains("patches"));
    }

    #[test]
    fn the_version_2_entries_round_trip_with_their_defaults() {
        let text = r##"{
            "version": 2,
            "building_edits": [
                {"e": 1, "n": 2, "osm": 77, "to": [5, 6], "yaw": 30, "size": [9, 7], "eave": 5.5, "roof": "terracotta",
                 "pitch": 40, "walls": "render", "colour": "#c8b89a"},
                {"e": 3, "n": 4, "remove": true}
            ],
            "building_adds": [{"e": 7, "n": 8, "yaw": 90, "storeys": 2, "walls": "cladding", "colour": "#405040"}],
            "tree_edits": [{"e": 1, "n": 1, "kind": "conifer", "species": "Picea abies", "height": 20, "crown": 2.5},
                           {"e": 2, "n": 2, "class": "shrub", "remove": true}],
            "tree_adds": [{"e": 9, "n": 9, "kind": "shrub"}, {"e": 8, "n": 8}],
            "hedges": [{"line": [[0, 0], [10, 0]], "type": "beech", "trimmed": true}],
            "remove_osm": [1319859333],
            "patches": [{"polygon": [[0, 0], [10, 0], [10, 10], [0, 10]], "ground": "gravel"}]
        }"##;
        let edits = Edits::from_json(text).unwrap();
        let b = &edits.building_edits[0];
        assert_eq!(
            (b.osm, b.to, b.size, b.style.roof, b.style.walls),
            (Some(77), Some([5., 6.]), Some([9., 7.]), Some(Roof::Terracotta), Some(Walls::Render))
        );
        assert_eq!(b.style.rgb(), Some([0xc8, 0xb8, 0x9a]));
        assert!(edits.building_edits[1].remove && edits.building_edits[1].style.is_empty());
        assert_eq!(edits.building_adds[0].style.walls, Some(Walls::Cladding));
        assert_eq!(edits.tree_edits[0].kind, Some(TreeKind::Conifer));
        assert_eq!(edits.tree_edits[1].class, TreeClass::Shrub);
        assert_eq!(edits.tree_adds[0].size(), (1.8, 0.9));
        assert_eq!(edits.tree_adds[1].size(), (12., 4.));
        assert_eq!((edits.hedges[0].height, edits.hedges[0].width, edits.hedges[0].kind.as_str()), (1.8, 1.2, "beech"));
        assert_eq!(edits.patches[0].ground, Ground::Gravel);
        assert_eq!(edits.remove_osm, [1319859333]);
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
    }

    #[test]
    fn hedges_cover_their_width_and_patches_drop_grass_and_shrubs_only() {
        let mut edits = Edits::new("t");
        edits.hedges.push(Hedge {
            line: vec![[0., 0.], [10., 0.]],
            kind: String::new(),
            height: 1.8,
            width: 1.2,
            trimmed: false,
        });
        assert!(edits.hedges[0].covers(5., 1.) && !edits.hedges[0].covers(5., 1.5) && !edits.hedges[0].covers(12., 0.));
        edits.patches.push(Patch { polygon: vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]], ground: Ground::Lawn });
        assert!(edits.drops(Class::Grass, 5., 5.) && edits.drops(Class::Shrubs, 5., 5.));
        assert!(!edits.drops(Class::Trees, 5., 5.) && !edits.drops(Class::Grass, 11., 5.));
    }

    #[test]
    fn fences_walls_and_loose_patches_round_trip_with_their_defaults() {
        let text = r#"{"version": 2,
            "fences": [{"line": [[0, 0], [10, 0]]}, {"line": [[0, 5], [10, 5]], "type": "mesh", "height": 1.8},
                       {"line": [[0, 9], [4, 9]], "type": "concrete_post_wire"}, {"line": [[0, 2], [4, 2]], "type": "picket"},
                       {"line": [[0, 3], [4, 3]], "type": "post_rail"}, {"line": [[0, 4], [4, 4]], "type": "tape"},
                       {"line": [[0, 6], [4, 6]], "type": "bars"}, {"line": [[0, 7], [4, 7]], "type": "rally_tape"},
                       {"line": [[0, 8], [4, 8]], "type": "net", "height": 1.0}],
            "walls": [{"line": [[0, 0], [15, 0]]}, {"line": [[0, 1], [15, 1]], "type": "concrete", "height": 1.8, "thickness": 0.6}],
            "patches": [{"polygon": [[0, 0], [5, 0], [5, 5]], "ground": "dirt"}]}"#;
        let edits = Edits::from_json(text).unwrap();
        assert_eq!((edits.fences[0].kind, edits.fences[0].height), (FenceType::WoodPostWire, 1.2));
        assert_eq!((edits.fences[1].kind, edits.fences[1].height), (FenceType::Mesh, 1.8));
        assert_eq!(edits.fences[2].kind, FenceType::ConcretePostWire);
        assert_eq!(edits.fences[3].kind, FenceType::Picket);
        assert_eq!((edits.fences[4].kind, edits.fences[5].kind), (FenceType::PostRail, FenceType::Tape));
        assert_eq!((edits.fences[6].kind, edits.fences[6].height), (FenceType::Bars, 1.2));
        assert_eq!((edits.fences[7].kind, edits.fences[8].kind), (FenceType::RallyTape, FenceType::Net));
        assert_eq!(
            (edits.walls[0].kind, edits.walls[0].height, edits.walls[0].thickness),
            (WallType::Drystone, 1.2, 0.4)
        );
        assert_eq!((edits.walls[1].kind, edits.walls[1].thickness), (WallType::Concrete, 0.6));
        assert!(edits.patches[0].ground.loose() && !Ground::Lawn.loose() && !Ground::Pasture.loose());
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
        assert!(Edits::from_json(r#"{"version": 2, "walls": [{"line": [], "type": "glass"}]}"#).is_err());
        // Files without them still read, and an empty file writes neither section.
        assert!(!Edits::new("x").to_json().contains("fences") && !Edits::new("x").to_json().contains("walls"));
    }

    #[test]
    fn several_files_merge_in_name_order_and_conflicts_warn() {
        let dir = std::env::temp_dir().join(format!("rbr-edits-merge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write(
            "b.json",
            r#"{"version": 2, "building_edits": [{"e": 100.5, "n": 200, "roof": "metal"}], "tree_adds": [{"e": 1, "n": 1}]}"#,
        );
        write(
            "a.json",
            r#"{"version": 2, "building_edits": [{"e": 100, "n": 200, "roof": "slate"}, {"e": 500, "n": 5, "osm": 7}],
            "props": [{"kind": "marker", "e": 3, "n": 4}], "fences": [{"line": [[0, 0], [9, 0]]}],
            "trims": [{"polygon": [[0, 0], [9, 0], [9, 1]], "max_height": 1.5}]}"#,
        );
        write(
            "c.json",
            r#"{"version": 1, "props": [{"kind": "bollard", "e": 3.1, "n": 4}], "fences": [{"line": [[0, 0.2], [9, 0]]}],
            "trims": [{"polygon": [[0, 0.2], [9, 0], [9, 1]], "max_height": 2.0}]}"#,
        );
        write("notes.txt", "not json");
        let (edits, warnings) = Edits::load_many(std::slice::from_ref(&dir)).unwrap();
        // a, then b, then c: the first building edit is a's.
        assert_eq!((edits.building_edits.len(), edits.building_edits[0].style.roof), (3, Some(Roof::Slate)));
        assert_eq!((edits.props.len(), edits.fences.len(), edits.tree_adds.len()), (2, 2, 1));
        assert_eq!(edits.trims.len(), 2);
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("building edit") && w.contains("a.json") && w.contains("b.json")));
        assert!(warnings.iter().any(|w| w.contains("fence") && w.contains("c.json")));
        assert!(warnings.iter().any(|w| w.contains("prop")));
        assert!(warnings.iter().any(|w| w.contains("trim") && w.contains("a.json") && w.contains("c.json")));
        // The same files named one by one, in another order, merge the same way.
        let (again, _) =
            Edits::load_many(&[dir.join("c.json"), dir.join("a.json"), dir.join("b.json"), dir.join("a.json")])
                .unwrap();
        assert_eq!(again, edits);
        // A file of a name the folder holds, named after the folder, stands in for the folder's.
        let draft = dir.join("draft");
        std::fs::create_dir_all(&draft).unwrap();
        std::fs::write(draft.join("b.json"), r#"{"version": 2, "tree_adds": [{"e": 1, "n": 1}, {"e": 5, "n": 5}]}"#)
            .unwrap();
        let (drafted, _) = Edits::load_many(&[dir.clone(), draft.join("b.json")]).unwrap();
        assert_eq!((drafted.building_edits.len(), drafted.tree_adds.len()), (2, 2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_version_is_refused() {
        assert!(Edits::from_json(r#"{"version": 3}"#).is_err());
        assert!(Edits::from_json(r#"{"version": 0}"#).is_err());
        assert!(Edits::from_json(r#"{"version": 1, "props": [{"kind": "rocket", "e": 0, "n": 0}]}"#).is_err());
    }

    #[test]
    fn overgrown_parses_and_selects_by_polygon() {
        let text = r#"{"version": 2, "overgrown": [{"polygon": [[0, 0], [10, 0], [10, 10], [0, 10]]},
            {"polygon": [[0, 0], [1, 0], [1, 1]], "height": [4, 3]}]}"#;
        let edits = Edits::from_json(text).unwrap();
        assert_eq!((edits.overgrown[0].height, edits.overgrown[1].height), (None, Some([4., 3.])));
        assert!(edits.overgrown[0].contains(5., 5.) && !edits.overgrown[0].contains(11., 5.));
        assert!(!Edits::new("x").to_json().contains("overgrown"));
    }

    #[test]
    fn overhang_parses_and_selects_by_distance() {
        let text = r#"{"version": 2, "overhang": [{"e": 10, "n": 0}, {"e": 0, "n": 0, "radius": 1}]}"#;
        let edits = Edits::from_json(text).unwrap();
        assert!(edits.overhang[0].contains(12.9, 0.) && !edits.overhang[0].contains(13.1, 0.));
        assert!(!edits.overhang[1].contains(1.1, 0.));
        assert!(!Edits::new("x").to_json().contains("overhang"));
    }

    #[test]
    fn parapets_parse_with_stone_where_a_side_is_not_named() {
        let text = r##"{"version": 2, "parapets": [{"e": 1, "n": 2, "left": "railing", "colour": "#3f6b4a"},
            {"e": 3, "n": 4, "right": "none"}]}"##;
        let edits = Edits::from_json(text).unwrap();
        let p = &edits.parapets;
        assert_eq!((p[0].left, p[0].right), (ParapetType::Railing, ParapetType::Stone));
        assert_eq!(p[0].colour.as_deref().and_then(hex_rgb), Some([0x3f, 0x6b, 0x4a]));
        assert_eq!((p[1].left, p[1].right, p[1].colour.as_deref()), (ParapetType::Stone, ParapetType::None, None));
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
        assert!(!Edits::new("x").to_json().contains("parapets"));
        assert!(Edits::from_json(r#"{"version": 2, "parapets": [{"e": 1, "n": 2, "left": "glass"}]}"#).is_err());
    }

    #[test]
    fn model_tints_parse_and_clamp() {
        let text = r#"{"version": 2, "model_tints": [{"id": "sketchfab/log_pile", "tint": [0.55, 0.5, 2]}]}"#;
        let edits = Edits::from_json(text).unwrap();
        assert_eq!(edits.model_tints[0].id, "sketchfab/log_pile");
        assert_eq!(edits.model_tints[0].factors(), [0.55, 0.5, 1.5]);
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
        assert!(!Edits::new("x").to_json().contains("model_tints"));
        assert!(Edits::from_json(r#"{"version": 2, "model_tints": [{"id": "a", "tint": [1, 1]}]}"#).is_err());
    }

    #[test]
    fn poles_parse_with_their_defaults() {
        let text = r#"{"version": 2, "poles": [{"line": [[0, 0], [30, 0]]},
            {"line": [[5, 5]], "type": "concrete", "height": 10, "wires": false}, {"line": [[9, 9]], "type": "none", "lamp": true}]}"#;
        let edits = Edits::from_json(text).unwrap();
        let p = &edits.poles;
        assert_eq!((p[0].kind, p[0].height, p[0].wires, p[0].line.len()), (PoleType::Wood, 8., true, 2));
        assert_eq!((p[1].kind, p[1].height, p[1].wires), (PoleType::Concrete, 10., false));
        assert_eq!((p[2].kind, p[0].lamp, p[2].lamp), (PoleType::Remove, false, true));
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
        assert!(!Edits::new("x").to_json().contains("poles"));
    }

    #[test]
    fn trims_parse_with_defaults_merge_and_clamp_the_drawn_height() {
        let text = r#"{"version": 2, "trims": [
            {"polygon": [[0, 0], [10, 0], [10, 10], [0, 10]], "max_height": 1.5, "trimmed": true},
            {"polygon": [[0, 0], [4, 0], [4, 4]], "max_height": 2.0, "min_height": 1.0}]}"#;
        let edits = Edits::from_json(text).unwrap();
        assert_eq!((edits.trims[0].min_height, edits.trims[0].trimmed), (None, true));
        assert_eq!(edits.trims[0].range(), [0., 1.5]);
        assert_eq!((edits.trims[1].min_height, edits.trims[1].trimmed), (Some(1.), false));
        assert_eq!(edits.trims[1].range(), [1., 2.]);
        assert!(edits.trims[0].contains(5., 5.) && !edits.trims[0].contains(11., 5.));
        // The ends the wrong way round still read.
        let swapped = Edits::from_json(
            r#"{"version": 2, "trims": [{"polygon": [[0, 0], [1, 0], [1, 1]], "max_height": 1.0, "min_height": 2.0}]}"#,
        )
        .unwrap();
        assert_eq!(swapped.trims[0].range(), [1., 2.]);
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
        assert!(Edits::from_json(r#"{"version": 2, "trims": [{"polygon": [], "max_height": "tall"}]}"#).is_err());
        assert!(!Edits::new("x").to_json().contains("trims"));
    }

    #[test]
    fn covers_parse_with_defaults_and_merge() {
        let text = r#"{"version": 2, "covers": [
            {"polygon": [[0, 0], [10, 0], [10, 10], [0, 10]], "kind": "bracken"},
            {"polygon": [[0, 0], [4, 0], [4, 4]], "kind": "scrub", "density": 0.5, "height": [1, 2]}]}"#;
        let edits = Edits::from_json(text).unwrap();
        assert_eq!(
            (edits.covers[0].kind, edits.covers[0].density, edits.covers[0].height),
            (CoverKind::Bracken, 1., None)
        );
        assert_eq!((edits.covers[1].density, edits.covers[1].height), (0.5, Some([1., 2.])));
        assert!(edits.covers[0].contains(5., 5.) && !edits.covers[0].contains(11., 5.));
        assert_eq!(Edits::from_json(&edits.to_json()).unwrap(), edits);
        assert!(Edits::from_json(r#"{"version": 2, "covers": [{"polygon": [], "kind": "moss"}]}"#).is_err());
        assert!(!Edits::new("x").to_json().contains("covers"));
    }
}

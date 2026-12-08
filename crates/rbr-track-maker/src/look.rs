//! How the road looks beyond its asphalt: a small JSON read from the video (`--road-look FILE`), by route metres.
//!
//! ```json
//! { "tint": [1.05, 1.0, 0.9],
//!   "sections": [{ "from": 0, "to": 250, "gain": 0.45, "litter": 0.1 }],
//!   "markings": [{ "kind": "edge", "from": 9650, "to": 11350, "side": "right", "width": 0.13 },
//!                { "kind": "centre", "from": 10650, "to": 11350, "style": "solid" }],
//!   "verges": [{ "from": 7200, "to": 7650, "side": "left", "kind": "grazed" }],
//!   "rails": [{ "from": 3120, "to": 3190, "side": "right", "yellow": true }],
//!   "gutters": [{ "from": 4410, "to": 4475, "side": "left", "width": 0.4 }],
//!   "widths": [{ "from": 2900, "to": 3000, "width": 4.4, "_why": "street view s2925 looking down" }],
//!   "mouths": 0.8,
//!   "damp": [{ "from": 7400, "to": 8800, "strength": 0.5 }],
//!   "surface": { "tracks": 0.5, "leaves": 0.5, "grain": 0.6 },
//!   "finish": { "normal": 1.0, "sheen": 0.5 } }
//! ```
//! A section may also be set by hand (all optional; absent: the build is unchanged, byte for byte):
//! `tint` [r, g, b] multiplies the road's colour there (half of it over the first and last metres of the section: [`RAMP`]);
//! `condition` is `fresh`, `worn`, `patched`, `rough` or `new` (the wear variants 0 to 4 of [`crate::roadwear`]: plain with
//! old fills and few cracks, plain with other cracks, new patches and a cut across, a trench and more cracks, a
//! resurfaced road without any);
//! `dirt` {`kind` mud, gravel, leaves or soil (a lane's dirty edges and middle), `amount` 0..1, `side` left, right, both or centre} draws a cover along the
//! section from its aprons' textures (drawn only, no surface ids); `grip` (`clean`, `edge`, `damp` or `dirty`) sets the
//! collision's surface id on the section's paved strip (the road's own, 45, 53 or 85), thinning out over [`RAMP`] at its ends;
//! `crown` (0..1) draws a strip of low grass and moss down the middle, the share of the width it takes at its widest
//! (default [`CROWN`] on an unpaved stretch, grip gravel or dirt, else 0; drawn only, in the road texture);
//! `relief` (0..2, default 1) scales the driven relief tied to the drawn wear there (`crate::relief`: potholes, repairs,
//! trenches, the alligator's and the unpaved lane's short fields; 0: the surface as without it, the field and the sag
//! of the condition stay).
//! `tint` multiplies the road texture's colour; `albedo` (3 numbers, optional) is the road's colour in the imagery taken in place of the one measured along the route (which differs between a piece and the stage, so the gains below would not carry over); a section's `gain` is the light the road takes there (`ReRbrLight`,
//! default 1) and `litter` how many leaves lie on it (0..1, 0.1 where no section reaches); markings are the paint
//! drawn over the road: edge lines (`side` left, right or both, the default; as seen driving the stage's direction) and a
//! centre line (`style` dashed, the default, solid, or warning: the short close dashes before a solid line,
//! [`WARNING_DASH`]; dashes lie on the route's metres, so markings that meet keep one rhythm); `width` in metres
//! overrides the line's width. Drawn only: no collision, no surface ids.
//! `verges` set the sward beside the road by hand over a stretch (`side` left, right or both, the default): `kind` is
//! `none` (a bare gravel or dirt edge), `mown` (short and even, as by houses), `grazed` (pasture cut or grazed to the
//! asphalt and to the foot of a hedge or fence: short sward, a sparse low fringe), `verge` (left since summer: broken
//! tufts of 0.15-0.3 m) or `rank` (0.4-0.6 m, tall and partly dead, as at a hedge's foot). Every kind but `none` is short
//! for the first 0.3 m from the asphalt. `height` (metres, 0.03-1, optional) sets the side's tufts' height in place of
//! the kind's, to the asphalt's edge (mown and grazed draw no tufts but the grazed fringe). Without one the build
//! decides by what stands there (`crate::sward`). Drawn only.
//! `rails` and `gutters` are guard rails and gutters as the `--guardrails` and `--gutters` files give them (the same
//! fields, read by [`crate::barriers::rails_from_json`] and [`crate::gutters::parse`]), drawn with the files' entries.
//! `widths` set the paved width by hand over a stretch (metres, 1.8-12): about the fitted strip's middle, eased in over
//! [`crate::paved::EASE`] beyond each end, the floors and caps not applied (`crate::paved::hand_widths`). The paved edge
//! moves with it: the ribbon, the collision's road surface, the verge and what stands off the edge.
//!
//! The damp November detail (all absent: the road as before, byte for byte):
//! - `mouths` (0..1) draws gravel, mud and wheel-carried dirt where the side roads and unpaved tracks meet the road,
//!   found at build time from their geometry (drawn only, over the ribbon, under the paint);
//! - `damp` darkens damp patches (under trees, in hollows) and the wheel tracks there, as translucent overlays
//!   over the ribbon (drawn only, under the paint);
//! - `surface` tunes the asphalt itself: `tracks` scales the wheel tracks' darkness (1: as before), `leaves`
//!   scales the leaves on it, `wear` (0: none) adds repaired patches, cracks, damp blotches and a worn gravel edge, `grain` (0: none) adds fine short-wave grain to the diffuse, `contrast` (0..1, default 1) keeps that share of the photo's own stones; `finish.paint` is the markings' light gain, `finish.paint_fresh` (0..1, default 0) how new the paint is (0: worn to bare tarmac in places, 1: whole lines);
//! - `finish` adds a normal map (`normal` 0: none) and the dry road sheen (`sheen`: roughness, absent: none) to the
//!   road's materials. The sheen only shows on opaque draws (the ribbon's alpha edge keeps it translucent), so damp
//!   roads are darkened in the diffuse; a per-pixel wetness needs renderer work.
use rbr_btb_writer::geometry::{Grid, Triangle};
use rbr_btb_writer::road::Line;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub from: f64,
    pub to: f64,
    pub gain: f64,
    pub litter: f64,
    /// The wear variant of the road texture (`None`: drawn from `from`, see [`crate::roadwear::variant_at`]).
    pub road: Option<usize>,
    /// A hand-set colour of the road there (multiplies the texture's, see [`RAMP`]).
    pub tint: Option<[f32; 3]>,
    /// Hand-set dirt along the section.
    pub dirt: Option<Dirt>,
    /// A hand-set grip surface over the paved strip.
    pub grip: Option<GripKind>,
    /// The grass crown down the middle named there, the share of the width at its widest (`None`: [`Look::crown`]'s
    /// default).
    pub crown: Option<f64>,
    /// The factor on the relief tied to the drawn wear there (`None`: 1).
    pub relief: Option<f64>,
    /// The run each hand-set value belongs to (tint, dirt, grip): this section with the touching ones of the same value,
    /// as `(from, to)`. Ramps are measured to a run's ends, not to a section's.
    pub runs: [(f64, f64); 3],
}

/// Indices in [`Section::runs`].
pub const TINT: usize = 0;
pub const DIRT: usize = 1;
pub const GRIP: usize = 2;

/// Metres over which a hand-set section's tint, dirt and grip fade in and out at its ends.
pub const RAMP: f64 = 10.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirtKind {
    Mud,
    Gravel,
    Leaves,
    /// Soil and leaf mould washed and blown onto a lane: thick along the edges it lies at and down the middle, the
    /// wheel paths swept clear.
    Soil,
}

/// Dirt on the road: how much (0..1) and where across it: `side` +1 the left edge, -1 the right, 0 both, 2 the middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dirt {
    pub kind: DirtKind,
    pub amount: f64,
    pub side: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripKind {
    Clean,
    Edge,
    Damp,
    Dirty,
    /// An unpaved stretch of the stage road: the loose ids of `--yards` ([`crate::grip::GRAVEL`], [`crate::grip::DIRT`]).
    Gravel,
    Dirt,
}

impl Section {
    /// How far into the hand-set run `what` ([`TINT`], [`DIRT`], [`GRIP`]) `route` is: 0 at its ends, 1 from [`RAMP`] metres in.
    pub fn ramp(&self, route: f64, what: usize) -> f64 {
        let (from, to) = self.runs[what];
        ((route - from).min(to - route) / RAMP).clamp(0., 1.)
    }

    /// Whether hand-set value `what` is the same on both sections.
    fn same(&self, other: &Section, what: usize) -> bool {
        match what {
            TINT => self.tint == other.tint,
            DIRT => self.dirt.map(|d| (d.kind, d.side)) == other.dirt.map(|d| (d.kind, d.side)),
            _ => self.grip == other.grip,
        }
    }
}

/// A colour on a grid of 1/32, so equal tints share a texture.
fn quantised(t: [f32; 3]) -> [f32; 3] {
    t.map(|c| (c * 32.).round() / 32.)
}

/// A stretch of verge whose sward is set by hand: the sides it holds for (left, right), the kind and the tufts' height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verge {
    pub from: f64,
    pub to: f64,
    pub sides: [bool; 2],
    pub kind: crate::sward::Kind,
    pub height: Option<f64>,
}

/// A stretch whose paved width is set by hand, metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Width {
    pub from: f64,
    pub to: f64,
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marking {
    pub centre: bool,
    pub from: f64,
    pub to: f64,
    /// Edge lines: the sides painted, +1 left, -1 right, as seen driving forward.
    pub sides: Vec<f64>,
    /// Centre line: the dashes' pattern (its length, the dash in it, metres), none for one unbroken strip.
    pub dash: Option<(f64, f64)>,
    /// Line width in metres, the default of its kind where none.
    pub width: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Damp {
    pub from: f64,
    pub to: f64,
    /// How dark the patch goes (0..1, the overlay's coverage).
    pub strength: f64,
}

/// How the asphalt itself renders: wheel tracks, leaves and fine grain.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    /// The wheel tracks' darkness (1: as before, 0: none).
    pub tracks: f64,
    /// The leaves' density (1: as before, 0: none).
    pub leaves: f64,
    /// Fine short-wave grain in the diffuse (0: none).
    pub grain: f64,
    /// How much of the photo's own texture is kept (1: all).
    pub contrast: f64,
    /// Repairs, cracks, damp blotches and the worn gravel edge (0: none, as before).
    pub wear: f64,
}

impl Default for Surface {
    fn default() -> Self {
        Surface { tracks: 1., leaves: 1., grain: 0., contrast: 1., wear: 0. }
    }
}

/// The road materials' finish: a normal map and the dry road sheen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Finish {
    /// The normal map's strength (0: no normal map).
    pub normal: f64,
    /// The dry road sheen's roughness (`ReRbrSheen`; `None`: none).
    pub sheen: Option<f64>,
    /// The paint's light gain (`None`: unlit by the road's gains, full white).
    pub paint: Option<f64>,
    /// How fresh the paint is (0, the default: worn, speckled to bare tarmac; 1: new, whole lines).
    pub paint_fresh: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Look {
    pub tint: [f32; 3],
    /// The road's colour in the imagery, fixed (`None`: measured along the route, which differs from piece to piece).
    pub albedo: Option<[f32; 3]>,
    pub sections: Vec<Section>,
    /// The distinct hand-set tints sections take (the half tint of a ramp and the full one), by index + 1 in a material key.
    pub tints: Vec<[f32; 3]>,
    pub markings: Vec<Marking>,
    /// The verges' sward set by hand, by route metres (`crate::sward`).
    pub verges: Vec<Verge>,
    /// Paved widths set by hand, by route metres.
    pub widths: Vec<Width>,
    /// Guard rails and gutters by route metres, joining the `--guardrails` and `--gutters` lists.
    pub rails: Vec<crate::barriers::Rail>,
    pub gutters: Vec<crate::gutters::Run>,
    /// Dirt aprons at the side-road and track mouths (0: none), found at build time.
    pub mouths: f64,
    /// Damp patches by route metres.
    pub damp: Vec<Damp>,
    pub surface: Surface,
    pub finish: Finish,
}

/// An unpaved stretch's grass crown where its section names none: a quarter of the width at its widest (the onboard's
/// farm and forest tracks, Theux s 868, s 1133).
pub const CROWN: f64 = 0.25;
/// The crown's steps over 0..1 (sections of nearly one crown share a texture).
pub const CROWN_STEPS: usize = 21;

/// The light gain of a road in open country (`road-look-auto.py`'s brightest step).
const OPEN_GAIN: f64 = 0.45;
/// Leaves where no section says.
pub const LITTER: f64 = 0.1;
/// The light gain's steps: sections within one step share a material (fine enough for gains of 0.1: a 0.04 step moved them by a fifth).
const GAIN_STEP: f64 = 0.01;
/// Leaf litter's two textures: bare roads and roads under trees.
const LITTER_LEVELS: [f64; 2] = [0.1, 0.9];

impl Look {
    pub fn load(path: &Path) -> Result<Look, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Look, String> {
        let json: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64);
        let range = |v: &Value| match (number(v, "from"), number(v, "to")) {
            (Some(a), Some(b)) if b > a => Ok((a, b)),
            _ => Err(format!("{v}: needs from < to")),
        };
        let mut look = Look { tint: [1.; 3], ..Look::default() };
        if let Some(t) = json.get("tint").and_then(Value::as_array) {
            let t: Vec<f64> = t.iter().filter_map(Value::as_f64).collect();
            if t.len() != 3 {
                return Err("tint needs 3 numbers".into());
            }
            look.tint = [t[0] as f32, t[1] as f32, t[2] as f32];
        }
        if let Some(a) = json.get("albedo").and_then(Value::as_array) {
            let a: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
            if a.len() != 3 {
                return Err("albedo needs 3 numbers".into());
            }
            look.albedo = Some([a[0] as f32, a[1] as f32, a[2] as f32].map(|c| c.clamp(0.05, 1.)));
        }
        for v in json.get("sections").and_then(Value::as_array).into_iter().flatten() {
            let (from, to) = range(v)?;
            let gain = number(v, "gain").unwrap_or(1.).clamp(0.02, 2.);
            look.sections.push(Section {
                from,
                to,
                gain,
                litter: number(v, "litter").unwrap_or(LITTER).clamp(0., 1.),
                road: number(v, "road").map(|r| (r as usize).min(crate::roadwear::VARIANTS - 1)).or(
                    match v.get("condition").and_then(Value::as_str) {
                        None => None,
                        Some("fresh") => Some(0),
                        Some("worn") => Some(1),
                        Some("patched") => Some(2),
                        Some("rough") => Some(3),
                        Some("new") => Some(crate::roadwear::NEW),
                        Some("broken") => Some(crate::roadwear::BROKEN),
                        other => {
                            return Err(format!("condition fresh, worn, patched, rough, broken or new, not {other:?}"))
                        }
                    },
                ),
                tint: match v.get("tint").and_then(Value::as_array) {
                    None => None,
                    Some(t) => {
                        let t: Vec<f64> = t.iter().filter_map(Value::as_f64).collect();
                        if t.len() != 3 {
                            return Err("a section's tint needs 3 numbers".into());
                        }
                        Some(quantised([t[0] as f32, t[1] as f32, t[2] as f32].map(|c| c.clamp(0.3, 2.))))
                    }
                },
                dirt: match v.get("dirt") {
                    None => None,
                    Some(d) => Some(Dirt {
                        kind: match d.get("kind").and_then(Value::as_str) {
                            Some("mud") => DirtKind::Mud,
                            Some("gravel") => DirtKind::Gravel,
                            Some("leaves") => DirtKind::Leaves,
                            Some("soil") => DirtKind::Soil,
                            other => return Err(format!("dirt kind mud, gravel, leaves or soil, not {other:?}")),
                        },
                        amount: number(d, "amount").unwrap_or(0.5).clamp(0., 1.),
                        side: match d.get("side").and_then(Value::as_str) {
                            Some("left") => 1.,
                            Some("right") => -1.,
                            None | Some("both") => 0.,
                            Some("centre") => 2.,
                            other => return Err(format!("dirt side left, right, both or centre, not {other:?}")),
                        },
                    }),
                },
                grip: match v.get("grip").and_then(Value::as_str) {
                    None => None,
                    Some("clean") => Some(GripKind::Clean),
                    Some("edge") => Some(GripKind::Edge),
                    Some("damp") => Some(GripKind::Damp),
                    Some("dirty") => Some(GripKind::Dirty),
                    Some("gravel") => Some(GripKind::Gravel),
                    Some("dirt") => Some(GripKind::Dirt),
                    other => return Err(format!("grip clean, edge, damp, dirty, gravel or dirt, not {other:?}")),
                },
                crown: number(v, "crown").map(|c| c.clamp(0., 1.)),
                relief: number(v, "relief").map(|r| r.clamp(0., 2.)),
                runs: [(from, to); 3],
            });
        }
        // Touching sections of one hand-set value are one run.
        for what in [TINT, DIRT, GRIP] {
            let all = look.sections.clone();
            for (i, s) in look.sections.iter_mut().enumerate() {
                let (mut a, mut b) = (s.from, s.to);
                loop {
                    let next = all.iter().enumerate().find(|(j, o)| {
                        *j != i && o.same(&all[i], what) && ((o.to == a && o.from < a) || (o.from == b && o.to > b))
                    });
                    match next {
                        Some((_, o)) if o.to == a => a = o.from,
                        Some((_, o)) => b = o.to,
                        None => break,
                    }
                }
                s.runs[what] = (a, b);
            }
        }
        for t in look.sections.iter().filter_map(|s| s.tint) {
            for k in [quantised(t.map(|c| 1. + (c - 1.) * 0.5)), t] {
                if !look.tints.contains(&k) {
                    look.tints.push(k);
                }
            }
        }
        for v in json.get("markings").and_then(Value::as_array).into_iter().flatten() {
            let (from, to) = range(v)?;
            let centre = match v.get("kind").and_then(Value::as_str) {
                Some("centre") => true,
                Some("edge") => false,
                other => return Err(format!("marking kind centre or edge, not {other:?}")),
            };
            let sides = match v.get("side").and_then(Value::as_str) {
                None | Some("both") => vec![-1., 1.],
                Some("left") => vec![1.],
                Some("right") => vec![-1.],
                other => return Err(format!("marking side left, right or both, not {other:?}")),
            };
            let dash = match v.get("style").and_then(Value::as_str) {
                None | Some("dashed") => Some(DASH),
                Some("solid") => None,
                Some("warning") => Some(WARNING_DASH),
                other => return Err(format!("marking style dashed, solid or warning, not {other:?}")),
            };
            look.markings.push(Marking { centre, from, to, sides, dash, width: number(v, "width") });
        }
        for v in json.get("verges").and_then(Value::as_array).into_iter().flatten() {
            let (from, to) = range(v)?;
            let sides = match v.get("side").and_then(Value::as_str) {
                None | Some("both") => [true, true],
                Some("left") => [true, false],
                Some("right") => [false, true],
                other => return Err(format!("verge side left, right or both, not {other:?}")),
            };
            let kind = v.get("kind").and_then(Value::as_str).and_then(crate::sward::Kind::parse);
            let kind =
                kind.ok_or_else(|| format!("verge kind none, mown, grazed, verge or rank, not {:?}", v.get("kind")))?;
            let height = match number(v, "height") {
                Some(h) if (crate::sward::HEIGHT.0..=crate::sward::HEIGHT.1).contains(&h) => Some(h),
                Some(h) => return Err(format!("verge height {h} m: between 0.03 and 1")),
                None => None,
            };
            look.verges.push(Verge { from, to, sides, kind, height });
        }
        for v in json.get("widths").and_then(Value::as_array).into_iter().flatten() {
            let (from, to) = range(v)?;
            let width = number(v, "width").ok_or_else(|| format!("{v}: needs a width"))?.clamp(1.8, 12.);
            look.widths.push(Width { from, to, width });
        }
        look.mouths = json.get("mouths").and_then(Value::as_f64).unwrap_or(0.).clamp(0., 1.);
        for v in json.get("damp").and_then(Value::as_array).into_iter().flatten() {
            let (from, to) = range(v)?;
            look.damp.push(Damp { from, to, strength: number(v, "strength").unwrap_or(0.5).clamp(0., 1.) });
        }
        if let Some(s) = json.get("surface") {
            look.surface = Surface {
                tracks: s.get("tracks").and_then(Value::as_f64).unwrap_or(1.).clamp(0., 2.),
                leaves: s.get("leaves").and_then(Value::as_f64).unwrap_or(1.).clamp(0., 2.),
                grain: s.get("grain").and_then(Value::as_f64).unwrap_or(0.).clamp(0., 1.),
                contrast: s.get("contrast").and_then(Value::as_f64).unwrap_or(1.).clamp(0., 1.),
                wear: s.get("wear").and_then(Value::as_f64).unwrap_or(0.).clamp(0., 1.),
            };
        }
        look.rails = crate::barriers::rails_from_json(&serde_json::json!({ "guardrails": json["rails"] }).to_string())?;
        look.gutters = crate::gutters::parse(&serde_json::json!({ "gutters": json["gutters"] }).to_string())?;
        if let Some(f) = json.get("finish") {
            look.finish = Finish {
                normal: f.get("normal").and_then(Value::as_f64).unwrap_or(0.).clamp(0., 1.),
                sheen: f.get("sheen").and_then(Value::as_f64).map(|s| s.clamp(0.05, 1.)),
                paint: f.get("paint").and_then(Value::as_f64).map(|s| s.clamp(0.02, 1.)),
                paint_fresh: f.get("paint_fresh").and_then(Value::as_f64).unwrap_or(0.).clamp(0., 1.),
            };
        }
        Ok(look)
    }

    /// The material key at fitted arc `route`: the light gain in steps, and the texture: the leaf level (an index in
    /// [`LITTER_LEVELS`]) with the wear variant (`surface.wear` above 0) times the levels over it, the crown's step
    /// ([`CROWN_STEPS`]) times both over that, the hand tint over all.
    pub fn variant(&self, route: f64) -> (i32, usize) {
        let section = self.sections.iter().find(|s| (s.from..s.to).contains(&route));
        let (gain, litter) = section.map_or((1., LITTER), |s| (s.gain, s.litter));
        let level = usize::from(litter > (LITTER_LEVELS[0] + LITTER_LEVELS[1]) / 2.);
        let wear = match section {
            // An unpaved stretch is loose stone whatever condition it names.
            Some(s) if self.surface.wear > 0. && matches!(s.grip, Some(GripKind::Gravel | GripKind::Dirt)) => {
                crate::roadwear::UNPAVED
            }
            Some(s) if self.surface.wear > 0. => s.road.unwrap_or_else(|| crate::roadwear::variant_at(s.from)),
            _ => 0,
        };
        // A hand-set tint takes a texture of its own: the full tint from [`RAMP`] metres in, half of it before.
        let tint = section
            .and_then(|s| {
                let r = s.ramp(route, TINT);
                let t = s.tint?;
                (r >= 0.25).then(|| if r < 0.75 { quantised(t.map(|c| 1. + (c - 1.) * 0.5)) } else { t })
            })
            .and_then(|k| self.tints.iter().position(|t| *t == k))
            .map_or(0, |i| i + 1);
        let crown = section.map_or(0, |s| (self.crown(s) * (CROWN_STEPS - 1) as f64).round() as usize);
        let texture = wear + crate::roadwear::VARIANTS * (crown + CROWN_STEPS * tint);
        ((gain / GAIN_STEP).round() as i32, level + LITTER_LEVELS.len() * texture)
    }

    /// A section's grass crown: the one it names, else [`CROWN`] on an unpaved stretch (grip gravel or dirt) and none on
    /// the others.
    pub fn crown(&self, s: &Section) -> f64 {
        s.crown.unwrap_or(if matches!(s.grip, Some(GripKind::Gravel | GripKind::Dirt)) { CROWN } else { 0. })
    }

    /// A key's grass crown, the share of the width.
    pub fn crown_of(key: (i32, usize)) -> f64 {
        (key.1 / (LITTER_LEVELS.len() * crate::roadwear::VARIANTS) % CROWN_STEPS) as f64 / (CROWN_STEPS - 1) as f64
    }

    /// The stretches with a centre line painted, as `(from, to)`: the road is no lane there ([`crate::paved::lanes_inside`]).
    pub fn centred(&self) -> Vec<(f64, f64)> {
        self.markings.iter().filter(|m| m.centre).map(|m| (m.from, m.to)).collect()
    }

    /// The unpaved stretches (a section's grip gravel or dirt), as `(from, to)`.
    pub fn loose(&self) -> Vec<(f64, f64)> {
        let loose = |s: &&Section| matches!(s.grip, Some(GripKind::Gravel | GripKind::Dirt));
        self.sections.iter().filter(loose).map(|s| (s.from, s.to)).collect()
    }

    /// The factor on the relief tied to the drawn wear at fitted arc `route` (1 where no section names one).
    pub fn relief(&self, route: f64) -> f64 {
        self.sections.iter().find(|s| (s.from..s.to).contains(&route)).and_then(|s| s.relief).unwrap_or(1.)
    }

    /// How uneven the road is at fitted arc `route`, a factor on the pavement's roughness: its wear variant's
    /// ([`crate::roadwear::UNEVEN`]), an unpaved stretch at least the unpaved lane's.
    pub fn uneven(&self, route: f64) -> f64 {
        let uneven = crate::roadwear::UNEVEN;
        let loose =
            |s: &Section| (s.from..s.to).contains(&route) && matches!(s.grip, Some(GripKind::Gravel | GripKind::Dirt));
        let wear = uneven[Self::wear_variant(self.variant(route))];
        if self.sections.iter().any(loose) {
            wear.max(uneven[crate::roadwear::UNPAVED])
        } else {
            wear
        }
    }

    /// A key's hand-set tint (1: none).
    pub fn tint_of(&self, key: (i32, usize)) -> [f32; 3] {
        let i = key.1 / (LITTER_LEVELS.len() * crate::roadwear::VARIANTS * CROWN_STEPS);
        i.checked_sub(1).and_then(|i| self.tints.get(i)).copied().unwrap_or([1.; 3])
    }

    /// The aprons of the sections' hand-set dirt, in the course's arcs (`to_arc` maps a route metre to one): one every
    /// [`DIRT_STEP`] metres along each section, thinner over [`RAMP`] at its ends.
    pub fn hand_dirt(&self, to_arc: &dyn Fn(f64) -> f64, length: f64) -> Vec<Mouth> {
        let mut out = Vec::new();
        for s in &self.sections {
            let Some(d) = s.dirt else { continue };
            let n = ((s.to - s.from) / DIRT_STEP).floor() as i64;
            for i in 0..=n {
                let route = s.from + (i as f64 + 0.5) * DIRT_STEP;
                let arc = to_arc(route);
                let r = s.ramp(route, DIRT);
                if route >= s.to || r <= 0.1 || !(0. ..=length).contains(&arc) {
                    continue;
                }
                out.push(Mouth {
                    arc,
                    side: d.side,
                    gravel: d.kind == DirtKind::Gravel,
                    cover: Some((d.kind, d.amount * r)),
                });
            }
        }
        out
    }

    /// Whether the road carries the heavy leaf level at fitted arc `route`.
    pub fn leafy(&self, route: f64) -> bool {
        self.variant(route).1 % LITTER_LEVELS.len() == 1
    }

    /// A key's light gain and leaf amount.
    pub fn values(key: (i32, usize)) -> (f64, f64) {
        (f64::from(key.0) * GAIN_STEP, LITTER_LEVELS[key.1 % LITTER_LEVELS.len()])
    }

    /// The key of a side road of OSM's `class` beside the stage road's section of `key` (its light and leaf level): the
    /// wear variant of its own class, never the stage section's, with no hand tint and no crown. A main road is new
    /// asphalt and darker, a service way or a paved track patched and paler, the others plain and a little darker. With the stage section's own material a
    /// junction was one sheet of asphalt: which of the two roads carried through could not be told (the user, 8 Dec
    /// 2026: "when the track takes a side road, it often just looks like the main road, but it isn't").
    pub fn side_key(key: (i32, usize), class: &str) -> (i32, usize) {
        let stage = Self::wear_variant(key);
        let other = |own: usize, else_: usize| if stage == own { else_ } else { own };
        let (wear, light) = match class.trim_end_matches("_link") {
            "motorway" | "trunk" | "primary" | "secondary" | "tertiary" => (crate::roadwear::NEW, 0.88),
            "service" | "track" => (other(2, 3), 1.08),
            _ => (other(1, 0), 0.93),
        };
        ((f64::from(key.0) * light).round() as i32, key.1 % LITTER_LEVELS.len() + LITTER_LEVELS.len() * wear)
    }

    /// The key of a gravel track or drive: the unpaved lane's stone in open light, no tint, no crown.
    pub fn unpaved_key() -> (i32, usize) {
        ((OPEN_GAIN / GAIN_STEP).round() as i32, LITTER_LEVELS.len() * crate::roadwear::UNPAVED)
    }

    /// A key's wear variant.
    pub fn wear_variant(key: (i32, usize)) -> usize {
        key.1 / LITTER_LEVELS.len() % crate::roadwear::VARIANTS
    }

    /// Whether any damp-November detail is asked for (all absent: the road as before, byte for byte).
    pub fn has_detail(&self) -> bool {
        self.mouths > 0.
            || !self.damp.is_empty()
            || self.surface != Surface::default()
            || self.finish != Finish::default()
    }
}

/// A dirt apron where a side road or an unpaved track meets the stage road: the course arc of the mouth's middle,
/// the side (+1 left, -1 right, as seen driving forward) and whether its dirt is gravel (else mud).
#[derive(Debug, Clone, PartialEq)]
pub struct Mouth {
    pub arc: f64,
    pub side: f64,
    pub gravel: bool,
    /// A hand-set cover ([`Look::hand_dirt`]): its kind and strength (`None`: a side road's or track's apron).
    pub cover: Option<(DirtKind, f64)>,
}

/// Metres between the aprons of a section's hand-set dirt (an apron is [`MOUTH_LENGTH`] long).
pub const DIRT_STEP: f64 = 9.;

/// How far a mouth's dirt reaches along the road either way, and the lifts of the dirt and damp covers over the drawn
/// road (the ribbon, which floats 2-12 cm over the collision surface to clear its bumps: a cover laid on the collision
/// surface went under it, the mud hidden over half the lane at s 100). The paint lies 4 cm over the collision surface.
pub const MOUTH_LENGTH: f64 = 11.;
pub const DIRT_LIFT: f64 = 0.01;
pub const DAMP_LIFT: f64 = 0.015;
/// The damp texture's metres per tile along the road.
pub const DAMP_PERIOD: f64 = 4.;

/// Metres the paint lies over the collision surface: the ribbon's 2 cm and 2 cm more.
const LIFT: f64 = 0.04;
/// Metres between a cover's columns across the road (dirt aprons, damp patches): on the ribbon, whose columns lie about
/// 0.85 m apart, a chord this long sags under its crease by a few millimetres, under the covers' lifts.
const ACROSS: f64 = 0.5;
/// Centre dashes: the pattern's length and the dash in it, metres: the Belgian ordinary line's 2.5 m dash and 10 m gap.
/// Measured on Street View looking down (Chevron s9300-9875, projected to the ground from the camera's 2.5 m, which puts
/// the line at its 0.15 m): a period of 12.3 m (12.1-12.7, 5 frames), a dash of 2.7 m (2.4-2.95, 11 dashes).
const DASH: (f64, f64) = (12.5, 2.5);
/// The warning dashes that announce a solid line: the Belgian 1.25 m dash and gap. Measured the same way (Chevron
/// s8625-8675 and s9025-9030: a period of 2.5 m, 2.43-2.56 over 4 frames, the dash about half of it). The former
/// 1.5/0.75 took the video's ratio (4.2 to 4.5 times as many dashes per metre as the ordinary line, s11933-11950 against
/// s12450) against the former 6 m ordinary period, which was half the real one.
const WARNING_DASH: (f64, f64) = (2.5, 1.25);
/// Line widths, and the edge line's distance from the paved edge. The centre line: 0.15 m, measured 0.12-0.17 (median
/// 0.15) on the same frames.
const EDGE_WIDTH: f64 = 0.13;
const CENTRE_WIDTH: f64 = 0.15;
const EDGE_INSET: f64 = 0.35;
/// A road of this paved width and more has hard strips (cycle strips) outside its edge lines, which lie this far in
/// (the aerial photo, Theux 3515-3707: 11 m between the survey's edges, the lines about 1.5 m inside them).
const STRIPS_FROM: f64 = 9.;
const STRIP_INSET: f64 = 1.5;
/// Metres between a strip's sections, and along the paint texture.
const STEP: f64 = 0.5;
const PAINT_PERIOD: f64 = 4.;
/// An edge marking is drawn where the road's asphalt (the paved width less the gutters' strips in it) is this wide,
/// metres: a marking is explicit data (it was 3.6 m of paved width; Chevron s5250-5430, 2026's rebuilt road between
/// concrete strips, has solid edge lines on the video).
const EDGE_MIN_ASPHALT: f64 = 2.6;
/// Beside a gutter an edge line's near side lies this far inside the strip's inner edge, on the asphalt (the video's
/// white line runs on the asphalt beside the concrete), metres.
const BESIDE_GUTTER: f64 = 0.12;

/// One strip of paint from arc `a` to `b` of the course, its middle `offset(s)` left of the road's middle, `width` wide.
fn strip(
    out: &mut Vec<Triangle>,
    (a, b): (f64, f64),
    width: f64,
    offset: &dyn Fn(f64) -> f64,
    line: &Line,
    grid: &Grid,
) {
    let n = ((b - a) / STEP).ceil().max(1.) as usize;
    let v0 = (a / PAINT_PERIOD).floor();
    let rows: Vec<[([f64; 3], [f32; 3]); 2]> = (0..=n)
        .map(|i| {
            let s = (a + (b - a) * i as f64 / n as f64).clamp(0., line.length());
            let (c, _) = line.sample(s);
            let (p, q) = (line.sample((s - 0.5).max(0.)).0, line.sample((s + 0.5).min(line.length())).0);
            let heading = (q[1] - p[1]).atan2(q[0] - p[0]);
            let normal = [-heading.sin(), heading.cos()];
            [-0.5, 0.5].map(|side| {
                let o = offset(s) + side * width;
                let (x, y) = (c[0] + normal[0] * o, c[1] + normal[1] * o);
                let found = grid.ground(x, y, c[2]).filter(|(h, _)| (h - c[2]).abs() < 0.6);
                let up = found.map_or([0., 0., 1.], |(_, t)| {
                    let v = t.normal().map(|v| v as f32);
                    if v[2] < 0. {
                        v.map(|c| -c)
                    } else {
                        v
                    }
                });
                ([x, y, found.map_or(c[2], |(h, _)| h) + LIFT], up)
            })
        })
        .collect();
    for (i, pair) in rows.windows(2).enumerate() {
        let v = |k: usize| ((a + (b - a) * (i + k) as f64 / n as f64) / PAINT_PERIOD - v0) as f32;
        let vertex = |k: usize, c: usize| (pair[k][c].0, [c as f32, v(k)], pair[k][c].1);
        let (p00, p01, p10, p11) = (vertex(0, 0), vertex(0, 1), vertex(1, 0), vertex(1, 1));
        for c in [[p00, p01, p10], [p10, p01, p11]] {
            out.push(Triangle { pos: c.map(|v| v.0), uv: c.map(|v| v.1), normal: c.map(|v| v.2), material: None });
        }
    }
}

/// A full-width cover over the road from arc `a` to `b` of the course (dirt, damp): like [`strip`] but the whole
/// paved width, at `lift` over the surface, `v` of arc `s` along its texture. `line` carries the paved width, `shift`
/// the strip's middle's offset (as the ribbon's).
fn cover(
    out: &mut Vec<Triangle>,
    (a, b): (f64, f64),
    line: &Line,
    shift: &Line,
    grid: &Grid,
    lift: f64,
    v_of: &dyn Fn(f64) -> f32,
) {
    type Vertex = ([f64; 3], [f32; 2], [f32; 3]);
    let n = ((b - a) / STEP).ceil().max(1.) as usize;
    // Columns every [`ACROSS`] metres: two edge vertices alone span the crown and the swells as a flat plane, which the
    // road pokes through (the mud vanished over half the lane along a jagged line at s 100).
    let columns = ((line.width_along((a + b) / 2.) / ACROSS).ceil() as usize).max(1);
    let rows: Vec<Vec<Vertex>> = (0..=n)
        .map(|i| {
            let s = (a + (b - a) * i as f64 / n as f64).clamp(0., line.length());
            let (c, _) = line.sample(s);
            let (p, q) = (line.sample((s - 0.5).max(0.)).0, line.sample((s + 0.5).min(line.length())).0);
            let heading = (q[1] - p[1]).atan2(q[0] - p[0]);
            let normal = [-heading.sin(), heading.cos()];
            let (middle, half) = (shift.width_along(s), line.width_along(s) / 2.);
            (0..=columns)
                .map(|k| {
                    let u = k as f64 / columns as f64;
                    let o = middle + (u - 0.5) * 2. * half;
                    let (x, y) = (c[0] + normal[0] * o, c[1] + normal[1] * o);
                    let found = grid.ground(x, y, c[2]).filter(|(h, _)| (h - c[2]).abs() < 0.6);
                    let up = found.map_or([0., 0., 1.], |(_, t)| {
                        let v = t.normal().map(|v| v as f32);
                        if v[2] < 0. {
                            v.map(|c| -c)
                        } else {
                            v
                        }
                    });
                    ([x, y, found.map_or(c[2], |(h, _)| h) + lift], [u as f32, v_of(s)], up)
                })
                .collect()
        })
        .collect();
    for pair in rows.windows(2) {
        for k in 0..columns {
            let (p00, p01, p10, p11) = (pair[0][k], pair[0][k + 1], pair[1][k], pair[1][k + 1]);
            for c in [[p00, p01, p10], [p10, p01, p11]] {
                out.push(Triangle { pos: c.map(|v| v.0), uv: c.map(|v| v.1), normal: c.map(|v| v.2), material: None });
            }
        }
    }
}

/// The dirt aprons of `mouths` over the road, in the course's arc lengths: a full-width strip [`MOUTH_LENGTH`] long
/// about each mouth, its texture's v running 0..1 over it (the fan and the wheel-carried streaks are baked per mouth).
/// Returns each mouth with its triangles.
pub fn dirt(mouths: &[Mouth], line: &Line, shift: &Line, grid: &Grid) -> Vec<(Mouth, Vec<Triangle>)> {
    let length = line.length();
    mouths
        .iter()
        .filter_map(|m| {
            let (a, b) = ((m.arc - MOUTH_LENGTH / 2.).max(0.), (m.arc + MOUTH_LENGTH / 2.).min(length));
            if b <= a {
                return None;
            }
            let mut triangles = Vec::new();
            cover(&mut triangles, (a, b), line, shift, grid, DIRT_LIFT, &|s| ((s - a) / (b - a).max(1e-9)) as f32);
            Some((m.clone(), triangles))
        })
        .collect()
}

/// The damp patches of `look` over the road, in the course's arc lengths (`to_arc` maps the damp ranges' arcs to them):
/// full-width strips tiling the damp texture every [`DAMP_PERIOD`] metres. Returns each range's fitted arc with its
/// triangles.
pub fn damp(
    look: &Look,
    to_arc: &dyn Fn(f64) -> f64,
    line: &Line,
    shift: &Line,
    grid: &Grid,
) -> Vec<(f64, Vec<Triangle>)> {
    let length = line.length();
    let mut out = Vec::new();
    for d in &look.damp {
        let (a, b) = (to_arc(d.from).max(0.), to_arc(d.to).min(length));
        if b <= a {
            continue;
        }
        let v0 = (a / DAMP_PERIOD).floor();
        let mut triangles = Vec::new();
        cover(&mut triangles, (a, b), line, shift, grid, DAMP_LIFT, &|s| (s / DAMP_PERIOD - v0) as f32);
        out.push((d.from, triangles));
    }
    out
}

/// The dashes of a `(period, dash)` pattern over route metres `from..to`, cut at its ends: dash k starts at route metre
/// k x period whatever `from`, so two markings of one pattern that meet keep one rhythm (from its own `from`, a line
/// split in two entries restarted at the seam, a dash cut or doubled there).
fn dashes((from, to): (f64, f64), (period, dash): (f64, f64)) -> impl Iterator<Item = (f64, f64)> {
    let first = (from / period).floor() as i64;
    (first..)
        .map(move |k| k as f64 * period)
        .take_while(move |&s| s < to)
        .map(move |s| (s.max(from), (s + dash).min(to)))
        .filter(|(p, q)| q > p)
}

/// The paint of `look`'s markings over the road, in the course's arc lengths: `to_arc` maps the markings' arcs to them.
/// `line` carries the paved width, `shift` the strip's middle's offset (as the ribbon's), `inset` the gutters' strips
/// inside the paved edges (`[right, left]` metres at an arc, `gutters::Inset`).
pub fn paint(
    look: &Look,
    to_arc: &dyn Fn(f64) -> f64,
    line: &Line,
    shift: &Line,
    grid: &Grid,
    inset: &dyn Fn(f64) -> [f64; 2],
) -> Vec<Triangle> {
    let mut out = Vec::new();
    let length = line.length();
    for m in &look.markings {
        let (a, b) = (to_arc(m.from).max(0.), to_arc(m.to).min(length));
        if b <= a {
            continue;
        }
        if m.centre {
            let width = m.width.unwrap_or(CENTRE_WIDTH);
            let centre = |s| shift.width_along(s);
            match m.dash {
                None => strip(&mut out, (a, b), width, &centre, line, grid),
                Some(pattern) => {
                    for (p, q) in dashes((m.from, m.to), pattern) {
                        let (p, q) = (to_arc(p).max(a), to_arc(q).min(b));
                        if q > p {
                            strip(&mut out, (p, q), width, &centre, line, grid);
                        }
                    }
                }
            }
        } else {
            // Runs of road wide enough, a side at a time; a run the marking's end closes reaches that end, where
            // the next marking starts (a run stopped a step short left a gap of up to 0.5 m in the line).
            for &side in &m.sides {
                let mut run: Option<f64> = None;
                let mut s = a;
                while s <= b + STEP {
                    let asphalt = |s: f64| line.width_at(s) - inset(s).iter().sum::<f64>();
                    let wide = s <= b && asphalt(s) >= EDGE_MIN_ASPHALT;
                    match (wide, run) {
                        (true, None) => run = Some(s),
                        (false, Some(from)) => {
                            let width = m.width.unwrap_or(EDGE_WIDTH);
                            let offset = |s: f64| {
                                let strip = inset(s)[usize::from(side > 0.)];
                                let into = if strip > 0. { strip + BESIDE_GUTTER + width / 2. } else { 0. };
                                // (a road this wide has hard strips outside its edge lines)
                                let inset = if line.width_along(s) >= STRIPS_FROM { STRIP_INSET } else { EDGE_INSET };
                                shift.width_along(s) + side * (line.width_along(s) / 2. - inset.max(into))
                            };
                            let to = if s > b { b } else { s - STEP };
                            strip(&mut out, (from, to), width, &offset, line, grid);
                            run = None;
                        }
                        _ => {}
                    }
                    s += STEP;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_json_is_read_and_a_section_picks_its_material() {
        let look = Look::parse(
            r#"{"tint":[1.1,1,0.9],"sections":[{"from":0,"to":100,"gain":0.5,"litter":0.9},{"from":100,"to":200,"gain":0.52}],
                "markings":[{"kind":"edge","from":10,"to":20},{"kind":"centre","from":12,"to":18}]}"#,
        )
        .unwrap();
        assert_eq!(look.tint, [1.1, 1., 0.9]);
        assert_eq!(look.markings.len(), 2);
        let (a, b, c) = (look.variant(50.), look.variant(150.), look.variant(300.));
        assert_eq!(a, (50, 1));
        assert_eq!(b, (52, 0));
        assert_eq!(c, (100, 0));
        assert!((Look::values(a).0 - 0.5).abs() < 1e-9);
        assert!(Look::parse(r#"{"markings":[{"kind":"zebra","from":0,"to":1}]}"#).is_err());
        assert!(Look::parse(r#"{"markings":[{"kind":"edge","side":"up","from":0,"to":1}]}"#).is_err());
        assert!(Look::parse(r#"{"markings":[{"kind":"centre","style":"wavy","from":0,"to":1}]}"#).is_err());
        assert!(Look::parse(r#"{"verges":[{"kind":"lawn","from":0,"to":1}]}"#).is_err());
        let verges = Look::parse(
            r#"{"verges":[{"kind":"grazed","side":"left","from":5,"to":9},{"kind":"rank","from":0,"to":1,"height":0.45}]}"#,
        )
        .unwrap()
        .verges;
        assert_eq!(
            (verges[0].sides, verges[0].kind, verges[1].sides, verges[0].height, verges[1].height),
            ([true, false], crate::sward::Kind::Grazed, [true, true], None, Some(0.45))
        );
        assert!(Look::parse(r#"{"verges":[{"kind":"verge","from":0,"to":1,"height":1.5}]}"#).is_err());
        let m = Look::parse(
            r#"{"markings":[{"kind":"edge","side":"left","from":0,"to":1,"width":0.08},{"kind":"centre","style":"solid","from":0,"to":1}]}"#,
        )
        .unwrap()
        .markings;
        assert_eq!((m[0].sides.clone(), m[0].width, m[1].dash), (vec![1.], Some(0.08), None));
        let warning = Look::parse(r#"{"markings":[{"kind":"centre","style":"warning","from":0,"to":1}]}"#).unwrap();
        assert_eq!(warning.markings[0].dash, Some(WARNING_DASH));
        assert_eq!(look.markings[0].sides, [-1., 1.]);
        assert!(Look::parse(r#"{"sections":[{"from":5,"to":1}]}"#).is_err());
        assert!(!look.has_detail());
        let detail = Look::parse(r#"{"mouths":0.8,"damp":[{"from":0,"to":10,"strength":0.7}],"surface":{"tracks":0.5,"leaves":0.5,"grain":0.6},"finish":{"normal":1.0,"sheen":0.5}}"#).unwrap();
        assert!(detail.has_detail());
        assert_eq!((detail.mouths, detail.damp.len()), (0.8, 1));
        assert_eq!(detail.damp[0], Damp { from: 0., to: 10., strength: 0.7 });
        assert_eq!(detail.surface, Surface { tracks: 0.5, leaves: 0.5, grain: 0.6, contrast: 1., wear: 0. });
        assert_eq!(detail.finish, Finish { normal: 1., sheen: Some(0.5), paint: None, paint_fresh: 0. });
        assert!(Look::parse(r#"{"damp":[{"from":5,"to":1}]}"#).is_err());
        let fixed =
            Look::parse(r#"{"albedo":[0.5,0.55,0.6],"surface":{"contrast":0.5},"finish":{"paint":0.3}}"#).unwrap();
        let got = (fixed.albedo, fixed.surface.contrast, fixed.finish.paint);
        assert_eq!(got, (Some([0.5, 0.55, 0.6]), 0.5, Some(0.3)));
        assert_eq!(look.albedo, None);
        assert!(Look::parse(r#"{"albedo":[0.5]}"#).is_err());
    }

    #[test]
    fn rails_and_gutters_read_as_their_files_do() {
        let look = Look::parse(
            r#"{"_rails": "the video at 3.1 km", "rails":[{"from":10,"to":40,"side":"right","yellow":true,"_note":"bend"}],
                "gutters":[{"from":5,"to":9,"side":"left"},{"from":20,"to":30,"side":"right","width":0.4}]}"#,
        )
        .unwrap();
        let rail = crate::barriers::Rail { from: 10., to: 40., right: true, yellow: true };
        assert_eq!(look.rails, vec![rail]);
        let runs = crate::gutters::parse(
            r#"{"gutters":[{"from":5,"to":9,"side":"left"},{"from":20,"to":30,"side":"right","width":0.4}]}"#,
        );
        assert_eq!(look.gutters, runs.unwrap());
        assert!(Look::parse(r#"{"rails":[{"from":10,"to":40,"side":"up"}]}"#).is_err());
        assert!(Look::parse(r#"{"gutters":[{"from":10,"to":4,"side":"left"}]}"#).is_err());
        assert!(Look::parse(r#"{"tint":[1,1,1]}"#).is_ok_and(|l| l.rails.is_empty() && l.gutters.is_empty()));
    }

    #[test]
    fn paint_lies_on_the_road_in_dashes_and_edge_lines() {
        let flat = |pos| Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        let floor = [
            flat([[-10., -10., 0.], [200., -10., 0.], [-10., 10., 0.]]),
            flat([[200., -10., 0.], [200., 10., 0.], [-10., 10., 0.]]),
        ];
        let grid = Grid::new(floor.iter().collect(), 4.);
        let line = Line::new((0..=40).map(|i| [f64::from(i) * 2.5, 0., 0.]).collect(), vec![5.; 41]);
        let shift = Line { width: vec![0.; 41], ..line.clone() };
        let look = Look {
            tint: [1.; 3],
            albedo: None,
            sections: vec![],
            tints: vec![],
            mouths: 0.,
            damp: vec![],
            surface: Surface::default(),
            finish: Finish::default(),
            verges: vec![],
            widths: vec![],
            rails: vec![],
            gutters: vec![],
            markings: vec![
                Marking { centre: true, from: 10., to: 40., sides: vec![], dash: Some(DASH), width: None },
                Marking { centre: false, from: 50., to: 60., sides: vec![-1., 1.], dash: Some(DASH), width: None },
                Marking { centre: true, from: 70., to: 80., sides: vec![], dash: None, width: None },
                Marking { centre: false, from: 90., to: 100., sides: vec![1.], dash: Some(DASH), width: Some(0.08) },
                Marking { centre: true, from: 62., to: 65., sides: vec![], dash: Some(WARNING_DASH), width: None },
            ],
        };
        let triangles = paint(&look, &|r| r, &line, &shift, &grid, &|_| [0.; 2]);
        let centre: Vec<_> =
            triangles.iter().filter(|t| t.pos.iter().all(|p| p[1].abs() < 0.1 && p[0] < 45.)).collect();
        // Dashes at 12.5, 25, 37.5 (on the route's metres, not from 10): three of 5 sections, 2 triangles each.
        assert_eq!(centre.len(), 3 * 5 * 2);
        let edges: Vec<_> = triangles.iter().filter(|t| t.pos.iter().all(|p| (49.9..=61.).contains(&p[0]))).collect();
        assert!(!edges.is_empty() && edges.iter().all(|t| t.pos.iter().all(|p| (p[1].abs() - 2.15).abs() < 0.1)));
        // A solid centre line is one strip: 20 sections of 0.5 m, 2 triangles each.
        let solid: Vec<_> = triangles.iter().filter(|t| t.pos.iter().all(|p| (70. ..=80.).contains(&p[0]))).collect();
        assert_eq!(solid.len(), 20 * 2);
        // A warning dash at 62.5 (the one at 65 starts at the marking's end): 1.25 m, three sections of 2 triangles.
        let warning: Vec<_> = triangles.iter().filter(|t| t.pos.iter().all(|p| (61.9..=65.).contains(&p[0]))).collect();
        assert_eq!(warning.len(), 3 * 2);
        // A left edge line only, 8 cm wide, on +y.
        let left: Vec<_> = triangles.iter().filter(|t| t.pos.iter().all(|p| p[0] >= 89.9)).collect();
        assert!(!left.is_empty() && left.iter().all(|t| t.pos.iter().all(|p| (p[1] - 2.15).abs() < 0.05)));
        for t in &triangles {
            assert!(t.normal()[2] < 0. && t.pos.iter().all(|p| (p[2] - LIFT).abs() < 1e-9));
        }
    }

    #[test]
    fn beside_gutters_an_edge_line_lies_on_the_asphalt_and_stays_while_it_is_wide_enough() {
        let flat = |pos| Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        let floor = [
            flat([[-10., -10., 0.], [200., -10., 0.], [-10., 10., 0.]]),
            flat([[200., -10., 0.], [200., 10., 0.], [-10., 10., 0.]]),
        ];
        let grid = Grid::new(floor.iter().collect(), 4.);
        let mut look = Look::parse(r#"{"markings":[{"kind":"edge","from":0,"to":100}]}"#).unwrap();
        look.markings[0].sides = vec![-1., 1.];
        let lines = |paved: f64, inset: [f64; 2]| {
            let line = Line::new((0..=40).map(|i| [f64::from(i) * 2.5, 0., 0.]).collect(), vec![paved; 41]);
            let shift = Line { width: vec![0.; 41], ..line.clone() };
            let ys: Vec<f64> = paint(&look, &|r| r, &line, &shift, &grid, &|_| inset)
                .iter()
                .flat_map(|t| t.pos)
                .filter(|p| (40. ..60.).contains(&p[0]))
                .map(|p| p[1])
                .collect();
            ys
        };
        // 4.3 m paved with 0.35 and 0.45 m strips (3.5 m of asphalt, Chevron s5250-5430): both lines, each 0.12 m
        // inside its strip's inner edge (right at -2.15 + 0.45, left at 2.15 - 0.35).
        let ys = lines(4.3, [0.45, 0.35]);
        let right = ys.iter().filter(|y| **y < 0.).fold(f64::MIN, |a, y| a.max(*y));
        let left = ys.iter().filter(|y| **y > 0.).fold(f64::MAX, |a, y| a.min(*y));
        assert!((right - (-2.15 + 0.45 + BESIDE_GUTTER + EDGE_WIDTH)).abs() < 1e-6, "{right}");
        assert!((left - (2.15 - 0.35 - BESIDE_GUTTER - EDGE_WIDTH)).abs() < 1e-6, "{left}");
        // Without strips 0.35 m inside the paved edge as before; drawn on 2.6 m of asphalt (3.2 m with 0.3 m strips, or
        // 2.6 m without), none on less.
        let plain = lines(5., [0.; 2]);
        assert!(plain.iter().all(|y| (y.abs() - (2.5 - EDGE_INSET)).abs() <= EDGE_WIDTH / 2. + 1e-6));
        assert!(!lines(3.2, [0.3; 2]).is_empty() && !lines(2.6, [0.; 2]).is_empty());
        assert!(lines(3.0, [0.3; 2]).is_empty() && lines(2.5, [0.; 2]).is_empty());
    }

    #[test]
    fn two_markings_that_meet_keep_one_rhythm_across_the_seam() {
        let whole: Vec<_> = dashes((10., 40.), DASH).collect();
        let split: Vec<_> = dashes((10., 26.), DASH).chain(dashes((26., 40.), DASH)).collect();
        // The halves end and start at the seam where one dash runs over it; joined, they are the whole line's.
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (p, q) in split {
            match joined.last_mut() {
                Some(last) if last.1 == p => last.1 = q,
                _ => joined.push((p, q)),
            }
        }
        assert_eq!(joined, whole);
        // Dash k starts at route metre k x period, whatever the marking's `from`; cut at the marking's ends.
        let (period, dash) = DASH;
        assert!(whole.iter().skip(1).all(|(p, q)| (p / period).fract() == 0. && q - p <= dash));
        assert_eq!(dashes((period + 0.5, period + 0.7), DASH).collect::<Vec<_>>(), [(period + 0.5, period + 0.7)]);
        assert_eq!(dashes((dash + 0.1, period - 0.1), DASH).count(), 0);
    }

    #[test]
    fn the_dash_patterns_are_the_measured_ones() {
        // Street View, Chevron: the ordinary line's period 12.1-12.7 m and dash 2.4-2.95 m, the warning's period
        // 2.43-2.56 m with a dash about half of it; the centre line 0.12-0.17 m wide.
        let ((period, dash), (warning, short)) = (DASH, WARNING_DASH);
        assert!((12.1..=12.7).contains(&period) && (2.4..=2.95).contains(&dash));
        assert!((2.43..=2.56).contains(&warning) && short == warning / 2.);
        assert!((0.12..=0.17).contains(&CENTRE_WIDTH));
    }

    #[test]
    fn an_edge_line_reaches_its_markings_end_off_the_step() {
        let flat = |pos| Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        let floor = [
            flat([[-10., -10., 0.], [200., -10., 0.], [-10., 10., 0.]]),
            flat([[200., -10., 0.], [200., 10., 0.], [-10., 10., 0.]]),
        ];
        let grid = Grid::new(floor.iter().collect(), 4.);
        let line = Line::new((0..=40).map(|i| [f64::from(i) * 2.5, 0., 0.]).collect(), vec![5.; 41]);
        let shift = Line { width: vec![0.; 41], ..line.clone() };
        let look = Look {
            tint: [1.; 3],
            albedo: None,
            sections: vec![],
            tints: vec![],
            mouths: 0.,
            damp: vec![],
            surface: Surface::default(),
            finish: Finish::default(),
            verges: vec![],
            widths: vec![],
            rails: vec![],
            gutters: vec![],
            markings: vec![Marking {
                centre: false,
                from: 50.,
                to: 60.3,
                sides: vec![1.],
                dash: Some(DASH),
                width: None,
            }],
        };
        let triangles = paint(&look, &|r| r, &line, &shift, &grid, &|_| [0.; 2]);
        let end = triangles.iter().flat_map(|t| t.pos).map(|p| p[0]).fold(f64::MIN, f64::max);
        assert!((end - 60.3).abs() < 1e-9, "{end}");
    }

    #[test]
    fn a_section_set_by_hand_parses_and_takes_its_own_materials_with_a_ramp() {
        let text = r#"{ "sections": [
            { "from": 100, "to": 300, "tint": [1.2, 1.1, 1.0], "condition": "worn",
              "dirt": { "kind": "mud", "amount": 0.6, "side": "right" }, "grip": "dirty" },
            { "from": 300, "to": 400 }] }"#;
        let look = Look::parse(text).unwrap();
        let s = &look.sections[0];
        assert_eq!((s.road, s.grip), (Some(1), Some(GripKind::Dirty)));
        assert_eq!(s.dirt, Some(Dirt { kind: DirtKind::Mud, amount: 0.6, side: -1. }));
        // The full tint inside, half of it over the first metres, none outside and on the plain section.
        let tint = |r: f64| look.tint_of(look.variant(r));
        assert_eq!(tint(200.), [1.1875, 1.09375, 1.]);
        assert!(tint(103.)[0] > 1.05 && tint(103.)[0] < 1.15);
        assert_eq!(tint(50.), [1.; 3]);
        assert_eq!(tint(350.), [1.; 3]);
        assert_eq!(
            look.variant(350.),
            Look::parse(r#"{ "sections": [{ "from": 300, "to": 400 }] }"#).unwrap().variant(350.)
        );
        // The dirt: an apron every 9 m, thinner at the ends.
        let dirt = look.hand_dirt(&|r| r, 1000.);
        assert!(dirt.len() >= 20 && dirt.iter().all(|m| m.side == -1. && m.cover.is_some()));
        assert!(dirt[0].cover.unwrap().1 < dirt[5].cover.unwrap().1);
        assert!(Look::parse(r#"{ "sections": [{ "from": 0, "to": 5, "grip": "icy" }] }"#).is_err());
        let unpaved = Look::parse(
            r#"{ "sections": [{ "from": 0, "to": 50, "grip": "gravel" }, { "from": 60, "to": 90, "grip": "dirt" }] }"#,
        )
        .unwrap();
        assert_eq!(
            (unpaved.sections[0].grip, unpaved.sections[1].grip),
            (Some(GripKind::Gravel), Some(GripKind::Dirt))
        );
        assert_eq!(unpaved.loose(), [(0., 50.), (60., 90.)]);
        // With the wear on, the stretch draws as loose stone, whatever its condition.
        let worn = Look::parse(
            r#"{ "surface": { "wear": 1 }, "sections": [{ "from": 0, "to": 50, "grip": "gravel", "condition": "rough" },
                { "from": 50, "to": 90, "condition": "rough" }] }"#,
        )
        .unwrap();
        assert_eq!([20., 70.].map(|s| Look::wear_variant(worn.variant(s))), [crate::roadwear::UNPAVED, 3]);
    }

    #[test]
    fn a_relief_is_read_held_to_two_and_one_by_default() {
        let look = Look::parse(
            r#"{ "sections": [{ "from": 0, "to": 50, "relief": 0 }, { "from": 50, "to": 90, "relief": 3 },
                { "from": 90, "to": 120, "condition": "rough" }] }"#,
        )
        .unwrap();
        assert_eq!([look.relief(20.), look.relief(70.), look.relief(100.), look.relief(200.)], [0., 2., 1., 1.]);
    }

    #[test]
    fn a_crown_is_read_and_an_unpaved_stretch_has_one_by_default() {
        let look = Look::parse(
            r#"{ "surface": { "wear": 1 }, "sections": [{ "from": 0, "to": 50, "grip": "gravel" },
                { "from": 50, "to": 90, "grip": "dirt", "crown": 0.4 }, { "from": 90, "to": 120, "condition": "worn" },
                { "from": 120, "to": 150, "condition": "worn", "crown": 0.15, "tint": [1.1, 1, 1] }] }"#,
        )
        .unwrap();
        let crown = |s: f64| Look::crown_of(look.variant(s));
        assert_eq!((look.sections[0].crown, look.sections[1].crown), (None, Some(0.4)));
        assert_eq!([crown(20.), crown(70.), crown(100.), crown(140.)], [CROWN, 0.4, 0., 0.15]);
        // The crown leaves the wear, the tint and the unevenness as they are.
        assert_eq!(Look::wear_variant(look.variant(140.)), 1);
        assert_eq!(look.tint_of(look.variant(140.)), [1.09375, 1., 1.]);
        assert_eq!(look.uneven(70.), crate::roadwear::UNEVEN[crate::roadwear::UNPAVED]);
        assert!(
            Look::parse(r#"{ "sections": [{ "from": 0, "to": 5, "crown": 2 }] }"#).unwrap().sections[0].crown
                == Some(1.)
        );
    }

    #[test]
    fn touching_sections_of_one_value_ramp_only_at_the_ends_of_the_run() {
        let text = r#"{ "sections": [
            { "from": 100, "to": 200, "tint": [1.2, 1.1, 1.0], "dirt": { "kind": "mud", "amount": 0.6 }, "grip": "dirty" },
            { "from": 200, "to": 300, "tint": [1.2, 1.1, 1.0], "dirt": { "kind": "mud", "amount": 0.6 }, "grip": "dirty" },
            { "from": 300, "to": 400, "tint": [1.0, 1.0, 1.0], "grip": "damp" }] }"#;
        let look = Look::parse(text).unwrap();
        assert_eq!(look.sections[0].runs, [(100., 300.), (100., 300.), (100., 300.)]);
        assert_eq!(look.sections[1].runs[TINT], (100., 300.));
        // No dip at the shared boundary, and still a ramp at the run's end.
        let tint = |r: f64| look.tint_of(look.variant(r));
        assert_eq!(tint(199.), tint(201.));
        assert_eq!(tint(199.), tint(150.));
        assert_ne!(tint(299.), tint(250.));
        let dirt = look.hand_dirt(&|r| r, 1000.);
        assert!(dirt.iter().filter(|m| (190. ..210.).contains(&m.arc)).all(|m| m.cover.unwrap().1 > 0.59));
        // A different value after the run starts another.
        assert_eq!(look.sections[2].runs[GRIP], (300., 400.));
    }

    #[test]
    fn dirt_and_damp_cover_the_road_full_width_under_the_paint() {
        let flat = |pos| Triangle { pos, uv: [[0.; 2]; 3], normal: [[0.; 3]; 3], material: None };
        let floor = [
            flat([[-10., -10., 0.], [200., -10., 0.], [-10., 10., 0.]]),
            flat([[200., -10., 0.], [200., 10., 0.], [-10., 10., 0.]]),
        ];
        let grid = Grid::new(floor.iter().collect(), 4.);
        let line = Line::new((0..=40).map(|i| [f64::from(i) * 2.5, 0., 0.]).collect(), vec![5.; 41]);
        let shift = Line { width: vec![0.; 41], ..line.clone() };
        let mouths = vec![Mouth { arc: 50., side: 1., gravel: false, cover: None }];
        let aprons = dirt(&mouths, &line, &shift, &grid);
        assert_eq!(aprons.len(), 1);
        // 11 m at 0.5 m sections: 22 rows of 10 columns (5 m at 0.5 m), 2 triangles each, full paved width.
        assert_eq!(aprons[0].1.len(), 22 * 10 * 2);
        for t in &aprons[0].1 {
            assert!(t.pos.iter().all(|p| (p[2] - DIRT_LIFT).abs() < 1e-9 && p[1].abs() <= 2.51));
            assert!(t.uv.iter().all(|uv| (0. ..=1.).contains(&uv[0]) && (0. ..=1.).contains(&uv[1])));
        }
        let look = Look { damp: vec![Damp { from: 10., to: 20., strength: 0.6 }], ..Look::default() };
        let patches = damp(&look, &|r| r, &line, &shift, &grid);
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].1.len(), 20 * 10 * 2);
        for t in &patches[0].1 {
            assert!(t.pos.iter().all(|p| (p[2] - DAMP_LIFT).abs() < 1e-9));
            assert!(t.uv.iter().all(|uv| (0. ..=1.).contains(&uv[0])));
        }
        const { assert!(DIRT_LIFT < DAMP_LIFT && DAMP_LIFT < LIFT) };
    }
}

//! The car's lights: which lamps are lit, the car parts that show each state, and where each lamp sits.
//!
//! The game's rules are in `notes/renderer.md` "Lights". `NPhysics::CCarLightSystem` switches the lamps by kind: the front and
//! tail lights are on, the brake lights follow the brake pedal (above [`BRAKE_ON`]) and the reverse lights the gear.
//! `CHH_Car::RenderLights` draws an additive sprite at each lamp with a `Light` section in `<car>_settings.ini`.
//! In live play the lamps are the game's own ([`Lamps`], the standalone's PEV1 lights event): each kind's switch (the
//! VCU sets the brake lights from the pedal that brakes, swapped pedals included, and the reverse lights from the
//! gear), the master word the engine's electrical damage clears, and each lamp's works and glass flags, which the
//! damage handler clears when a lamp is hit. `lightglass_*` parts show while their lamp's glass is whole. A recorded
//! drive has none of that: its brake lights follow the recorded brake word (the pedal swap unknown) and its reverse
//! lights stay off (the recordings hold no gear). Ours: no sprite is drawn (user, 2026-10-31); every lit lamp's part
//! glows, and the records place the lamps' light on the stage ([`lamp`]).

use glam::Vec3;
use rbr_formats::car_parts;
use rbr_formats::ini::Section;

/// The brake pedal value above which the brake lights are on (`CCarLightSystem`: the value sent to the drive's brake).
pub const BRAKE_ON: f32 = 0.1;
/// The tail and brake lamps' colour: their records' (255, 0, 0 in 351 of the installed cars' 409, 2026-10-31).
const LAMP_RED: [f32; 3] = [1.0, 0.0, 0.0];

/// A lamp kind, numbered as `CCarLightSystem` numbers them. `<car>_settings.ini`'s `Id` is `number * 4 + lamp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Front,
    Tail,
    Brake,
    Reverse,
}

impl Kind {
    /// `CCarLightSystem`'s number of the kind.
    pub fn number(self) -> u32 {
        match self {
            Kind::Front => 1,
            Kind::Tail => 3,
            Kind::Brake => 4,
            Kind::Reverse => 5,
        }
    }

    pub(crate) fn from_number(number: u32) -> Option<Kind> {
        match number {
            1 => Some(Kind::Front),
            3 => Some(Kind::Tail),
            4 => Some(Kind::Brake),
            5 => Some(Kind::Reverse),
            _ => None,
        }
    }

    /// The kind and lamp of a switch box (`SwitchBox` in `<car>.ini`), and whether it is the lamp's glass, as
    /// `CHH_World::OnCarLight` names them: a prefix (`light`, `brake`, `reverse`, or `lightglass` for the glass) and a
    /// side (`_lf`, `_rf` for the front lights' lamps 0 and 1, `_lb`, `_rb`, `_m` for lamps 0 to 2 of the others).
    /// `light_lf` and `light_rf` are front lights, `light_lb` and `light_rb` tail lights. Other boxes are not lamps.
    fn of_box(name: &str) -> Option<(Kind, u32, bool)> {
        let (prefix, side) = name.split_once('_')?;
        let rear = |kind| match side {
            "lb" => Some((kind, 0)),
            "rb" => Some((kind, 1)),
            "m" => Some((kind, 2)),
            _ => None,
        };
        let (kind, lamp) = match (prefix, side) {
            ("light" | "lightglass", "lf") => (Kind::Front, 0),
            ("light" | "lightglass", "rf") => (Kind::Front, 1),
            ("light" | "lightglass", _) => rear(Kind::Tail)?,
            ("brake", _) => rear(Kind::Brake)?,
            ("reverse", _) => rear(Kind::Reverse)?,
            _ => return None,
        };
        Some((kind, lamp, prefix == "lightglass"))
    }

    /// The switch box `CHH_World::OnCarLight` switches for lamp `lamp`: the kind's prefix and the side of the lamp
    /// (`_lf`, `_rf`, `_lb` for the front lights' lamps 0 to 2, `_lb`, `_rb`, `_m` for the others'). `None` for lamp 3,
    /// which it ignores.
    fn box_name(self, lamp: u32) -> Option<String> {
        const SIDES: [&str; 5] = ["_lf", "_rf", "_lb", "_rb", "_m"];
        let (prefix, side) = match self {
            Kind::Front => ("light", lamp),
            Kind::Tail => ("light", lamp + 2),
            Kind::Brake => ("brake", lamp + 2),
            Kind::Reverse => ("reverse", lamp + 2),
        };
        (lamp < 3).then(|| format!("{prefix}{}", SIDES[side as usize]))
    }
}

/// The game's lamps after a frame (`rbr_recording::particles::Event::Lights`): what `CCarLightSystem::Update`
/// (0x4f2150) sends per lamp. A lamp is lit while its kind's switch times the master word is not zero and the lamp
/// works (`EmitLights` 0x4f20c0); its glass shows while whole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lamps {
    pub switches: [u32; 6],
    pub master: u32,
    /// Per kind, the lamps' works flags (bits 0 to 3) and glass flags (bits 8 to 11).
    pub lamps: [u32; 6],
}

impl Lamps {
    /// Whether lamp `lamp` of `kind` is lit.
    pub fn lit(&self, kind: Kind, lamp: u32) -> bool {
        let k = kind.number() as usize - 1;
        self.switches[k].wrapping_mul(self.master) != 0 && self.lamps[k] >> lamp & 1 != 0
    }

    /// Whether lamp `lamp` of `kind` has its glass.
    pub fn glass(&self, kind: Kind, lamp: u32) -> bool {
        self.lamps[kind.number() as usize - 1] >> (8 + lamp) & 1 != 0
    }
}

/// What the lamps follow in one frame: the game's lamps when the live process sends them, else the brake pedal value
/// and whether the gear is reverse.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Inputs {
    pub brake: f32,
    pub reverse: bool,
    pub game: Option<Lamps>,
    /// The headlight key's setting (ours).
    pub headlights: Headlights,
}

/// The headlight key's settings, in the order it steps them (ours: 1.02 has the headlights always on): main beam,
/// dipped beam, and the headlights and tail lights off. A drive starts at [`Headlights::at_start`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Headlights {
    #[default]
    Main,
    Dipped,
    Off,
}

impl Headlights {
    /// The setting a drive starts at: main beam when the lamps light the stage (`dark`, the sun below
    /// `relight::LAMPS_FROM`, as for the light pods), else off.
    pub fn at_start(dark: bool) -> Headlights {
        if dark {
            Headlights::Main
        } else {
            Headlights::Off
        }
    }

    pub fn next(self) -> Headlights {
        match self {
            Headlights::Main => Headlights::Dipped,
            Headlights::Dipped => Headlights::Off,
            Headlights::Off => Headlights::Main,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Headlights::Main => "main beam",
            Headlights::Dipped => "dipped",
            Headlights::Off => "off",
        }
    }
}

/// Whether the headlight key has put out the lamps of `kind`: the headlights and tail lights.
fn switched_off(kind: Kind, inputs: Inputs) -> bool {
    inputs.headlights == Headlights::Off && matches!(kind, Kind::Front | Kind::Tail)
}

/// Whether `light`'s lamp is lit with `inputs`. A record the game never switches keeps its `Active` value, but the
/// headlight key's off puts out a front or tail one too (ours: the light pods' extra lamps).
pub fn on(light: &Light, inputs: Inputs) -> bool {
    match light.fixed {
        Some(active) => active && !switched_off(light.kind, inputs),
        None => lit(light.kind, light.lamp, inputs),
    }
}

/// Whether lamp `lamp` of `kind` is lit with `inputs`.
pub fn lit(kind: Kind, lamp: u32, inputs: Inputs) -> bool {
    if switched_off(kind, inputs) {
        return false;
    }
    if let Some(game) = inputs.game {
        return game.lit(kind, lamp);
    }
    match kind {
        Kind::Front | Kind::Tail => true,
        Kind::Brake => inputs.brake > BRAKE_ON,
        Kind::Reverse => inputs.reverse,
    }
}

/// A car part that is drawn only while its lamp is in the state of its `Predicate` (`Switch = true`): the lit or the
/// unlit lamp mesh, or the lamp's glass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    pub kind: Kind,
    pub lamp: u32,
    /// `Predicate = on`: the lit lamp (the whole glass). `off`: the unlit one (the broken glass).
    pub lit: bool,
    /// A `lightglass_*` box: the part follows the lamp's glass, not its light.
    pub glass: bool,
    /// The game always draws the part ([`Switch::of_drawn`]): it stays drawn whatever its lamp's state and glows only
    /// while a lamp of its kind near it is lit (`lamp_shown` in `shader.wgsl`).
    pub steady: bool,
}

impl Switch {
    /// The switch of `part`, one of the car's `parts`, when it is a lamp's: by its switch box, or else by its name.
    /// Ours: many RSF cars switch their lamps' lit parts on the `light` or `brake` box, or with `Predicate = NotUsed`,
    /// so the game never draws them (the tail lamps of 43 installed cars, the headlamps of 42, 2026-10-31). A lamp's
    /// lit part, `e_light_lf_lit`, `e_light_lb_lit` and so on, that the game never draws follows its lamp, and so does
    /// its unlit pair `e_light_lb` when that one's box does not switch it. A lit part the game always draws stays (the
    /// GC8's `e_light_lb_lit` is its reverse lamp's reflector, which glowed white).
    pub fn of_part(part: &Section, parts: &[Section]) -> Option<Switch> {
        Switch::of_box(part).or_else(|| {
            let named = Switch::of_name(&part.name)?;
            let lit = if named.lit { Some(part) } else { car_parts::section(parts, &format!("{}_lit", part.name)) };
            lit.filter(|lit| Switch::of_box(lit).is_none() && !shown_at_start(lit)).map(|_| named)
        })
    }

    /// The switch a part's box and predicate give, or `None`.
    fn of_box(part: &Section) -> Option<Switch> {
        if !car_parts::is_switched(part) {
            return None;
        }
        let (kind, lamp, glass) = Kind::of_box(part.get("SwitchBox")?)?;
        let lit = match part.get("Predicate")? {
            "on" => true,
            "off" => false,
            _ => return None,
        };
        Some(Switch { kind, lamp, lit, glass, steady: false })
    }

    /// The lamp a part is by its name: `e_light_lf` and `e_light_rf` the headlamps', `e_light_lb`, `e_light_rb` and
    /// `e_light_m` the tail lamps', with `brake_` or `reverse_` after `e_light_` the brake or reverse lamps', and lit
    /// with `_lit` after.
    fn of_name(name: &str) -> Option<Switch> {
        let name = name.to_ascii_lowercase();
        let (name, lit) = name.strip_suffix("_lit").map_or((name.as_str(), false), |name| (name, true));
        let lamp = name.strip_prefix("e_light_")?;
        let lamp_box = if lamp.starts_with("brake_") || lamp.starts_with("reverse_") {
            lamp.to_owned()
        } else {
            format!("light_{lamp}")
        };
        let (kind, lamp, _) = Kind::of_box(&lamp_box)?;
        Some(Switch { kind, lamp, lit, glass: false, steady: false })
    }

    /// The switch of a lit part the game always draws, which [`Switch::of_part`] leaves out (ours): a `_lit` part
    /// shown from the start and switched by no lamp's box. RSF cars' "lights on" options draw their lamps' lit parts
    /// so (the M3 E30's headlamps, the Fiesta Rally2's tail lamps, the quattro A2's light pods), as do some installed
    /// cars (the GC8's). Its lamp is the one of its name ([`Switch::of_name`]), else the lamp whose point (`points`)
    /// is nearest its centre in the model, within [`PART_NEAR`] (an extra lamp: a pod, a bar, a bonnet lamp). Names
    /// come first: a tail lamp's lit part can cover its cluster's reversing lamp, whose point is then the nearest (the
    /// Fiesta Rally2's `e_light_lb_lit`).
    pub fn of_drawn(part: &Section, centre: Vec3, points: &[LampPoint]) -> Option<Switch> {
        let lit = part.name.to_ascii_lowercase().ends_with("_lit");
        if !lit || !shown_at_start(part) || Switch::of_box(part).is_some() {
            return None;
        }
        let placed = || {
            let distance = |point: &LampPoint| point.position.distance(centre);
            let nearest = points.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
            let (kind, lamp) = (nearest.light.kind, nearest.light.lamp);
            (distance(nearest) <= PART_NEAR).then_some(Switch { kind, lamp, lit, glass: false, steady: true })
        };
        Switch::of_name(&part.name).map(|named| Switch { steady: true, ..named }).or_else(placed)
    }

    /// The headlight that a lit part switched with other lamps shows (ours), such as a pod's lenses: an extra one
    /// ([`EXTRA`]) with the car's own pair, any with a tail lamp (the Focus WRC 2006's, Xsara WRC 2006's and Escort
    /// Cosworth Group A's pods glowed red). The one whose point lies nearest its `centre`, within [`PART_NEAR`], where
    /// its name is no lamp's.
    pub fn extra(&self, part: &Section, centre: Vec3, points: &[LampPoint]) -> Option<u32> {
        let least = match self.kind {
            Kind::Front => EXTRA,
            Kind::Tail => 0,
            _ => return None,
        };
        if !self.lit || self.glass || Switch::of_name(&part.name).is_some() {
            return None;
        }
        let distance = |point: &LampPoint| point.position.distance(centre);
        let near = points.iter().filter(|p| p.light.kind == Kind::Front && distance(p) <= PART_NEAR);
        let nearest = near.min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        Some(nearest.light.lamp).filter(|lamp| *lamp >= least)
    }

    /// A lit part of the lamp's light (ours; `mode.lamp`, `lamp_shown` in `shader.wgsl`): the colour it glows in, its
    /// texture's but a tail or brake lamp's red ([`LAMP_RED`]; a headlight's its lamp's, [`CarLights::glow`]), and its
    /// luminance on the lamp's axis, cd/m2: the kind's intensity ([`CANDELA`]) over the part's `area` seen along the
    /// axis (m2, [`projected_area`], held within [`LIT_AREA`]), so that the part shines as its cast light. The
    /// luminance is negative for a headlight's (`lamp_shown` takes a beam's pattern for it, a rear lamp's for the
    /// others). The rear lamps' textures are no guide: the GC8's brake parts are white reflectors, and the pale red
    /// lit textures of the Escort Mk II, Fiesta Rally3, 306 Maxi, 911 SC RS, Impreza N14 and Celica ST185 shone white
    /// at the lamps' luminance (2026-11-19).
    pub fn glow(&self, area: f32) -> [f32; 4] {
        let [r, g, b] = match self.kind {
            Kind::Tail | Kind::Brake => LAMP_RED,
            _ => [1.0; 3],
        };
        let luminance = CANDELA[self.kind as usize] / area.clamp(LIT_AREA[0], LIT_AREA[1]);
        [r, g, b, if self.kind == Kind::Front { -luminance } else { luminance }]
    }

    /// Whether the part is drawn with `inputs`. The glass is whole unless the game says otherwise.
    pub fn shown(&self, inputs: Inputs) -> bool {
        if self.steady {
            return true;
        }
        let on = if self.glass {
            inputs.game.is_none_or(|game| game.glass(self.kind, self.lamp))
        } else {
            lit(self.kind, self.lamp, inputs)
        };
        on == self.lit
    }
}

/// Whether a car shader class is a lamp's (its reflector or lens) rather than the body's: of a lit part with both, only
/// the lamp's faces glow, not the housing of a light pod or bar (the quattro A2's `e_lightpod_lit`: `CarPaint`,
/// `CarLight`, `CarPlastic`).
pub fn lamp_class(class: &str) -> bool {
    matches!(class, "CarLight" | "CarGlass" | "CarPlastic")
}

/// How far a lit part the game always draws may lie from its lamp's point, m ([`Switch::of_drawn`]): its centre
/// against the point.
const PART_NEAR: f32 = 0.3;

/// The flag a lamp's lens ([`lens_of`]) adds to its glow kind (`Shade::glow_kind`, `mode.glow.w`): `lamp_shown` takes
/// it to its lamp within `LENS_NEAR` (a lens), not `LAMP_NEAR` (a lit part).
pub const LENS: u8 = 8;
/// How near a switched lit part must come to a lamp's point to show it, m ([`bare`]).
const SHOWN_NEAR: f32 = 0.25;
/// The least area along the car of a switched lit part that shows its lamp, m² ([`projected_area`]; [`bare`]): the
/// Yaris Rally2's tail parts are one triangle seen edge on (0).
pub const SHOWN_AREA: f32 = 1e-4;
/// How near a lamp face block must come to a bare lamp's point to be its lens, m ([`lens_of`]).
const LENS_REACH: f32 = 0.15;

/// The lamps of `points` that can light but that no switched lit part of their kind comes near (`lit_parts`: the kind
/// and vertices, in the points' space, of each such part of at least [`SHOWN_AREA`]). The game shows them by their
/// flare alone, which we do not draw: a pod or tail lamp with no lit mesh (21 of 50 cars' pods and ramps, the Alpine
/// A110's and Delta HF 4WD's tails, 2026-11-19), a lit sliver (the Yaris Rally2's tails), a lit strip inside a housing
/// the game always draws (the Fiesta Rally2's tails). Their lenses glow instead ([`lens_of`]).
pub fn bare<'a>(points: &'a [LampPoint], lit_parts: &[(Kind, &[Vec3])]) -> Vec<&'a LampPoint> {
    let shown = |point: &LampPoint| {
        lit_parts.iter().any(|(kind, vertices)| {
            *kind == point.light.kind && vertices.iter().any(|v| v.distance(point.position) < SHOWN_NEAR)
        })
    };
    points.iter().filter(|p| p.light.fixed != Some(false) && !shown(p)).collect()
}

/// The bare lamp ([`bare`]) a lamp face block the game always draws is the lens of: the nearest that one of its
/// `vertices` comes within [`LENS_REACH`] of (ours). Its faces then glow while that lamp is lit, as far as
/// `LENS_NEAR` from a lit lamp of its kind (`lamp_shown`).
pub fn lens_of<'a>(vertices: &[Vec3], bare: &[&'a LampPoint]) -> Option<&'a LampPoint> {
    let reach = |point: &LampPoint| vertices.iter().map(|v| v.distance(point.position)).fold(f32::INFINITY, f32::min);
    bare.iter()
        .map(|p| (reach(p), *p))
        .filter(|(d, _)| *d < LENS_REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

/// Whether a part is shown at the stage start. The loader makes a part with `Switch = true` and a non-empty
/// `SwitchBox` and `Predicate` a `CGeomObjectSwitch` (`FUN_1001fc70`, `FUN_1001fde0`), hidden until its box is set to
/// its predicate (`FUN_10043090`). `CHH_World`'s vf14 (0x100690a0) sets every box whose name contains `light`, `brake`
/// or `reverse` to `off` (its table also lists `lightglass` and `brakedisc`, which those already match); other boxes
/// stay unset. So the unlit lights and brake discs (`Predicate = off`) are drawn and the lit ones are not.
pub fn shown_at_start(part: &Section) -> bool {
    let value = |key| part.get(key).filter(|v| !v.is_empty());
    match (car_parts::is_switched(part), value("SwitchBox"), value("Predicate")) {
        (true, Some(switch_box), Some(predicate)) => {
            ["light", "brake", "reverse"].iter().any(|n| switch_box.contains(n)) && predicate == "off"
        }
        _ => true,
    }
}

/// A `Light` section of `<car>_settings.ini`: one lamp. The defaults are the game's (`InitLights`).
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    pub kind: Kind,
    /// The lamp's index within its kind (`Id % 4`).
    pub lamp: u32,
    /// The lamp's `Point_light_*` section in `<car>.ini`, which gives its position and normal.
    pub part: String,
    /// Seconds to fade in when the lamp turns on, and to fade out when it turns off.
    pub fade_in: f32,
    pub fade_out: f32,
    /// Red, green and blue, 0 to 1.
    pub colour: [f32; 3],
    /// Luminous intensity on the lamp's axis, cd: the kind's ([`CANDELA`]), a headlight's by its car's year
    /// ([`Headlamp`]).
    pub candela: f32,
    /// `None` when the lamp switches the record. `Some(on)` when it never does, and the record keeps its `Active`
    /// value: `OnCarLight` switches only the first record with the lamp's `Id`, and only when the car has the lamp's
    /// switch box (the extra lamps of the RSF cars' light pods share the headlights' `Id`).
    pub fixed: Option<bool>,
}

/// A lamp's record and where it sits in the car's model.
#[derive(Debug, Clone, PartialEq)]
pub struct LampPoint {
    pub light: Light,
    /// The lamp's position and outward normal in the model (`Pos` and `Normal` of its `Point_light_*` section).
    pub position: Vec3,
    pub normal: Vec3,
}

/// The `Light` sections of `settings` whose lamp exists, each placed by its part in `parts`. As `InitLights` reads
/// them: `Light0`, `Light1`, ... up to the first one without an `Id` key.
///
/// A car with no headlight record that ever lights gets one per `Point_light_lf` and `Point_light_rf` part, in colour
/// `beam`, which lights the stage at night (ours). RSF cars ship that way when their top-level files are the modder's
/// "lights off" option, with no headlight records (the Focus WRC 2006, Fiesta WRC 2019, Delta HF 4WD, Escort Cosworth,
/// BMW M3 E30 and Lancer Evo IX samples) or with ones that are `Active = false` and have no switch box (the Escort
/// Mk II): RSF's car-parts picker swaps in the "on" option's files, which we do not apply (`notes/formats.md` "RSF
/// cars").
///
/// A tail record whose lamp faces forward is a headlight that is always on (ours, [`forward_tail`]), unless a
/// headlight record is at the same point.
pub fn lamp_points(settings: &[Section], parts: &[Section], beam: [f32; 3]) -> Vec<LampPoint> {
    let boxes: Vec<&str> =
        parts.iter().filter(|p| car_parts::is_switched(p)).filter_map(|p| p.get("SwitchBox")).collect();
    let records: Vec<&Section> = (0..)
        .map_while(|n| car_parts::section(settings, &format!("Light{n}")).filter(|s| s.get("Id").is_some()))
        .collect();
    // The game's key of a record: an `Id` it can't read is 0, which no lamp has.
    let id = |section: &Section| section.get("Id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let lights: Vec<Light> = records
        .iter()
        .enumerate()
        .filter_map(|(n, section)| {
            let mut light = light(section)?;
            let first = records[..n].iter().all(|other| id(other) != id(section));
            let switched = first && light.kind.box_name(light.lamp).is_some_and(|name| boxes.contains(&name.as_str()));
            light.fixed = (!switched).then(|| section.get("Active").is_some_and(|v| v.eq_ignore_ascii_case("true")));
            Some(light)
        })
        .collect();
    let lights_up = |light: &Light| light.kind == Kind::Front && light.fixed != Some(false);
    let headlights: Vec<String> = lights.iter().filter(|l| lights_up(l)).map(|l| l.part.clone()).collect();
    let placed = |light: Light| {
        let point = car_parts::section(parts, &light.part)?;
        Some(LampPoint { position: vector(point, "Pos")?, normal: vector(point, "Normal")?, light })
    };
    let lacking = !lights.iter().any(lights_up);
    let mut points: Vec<LampPoint> = lights
        .into_iter()
        .filter_map(placed)
        .filter_map(|point| {
            if !forward_tail(&point) {
                return Some(point);
            }
            (!headlights.contains(&point.light.part))
                .then(|| LampPoint { light: point.light.into_headlight(), ..point })
        })
        .collect();
    if lacking && !points.iter().any(|p| lights_up(&p.light)) {
        points.extend(
            HEADLIGHT_POINTS
                .into_iter()
                .zip(0..)
                .map(|(part, lamp)| Light {
                    kind: Kind::Front,
                    lamp,
                    part: part.to_owned(),
                    fade_in: 1.0,
                    fade_out: 1.0,
                    colour: beam,
                    candela: CANDELA[0],
                    fixed: None,
                })
                .filter_map(placed),
        );
    }
    points
}

/// Whether `point` is a tail record's lamp facing forward (the model's -z). Modders give always-on lamps the tail's
/// `Id`, as the game keeps that kind on and shows it by its flare: the Escort Cosworth's headlamps (255, 255, 100) and
/// pods, the 306 Maxi's pods, the C2 S1600's headlamps again (2026-11-19). As tail lamps they lit nothing ahead, at
/// 8 cd, and glowed red.
fn forward_tail(point: &LampPoint) -> bool {
    point.light.kind == Kind::Tail && point.normal.normalize_or_zero().z < -0.5
}

impl Light {
    /// The record as an always-on headlight in its own colour (ours, [`forward_tail`]): switched as the headlights,
    /// at their intensity, `Active` kept.
    fn into_headlight(self) -> Light {
        Light { kind: Kind::Front, candela: CANDELA[0], fixed: Some(self.fixed.unwrap_or(true)), ..self }
    }
}

/// The headlights' parts in `<car>.ini`, lamps 0 and 1.
const HEADLIGHT_POINTS: [&str; 2] = ["Point_light_lf", "Point_light_rf"];

/// `parts` (a `<car>.ini`) with the headlights' points it lacks taken from `on`, its "lights on" option's (ours): a car
/// installed with its lights off can lack them as well as its headlight records, and then lit nothing at night (the
/// GR Yaris Rally2).
pub fn with_headlight_points(parts: &[Section], on: &[Section]) -> Vec<Section> {
    let lacking = HEADLIGHT_POINTS.into_iter().filter(|point| car_parts::section(parts, point).is_none());
    parts.iter().chain(lacking.filter_map(|point| car_parts::section(on, point))).cloned().collect()
}

/// The headlights' colour of every retail car's records (`Red`, `Green`, `Blue` 255, 255, 233).
pub const RETAIL_HEADLIGHT: [f32; 3] = [1.0, 1.0, 233.0 / 255.0];

/// The colour of the first headlight record of `settings`, else [`RETAIL_HEADLIGHT`]. `settings` is a car-parts
/// option's `_settings.ini`, whose `Light` sections are the ones it replaces (`Light2`, `Light12`), in file order.
pub fn headlight_colour(settings: &[Section]) -> [f32; 3] {
    settings
        .iter()
        .filter(|s| s.name.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("Light")))
        .filter_map(light)
        .find(|light| light.kind == Kind::Front)
        .map_or(RETAIL_HEADLIGHT, |light| light.colour)
}

/// A `Light` section as a record, or `None` when it has no `Id` of a lamp kind or no `Car Part`.
fn light(section: &Section) -> Option<Light> {
    let id: u32 = section.get("Id")?.parse().ok()?;
    let number = |key: &str, default: f32| section.get(key).and_then(|v| v.parse::<f32>().ok()).unwrap_or(default);
    let kind = Kind::from_number(id / 4)?;
    Some(Light {
        kind,
        lamp: id % 4,
        part: section.get("Car Part")?.to_owned(),
        fade_in: number("Fade In Time", 1.0),
        fade_out: number("Fade Out Time", 1.0),
        colour: ["Red", "Green", "Blue"].map(|key| number(key, 255.0) / 255.0),
        candela: CANDELA[kind as usize],
        fixed: None,
    })
}

/// Three numbers of a key, as `x y z`.
fn vector(section: &Section, key: &str) -> Option<Vec3> {
    let values: Vec<f32> = section.get(key)?.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    match values[..] {
        [x, y, z] => Some(Vec3::new(x, y, z)),
        _ => None,
    }
}

/// The fade (0 to 1) of a lamp's light `since` seconds after it switched to `on`: it fades in while the lamp is on and out
/// while it is off, and `None` once an off lamp has faded out.
pub fn fade(light: &Light, on: bool, since: f32) -> Option<f32> {
    if on {
        Some(if light.fade_in > 0.0 { (since / light.fade_in).min(1.0) } else { 1.0 })
    } else if since < light.fade_out {
        Some(1.0 - since / light.fade_out)
    } else {
        None
    }
}

/// Seconds the lamp has been in its state at frame `index`. The look back stops after `horizon` seconds, which is
/// as long as any fade; a lamp in its state since the drive's first frame has been in it from before the start (the
/// countdown), `horizon`. `start(i)` is when frame `i` starts, `lit_at(i)` the lamp's state in frame `i`, and `now` the
/// time at the end of frame `index`.
pub fn since_switch(
    now: f64,
    index: usize,
    start: impl Fn(usize) -> f64,
    lit_at: impl Fn(usize) -> bool,
    horizon: f64,
) -> f32 {
    let state = lit_at(index);
    let mut first = index;
    while first > 0 && lit_at(first - 1) == state && now - start(first - 1) < horizon {
        first -= 1;
    }
    if first == 0 {
        return horizon as f32;
    }
    (now - start(first)) as f32
}

/// A lit lamp as a light on the stage at night (renderer addition, `Atmosphere::night`; the game has no night): its
/// kind, where it is, the way it points and the car's up (stage space), its colour times its intensity, and whether it
/// is a headlight's beam (`beam` in `lamps.wgsl`) rather than a lamp lighting what it faces, and then whether it is the
/// main beam rather than the dipped one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    pub kind: Kind,
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub colour: Vec3,
    pub beam: bool,
    pub main: bool,
    /// Metres: how far the farthest lamp merged into this one ([`fit`]) lies from its position, plus that lamp's own
    /// spread; 0 for a single lamp.
    pub spread: f32,
}

/// Each kind's luminous intensity on its axis, candela (ours): the headlights' dipped beam's hot spot (an ECE dipped
/// beam's, which reaches about 60 m; the main beam's axis gets five times it) and the rear lamps' typical ECE values
/// (R7: tail 4 to 17, stop 60 to 185; R23: reversing 80 to 300).
const CANDELA: [f32; 4] = [20000.0, 8.0, 100.0, 150.0];

/// A headlamp type (ours): its colour ([`lamp_colour`]) and how strong it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Headlamp {
    /// The colour, brightest channel 1.
    pub colour: [f32; 3],
    /// The dipped beam's hot spot, cd.
    pub candela: f32,
}

/// How far the eye adapts to a lamp's colour beside the moonlight and the other lamps: that share of its difference
/// from the display's white is not seen.
const ADAPTATION: f32 = 0.67;
/// The hot spot of xenon and LED dipped beams, cd: ECE R98 allows up to 140000, and typical ones are well over
/// halogen's 20000.
const MODERN_CANDELA: f32 = 35000.0;

impl Headlamp {
    /// The type a car of `year` has: halogen (3200 K) before 1998 and for no year, xenon (HID, 4300 K) from 1998, LED
    /// (5700 K) from 2010.
    pub fn of_year(year: Option<u32>) -> Headlamp {
        let (kelvin, candela) = match year {
            None | Some(..1998) => (3200.0, CANDELA[0]),
            Some(1998..2010) => (4300.0, MODERN_CANDELA),
            Some(_) => (5700.0, MODERN_CANDELA),
        };
        Headlamp { colour: lamp_colour(kelvin), candela }
    }
}

/// One kind of lamp as a car's description states it (ours; `rbr_car_spec::car::Lights`, `notes/renderer.md`
/// "Lights"): a colour, 0 to 1, in place of the model's records', and an intensity on its axis, cd, in place of the
/// kind's ([`CANDELA`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stated {
    pub colour: Option<[f32; 3]>,
    pub candela: Option<f32>,
}

/// A car's stated lamps by kind ([`Kind`] as the index), its extra headlights', and the colour of its instruments'
/// backlight (the brightest channel 1; `stage::Stage::backlight`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CarLights {
    pub lamps: [Stated; 4],
    /// The headlights past the car's own pair ([`EXTRA`]): its driving and fog lamps.
    pub extra: Stated,
    pub dash: Option<[f32; 3]>,
}

/// The first lamp of the headlights' kind that is not one of the car's own pair but an extra lamp (`Id` 6 and 7).
const EXTRA: u32 = 2;

impl CarLights {
    /// A car description's lamps. A colour goes before a temperature; a black colour and an intensity of nothing
    /// state nothing.
    pub fn of(lights: &rbr_car_spec::car::Lights) -> CarLights {
        let colour = |c: [u8; 3]| (c != [0; 3]).then(|| c.map(|v| f32::from(v) / 255.0));
        let lamp = |lamp: Option<rbr_car_spec::car::Lamp>| {
            lamp.map_or(Stated::default(), |l| Stated {
                colour: l.colour.and_then(colour).or(l.kelvin.map(|k| lamp_colour(k as f32))),
                candela: l.candela.map(|cd| cd as f32).filter(|cd| *cd > 0.0),
            })
        };
        CarLights {
            lamps: [lights.headlamp, lights.tail, lights.brake, lights.reverse].map(lamp),
            extra: lamp(lights.extra),
            dash: lights.dash.and_then(|dash| colour(dash.colour)).map(normalised),
        }
    }

    /// The colour and the intensity headlight `lamp` shines with: what is stated of it, else its record's `own` colour,
    /// else the type of the car's `year` ([`Headlamp`]), which a stated headlamp turns off. The retail colour is every
    /// record's default and says nothing. The headlamps' statement goes for the extra lamps too, but after their
    /// records' own colour: a car's yellow driving lamps stay yellow.
    fn headlight(&self, lamp: u32, own: [f32; 3], year: Option<u32>) -> ([f32; 3], f32) {
        let pair = self.lamps[Kind::Front as usize];
        let own = (own != RETAIL_HEADLIGHT).then_some(own);
        let typed = Headlamp::of_year(year.filter(|_| pair == Stated::default() && own.is_none()));
        let (colour, candela) = match lamp {
            ..EXTRA => (pair.colour.or(own), pair.candela),
            _ => (self.extra.colour.or(own).or(pair.colour), self.extra.candela.or(pair.candela)),
        };
        (colour.unwrap_or(typed.colour), candela.unwrap_or(typed.candela))
    }

    /// Gives each lamp of `points` its colour and intensity: a headlight's ([`CarLights::headlight`]), the others' as
    /// stated of their kind, whatever colour the record has.
    pub fn apply(&self, points: &mut [LampPoint], year: Option<u32>) {
        for light in points.iter_mut().map(|p| &mut p.light) {
            let stated = self.lamps[light.kind as usize];
            (light.colour, light.candela) = match light.kind {
                Kind::Front => self.headlight(light.lamp, light.colour, year),
                _ => (stated.colour.unwrap_or(light.colour), stated.candela.unwrap_or(light.candela)),
            };
        }
    }

    /// A lit part's `glow` ([`Switch::glow`]) for lamp `lamp` of `kind`, so that the lens and its cast light agree: a
    /// headlight's in the colour and at the intensity of its record in `points` (after [`CarLights::apply`]), a part
    /// of no record's as such a one's would be; the others' as stated.
    pub fn glow(
        &self,
        [r, g, b, luminance]: [f32; 4],
        (kind, lamp): (Kind, u32),
        points: &[LampPoint],
        year: Option<u32>,
    ) -> [f32; 4] {
        let stated = self.lamps[kind as usize];
        let (colour, candela) = match kind {
            Kind::Front => points
                .iter()
                .map(|p| &p.light)
                .find(|light| (light.kind, light.lamp) == (kind, lamp))
                .map_or_else(|| self.headlight(lamp, RETAIL_HEADLIGHT, year), |light| (light.colour, light.candela)),
            _ => (stated.colour.unwrap_or([r, g, b]), stated.candela.unwrap_or(CANDELA[kind as usize])),
        };
        let [r, g, b] = normalised(colour);
        [r, g, b, luminance * candela / CANDELA[kind as usize]]
    }
}

/// The colour a lamp of `kelvin` is shown in, brightest channel 1: a black body's, less the share of its difference
/// from the display's white (daylight, 6500 K) that the eye adapts to ([`ADAPTATION`]). A halogen lamp (3200 K) is a
/// warm white, a tungsten one (2900 K) warmer, xenon (4300 K) and LED (5700 K) whiter.
pub fn lamp_colour(t: f32) -> [f32; 3] {
    normalised(kelvin(t.clamp(1667.0, 25000.0)).map(|c| c.max(0.0).powf(1.0 - ADAPTATION)))
}

/// `colour` with its brightest channel 1.
pub fn normalised(colour: [f32; 3]) -> [f32; 3] {
    let top = colour[0].max(colour[1]).max(colour[2]);
    colour.map(|c| c / top)
}

/// Linear sRGB of a black body at `t` kelvin (1667 to 25000), brightest channel 1: Kim et al.'s cubic fit of the
/// Planckian locus's chromaticity, as XYZ at Y = 1.
const fn kelvin(t: f32) -> [f32; 3] {
    let x = if t < 4000.0 {
        -0.266_123_9e9 / (t * t * t) - 0.234_358_9e6 / (t * t) + 0.877_695_6e3 / t + 0.179_910
    } else {
        -3.025_846_9e9 / (t * t * t) + 2.107_038e6 / (t * t) + 0.222_634_7e3 / t + 0.240_390
    };
    let y = if t < 2222.0 {
        -1.106_381_4 * x * x * x - 1.348_110_2 * x * x + 2.185_558_3 * x - 0.202_196_83
    } else if t < 4000.0 {
        -0.954_947_6 * x * x * x - 1.374_185_9 * x * x + 2.091_37 * x - 0.167_488_67
    } else {
        3.081_758 * x * x * x - 5.873_387 * x * x + 3.751_129_9 * x - 0.370_014_83
    };
    let (cx, cz) = (x / y, (1.0 - x - y) / y);
    let r = 3.2406 * cx - 1.5372 - 0.4986 * cz;
    let g = -0.9689 * cx + 1.8758 + 0.0415 * cz;
    let b = 0.0557 * cx - 0.2040 + 1.0570 * cz;
    let top = if r > g { r } else { g };
    let top = if top > b { top } else { b };
    [r / top, g / top, b / top]
}

/// The range a lit part's area along its lamp's axis is held in, m2 ([`Switch::glow`]): a lamp's lens is a few
/// square centimetres to a few tenths of a square metre; outside that the part is not the lens alone (a whole rear
/// panel) or a sliver, and its luminance would be far off.
const LIT_AREA: [f32; 2] = [0.002, 0.1];

/// The area of the triangles `indices` over `vertices` (stage or model space, metres) seen along `axis` (unit): the
/// larger of their areas facing either way along it, so that a lens drawn as one sheet or as a closed shell counts
/// once.
pub fn projected_area(vertices: &[Vec3], indices: &[u32], axis: Vec3) -> f32 {
    let (mut ahead, mut behind) = (0.0f32, 0.0f32);
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| vertices[tri[k] as usize]);
        let facing = (b - a).cross(c - a).dot(axis) * 0.5;
        if facing > 0.0 {
            ahead += facing;
        } else {
            behind -= facing;
        }
    }
    ahead.max(behind)
}

/// The lamps' light per candela (`lamps.wgsl`'s unit: a stage surface facing the lamp 1 m away along its axis gets
/// `HEADLIGHT_UNIT` for `HEADLIGHT_CD`, `night.wgsl`).
const UNITS_PER_CANDELA: f32 = 3000.0 / 20000.0;

/// `light`'s lamp at `position` with outward normal `normal`, on a car whose front and top point along `forward` and
/// `up` (stage space), at `fade`, a headlight on main beam when `main`. The headlights point along the car, the others
/// along their normal. Its colour is the record's at the kind's luminous intensity ([`CANDELA`]).
pub fn lamp(light: &Light, position: Vec3, normal: Vec3, forward: Vec3, up: Vec3, fade: f32, main: bool) -> Lamp {
    let (candela, beam) = (light.candela, light.kind == Kind::Front);
    let forward = if beam { forward } else { normal };
    let colour = Vec3::from(light.colour);
    let luminance = colour.dot(Vec3::new(0.2126, 0.7152, 0.0722)).max(1e-3);
    let colour = colour / luminance * candela * UNITS_PER_CANDELA * fade;
    Lamp { kind: light.kind, position, forward, up, colour, beam, main: beam && main, spread: 0.0 }
}

fn intensity(lamp: &Lamp) -> f32 {
    lamp.colour.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// `a` and `b` as one lamp: the summed colour at the mean position weighted by intensity, the first's way of pointing
/// for a beam, else the sum of both, and the spread reaching the farther member.
fn merged(a: &Lamp, b: &Lamp) -> Lamp {
    let (wa, wb) = (intensity(a), intensity(b));
    let position =
        if wa + wb > 0.0 { (a.position * wa + b.position * wb) / (wa + wb) } else { (a.position + b.position) / 2.0 };
    let sum = a.forward + b.forward;
    let forward = if a.beam || sum.length_squared() < 1e-6 { a.forward } else { sum.normalize() };
    let reach = |l: &Lamp| l.position.distance(position) + l.spread;
    Lamp { position, forward, colour: a.colour + b.colour, spread: reach(a).max(reach(b)), ..*a }
}

/// At most `max` of `lamps` for the shaders, which take [`crate::renderer::MAX_LAMPS`] (ours): a car has more lit
/// lamps than that (a light pod bar, the bumper lamps, the tail and brake lights together), and the ones past the
/// last slot lit nothing, parts beside them stayed dark. The closest pair of one kind, beam and main merges first, so
/// pods sitting close together become fewer lamps of the summed light (at their mean position, [`Lamp::spread`] the
/// reach of the merge); only when no such pair remains is the weakest lamp dropped. Order stays, a merged lamp in the
/// earlier one's place.
pub fn fit(lamps: &[Lamp], max: usize) -> Vec<Lamp> {
    let mut lamps = lamps.to_vec();
    while lamps.len() > max {
        let mut pair: Option<(usize, usize, f32)> = None;
        for (i, a) in lamps.iter().enumerate() {
            for (j, b) in lamps.iter().enumerate().skip(i + 1) {
                let d = a.position.distance_squared(b.position);
                if (a.kind, a.beam, a.main) == (b.kind, b.beam, b.main) && pair.is_none_or(|(_, _, best)| d < best) {
                    pair = Some((i, j, d));
                }
            }
        }
        if let Some((i, j, _)) = pair {
            lamps[i] = merged(&lamps[i], &lamps[j]);
            lamps.remove(j);
        } else {
            let weakest = (0..lamps.len()).min_by(|&a, &b| intensity(&lamps[a]).total_cmp(&intensity(&lamps[b])));
            lamps.remove(weakest.unwrap_or(0));
        }
    }
    lamps
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_formats::ini;

    fn sections(text: &str) -> Vec<Section> {
        ini::parse(text).expect("ini")
    }

    fn test_lamp(kind: Kind, x: f32, red: f32) -> Lamp {
        let beam = kind == Kind::Front;
        Lamp {
            kind,
            position: Vec3::new(x, 0.0, 0.0),
            forward: Vec3::NEG_Z,
            up: Vec3::Y,
            colour: Vec3::new(red, 0.0, 0.0),
            beam,
            main: beam,
            spread: 0.0,
        }
    }

    #[test]
    fn fit_leaves_up_to_max_lamps_unchanged() {
        let lamps: Vec<Lamp> = (0..8).map(|i| test_lamp(Kind::Front, i as f32 * 0.1, 1.0)).collect();
        assert_eq!(fit(&lamps, 8), lamps);
    }

    #[test]
    fn fit_merges_the_closest_pods_and_keeps_the_tail_and_brake_lamps() {
        let mut lamps = vec![test_lamp(Kind::Front, -1.0, 10.0), test_lamp(Kind::Front, 1.0, 10.0)];
        lamps.extend([-0.285, -0.095, 0.095, 0.285].map(|x| test_lamp(Kind::Front, x, 1.0)));
        lamps.extend([test_lamp(Kind::Tail, -0.7, 1.0), test_lamp(Kind::Tail, 0.7, 1.0)]);
        lamps.extend([test_lamp(Kind::Brake, -0.7, 1.0), test_lamp(Kind::Brake, 0.7, 1.0)]);
        let fitted = fit(&lamps, 8);
        assert_eq!(fitted.len(), 8);
        // The pods 0.19 m apart are all equally close: the first pair merges, at its mean, spread half the gap.
        assert_eq!(fitted[2].colour, Vec3::new(2.0, 0.0, 0.0));
        assert!((fitted[2].position.x + 0.19).abs() < 1e-6);
        assert!((fitted[2].spread - 0.095).abs() < 1e-6);
        assert_eq!(fitted[0], lamps[0]);
        assert_eq!(fitted[1], lamps[1]);
        let count = |kind| fitted.iter().filter(|l| l.kind == kind).count();
        assert_eq!((count(Kind::Tail), count(Kind::Brake), count(Kind::Front)), (2, 2, 4));
        let total = |ls: &[Lamp]| ls.iter().filter(|l| l.kind == Kind::Front).map(|l| l.colour.x).sum::<f32>();
        assert_eq!(total(&fitted), total(&lamps));
    }

    #[test]
    fn fit_drops_the_weakest_when_no_lamps_can_merge() {
        let kinds = [Kind::Front, Kind::Tail, Kind::Brake, Kind::Reverse];
        let mut lamps: Vec<Lamp> =
            kinds.iter().enumerate().map(|(i, &k)| test_lamp(k, i as f32, 5.0 + i as f32)).collect();
        lamps.push(test_lamp(Kind::Front, 9.0, 1.0));
        let mut dipped = test_lamp(Kind::Front, 8.0, 2.0);
        dipped.main = false;
        lamps.push(dipped);
        let fitted = fit(&lamps, 4);
        assert_eq!(fitted.len(), 4);
        assert!(fitted.iter().all(|l| l.colour.x >= 5.0), "{fitted:?}");
    }

    #[test]
    fn headlights_point_along_the_car_and_the_others_along_their_normal() {
        let settings = sections("[Light0]\r\nId = 4\r\nCar Part = Point_light_lf\r\n[Light1]\r\nId = 12\r\nCar Part = Point_light_lb\r\nRed = 255\r\nGreen = 0\r\nBlue = 0\r\n");
        let [head, tail] = [0, 1].map(|i| light(&settings[i]).expect("light"));
        let (forward, up, outward) = (Vec3::NEG_Z, Vec3::Y, Vec3::new(0.0, 0.0, 1.0));
        let lit = lamp(&head, Vec3::ZERO, Vec3::new(0.3, 0.0, -0.9), forward, up, 0.5, true);
        assert!(lit.beam && lit.main);
        assert_eq!((lit.forward, lit.colour), (forward, Vec3::splat(1500.0)));
        let back = lamp(&tail, Vec3::ZERO, outward, forward, up, 1.0, true);
        assert!(!back.beam && !back.main);
        assert_eq!(back.forward, outward);
        assert!((back.colour - Vec3::new(8.0 * 0.15 / 0.2126, 0.0, 0.0)).length() < 1e-3, "{:?}", back.colour);
    }

    #[test]
    fn a_lit_part_shines_its_lamps_intensity_over_its_area_along_the_axis() {
        // A 0.2 by 0.1 m lens tilted 60 degrees off the axis, as one sheet and as a closed slab.
        let tilt = Vec3::new(0.0, 60f32.to_radians().cos(), 60f32.to_radians().sin());
        let sheet = [Vec3::ZERO, Vec3::X * 0.2, Vec3::X * 0.2 + tilt * 0.1, tilt * 0.1];
        let area = projected_area(&sheet, &[0, 1, 2, 0, 2, 3], Vec3::Z);
        assert!((area - 0.02 * 0.5).abs() < 1e-5, "{area}");
        let back: Vec<Vec3> = sheet.iter().map(|p| *p + Vec3::Z * 0.01).collect();
        let slab = [sheet.to_vec(), back].concat();
        assert!((projected_area(&slab, &[0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6], Vec3::Z) - area).abs() < 1e-5);
        let brake = Switch { kind: Kind::Brake, lamp: 0, lit: true, glass: false, steady: false };
        assert_eq!(brake.glow(0.01)[3], 10_000.0);
        assert_eq!(Switch { kind: Kind::Front, ..brake }.glow(0.02)[3], -1_000_000.0);
        // A sliver or a whole panel is held to a lens's size.
        assert_eq!(brake.glow(0.0)[3], 100.0 / LIT_AREA[0]);
    }

    fn point(kind: Kind, lamp: u32, colour: [f32; 3]) -> LampPoint {
        let light = Light {
            kind,
            lamp,
            part: String::new(),
            fade_in: 0.0,
            fade_out: 0.0,
            colour,
            candela: CANDELA[kind as usize],
            fixed: None,
        };
        LampPoint { light, position: Vec3::ZERO, normal: Vec3::Z }
    }

    fn lights_of(points: &[LampPoint]) -> Vec<([f32; 3], f32)> {
        points.iter().map(|p| (p.light.colour, p.light.candela)).collect()
    }

    #[test]
    fn stated_lamps_replace_the_records_and_the_glow() {
        let (amber, halogen) = ([1.0, 0.5, 0.0], lamp_colour(3200.0));
        let mut stated = CarLights::default();
        stated.lamps[Kind::Front as usize] = Stated { colour: Some(halogen), candela: Some(15000.0) };
        stated.lamps[Kind::Tail as usize] = Stated { colour: Some(amber), candela: None };
        stated.lamps[Kind::Reverse as usize] = Stated { colour: None, candela: Some(75.0) };
        let mut points = vec![
            point(Kind::Front, 0, [0.2, 0.4, 1.0]),
            point(Kind::Tail, 0, LAMP_RED),
            point(Kind::Brake, 0, LAMP_RED),
        ];
        stated.apply(&mut points, Some(2015));
        // A record with its own colour takes the stated one too, and the year says nothing beside it.
        assert_eq!(lights_of(&points), [(halogen, 15000.0), (amber, CANDELA[1]), (LAMP_RED, CANDELA[2])]);
        // The lens is as its lamp, colour and intensity.
        let glow = |glow, kind| stated.glow(glow, (kind, 0), &points, None);
        let front = Switch { kind: Kind::Front, lamp: 0, lit: true, glass: false, steady: false }.glow(0.01);
        assert_eq!(glow(front, Kind::Front), [halogen[0], halogen[1], halogen[2], front[3] * 0.75]);
        assert_eq!(glow([1.0, 0.0, 0.0, 800.0], Kind::Tail), [1.0, 0.5, 0.0, 800.0]);
        assert_eq!(glow([1.0, 0.0, 0.0, 800.0], Kind::Brake), [1.0, 0.0, 0.0, 800.0]);
        assert_eq!(glow([1.0, 1.0, 1.0, 900.0], Kind::Reverse), [1.0, 1.0, 1.0, 450.0]);
    }

    #[test]
    fn extra_headlights_keep_their_records_colour_or_take_their_own_statement() {
        let (yellow, halogen) = ([1.0, 0.8, 0.1], lamp_colour(3200.0));
        let mut stated = CarLights::default();
        stated.lamps[0] = Stated { colour: Some(halogen), candela: Some(15000.0) };
        let lamps = || {
            vec![point(Kind::Front, 0, yellow), point(Kind::Front, 2, yellow), point(Kind::Front, 3, RETAIL_HEADLIGHT)]
        };
        let mut points = lamps();
        stated.apply(&mut points, None);
        assert_eq!(lights_of(&points), [(halogen, 15000.0), (yellow, 15000.0), (halogen, 15000.0)]);
        assert_eq!(stated.glow([1.0, 1.0, 1.0, -1e6], (Kind::Front, 2), &points, None)[..3], yellow);

        stated.extra = Stated { colour: Some([1.0, 0.9, 0.3]), candela: Some(40000.0) };
        let mut points = lamps();
        stated.apply(&mut points, None);
        assert_eq!(lights_of(&points)[1..], [([1.0, 0.9, 0.3], 40000.0); 2]);
        assert_eq!(points[0].light.colour, halogen);
    }

    #[test]
    fn a_description_s_lamps_become_colours_and_intensities() {
        use rbr_car_spec::car::{Backlight, Lamp, Lights};
        let lights = Lights {
            headlamp: Some(Lamp { kelvin: Some(3200.0), colour: None, candela: Some(15000.0) }),
            tail: Some(Lamp { kelvin: Some(3200.0), colour: Some([255, 0, 0]), candela: Some(0.0) }),
            brake: Some(Lamp { kelvin: None, colour: Some([0, 0, 0]), candela: None }),
            reverse: None,
            extra: Some(Lamp { kelvin: None, colour: Some([255, 204, 51]), candela: None }),
            dash: Some(Backlight { colour: [51, 204, 102] }),
        };
        let stated = CarLights::of(&lights);
        assert_eq!(stated.lamps[0], Stated { colour: Some(lamp_colour(3200.0)), candela: Some(15000.0) });
        assert_eq!(stated.lamps[1], Stated { colour: Some([1.0, 0.0, 0.0]), candela: None });
        assert_eq!(stated.lamps[2..], [Stated::default(); 2]);
        assert_eq!(stated.extra, Stated { colour: Some([1.0, 0.8, 0.2]), candela: None });
        assert_eq!(stated.dash, Some([0.25, 1.0, 0.5]));
        assert_eq!(CarLights::of(&Lights::default()), CarLights::default());
    }

    #[test]
    fn headlamp_type_follows_the_year() {
        let of = |year| {
            let Headlamp { colour, candela } = Headlamp::of_year(year);
            (colour, candela)
        };
        let [halogen, xenon, led] = [3200.0, 4300.0, 5700.0].map(lamp_colour);
        for (year, expected) in [
            (None, (halogen, 20000.0)),
            (Some(1997), (halogen, 20000.0)),
            (Some(1998), (xenon, 35000.0)),
            (Some(2009), (xenon, 35000.0)),
            (Some(2010), (led, 35000.0)),
        ] {
            assert_eq!(of(year), expected, "{year:?}");
        }
    }

    #[test]
    fn kelvin_colours_are_warm_to_cool() {
        let [r, g, b] = kelvin(4300.0);
        assert_eq!(r, 1.0);
        assert!((g - 0.70).abs() < 0.03 && (b - 0.45).abs() < 0.03, "{g} {b}");
        let [r, g, b] = kelvin(5700.0);
        assert!(r == 1.0 && g > 0.85 && b > 0.78 && b < g, "{r} {g} {b}");
        let [r, g, b] = kelvin(6500.0);
        assert!(r.min(g).min(b) > 0.9, "daylight is near white: {r} {g} {b}");
    }

    #[test]
    fn a_hotter_lamp_is_whiter() {
        let shown = [2900.0, 3200.0, 4300.0, 5700.0].map(lamp_colour);
        assert!(shown.iter().all(|c| c[0] == 1.0 && c[1] < 1.0 && c[2] < c[1]), "each warm: {shown:?}");
        assert!(shown.windows(2).all(|c| c[0][1] < c[1][1] && c[0][2] < c[1][2]), "{shown:?}");
        // A halogen is a warm white on the display (sRGB 255, 230, 200), nowhere near the black body's own orange.
        assert!((shown[1][1] - 0.80).abs() < 0.03 && (shown[1][2] - 0.58).abs() < 0.03, "{:?}", shown[1]);
        assert!(shown[3][2] > 0.9, "{:?}", shown[3]);
    }

    #[test]
    fn only_retail_coloured_headlights_take_the_type() {
        let own = [1.0, 1.0, 100.0 / 255.0];
        let mut points = vec![
            point(Kind::Front, 0, RETAIL_HEADLIGHT),
            point(Kind::Front, 1, own),
            point(Kind::Tail, 0, RETAIL_HEADLIGHT),
        ];
        let unstated = CarLights::default();
        unstated.apply(&mut points, Some(2003));
        assert_eq!(lights_of(&points), [(lamp_colour(4300.0), 35000.0), (own, 20000.0), (RETAIL_HEADLIGHT, 8.0)]);
        // The lens of each is as its beam; a lit part of no record as one of the car's.
        let glow = |lamp| unstated.glow([1.0, 1.0, 1.0, -1e6], (Kind::Front, lamp), &points, Some(2003));
        let [r, g, b] = lamp_colour(4300.0);
        assert_eq!(glow(0), [r, g, b, -1.75e6]);
        assert_eq!(glow(1), [1.0, 1.0, own[2], -1e6]);
        assert_eq!(glow(2), glow(0));
    }

    #[test]
    fn brake_lights_follow_the_pedal_and_reverse_the_gear() {
        let pedal = |brake| Inputs { brake, ..Inputs::default() };
        assert!(!lit(Kind::Brake, 0, pedal(BRAKE_ON)));
        assert!(lit(Kind::Brake, 1, pedal(0.11)));
        assert!(lit(Kind::Reverse, 0, Inputs { reverse: true, ..Inputs::default() }));
        assert!(!lit(Kind::Reverse, 0, Inputs::default()));
        assert!(lit(Kind::Front, 0, Inputs::default()) && lit(Kind::Tail, 1, Inputs::default()));
    }

    #[test]
    fn the_games_lamps_switch_by_kind_master_and_lamp() {
        // As the standalone sent them on tanner-damage after the tree: front lamp 1 and its glass broken, brakes on.
        let lamps =
            Lamps { switches: [1, 0, 1, 1, 0, 0], master: 1, lamps: [0xd0d, 0xf0f, 0xf0f, 0xf0f, 0xf0f, 0xf0f] };
        let game = Inputs { brake: 0.0, reverse: true, game: Some(lamps), headlights: Headlights::Main };
        assert!(lit(Kind::Front, 0, game) && !lit(Kind::Front, 1, game));
        assert!(lit(Kind::Brake, 0, game), "the game's switch, not the brake word");
        assert!(!lit(Kind::Reverse, 0, game), "the game's switch, not the HUD gear");
        let glass = |lamp| Switch { kind: Kind::Front, lamp, lit: true, glass: true, steady: false };
        assert!(glass(0).shown(game) && !glass(1).shown(game));
        assert!(glass(1).shown(Inputs::default()), "whole without the game's word");
        let dark = Inputs { game: Some(Lamps { master: 0, ..lamps }), ..game };
        assert!(!lit(Kind::Tail, 0, dark), "the electrical damage puts every lamp out");
        let dipped = Inputs { headlights: Headlights::Dipped, ..game };
        assert!(lit(Kind::Front, 0, dipped) && lit(Kind::Tail, 0, dipped));
        let off = Inputs { headlights: Headlights::Off, ..game };
        assert!(!lit(Kind::Front, 0, off) && !lit(Kind::Tail, 0, off), "the headlight key");
        assert!(lit(Kind::Brake, 0, off), "the brake lights stay on the pedal");
    }

    #[test]
    fn the_headlights_start_on_only_in_the_dark() {
        assert_eq!(Headlights::at_start(true), Headlights::Main);
        assert_eq!(Headlights::at_start(false), Headlights::Off);
        assert_eq!(Headlights::Off.next(), Headlights::Main, "by day the key turns them on");
    }

    #[test]
    fn switch_parts_follow_their_box_and_predicate() {
        let parts = sections(
            "[e_light_lf_lit]\r\nSwitch = true\r\nSwitchBox = light_lf\r\nPredicate = on\r\n\
             [e_brake_lb]\r\nSwitch = true\r\nSwitchBox = brake_lb\r\nPredicate = off\r\n\
             [e_lightglass_lf]\r\nSwitch = true\r\nSwitchBox = lightglass_lf\r\nPredicate = on\r\n\
             [e_box_off]\r\nSwitch = true\r\nSwitchBox = horn\r\nPredicate = off\r\n",
        );
        let [lit_part, brake, glass, horn] = &parts[..] else {
            panic!("four sections");
        };
        assert_eq!(
            Switch::of_part(lit_part, &parts),
            Some(Switch { kind: Kind::Front, lamp: 0, lit: true, glass: false, steady: false })
        );
        assert_eq!(
            Switch::of_part(brake, &parts),
            Some(Switch { kind: Kind::Brake, lamp: 0, lit: false, glass: false, steady: false })
        );
        assert_eq!(
            Switch::of_part(glass, &parts),
            Some(Switch { kind: Kind::Front, lamp: 0, lit: true, glass: true, steady: false })
        );
        assert_eq!(Switch::of_part(horn, &parts), None);
        let unlit_brake = Switch { kind: Kind::Brake, lamp: 0, lit: false, glass: false, steady: false };
        assert!(unlit_brake.shown(Inputs::default()));
        assert!(!unlit_brake.shown(Inputs { brake: 0.5, ..Inputs::default() }));
        let unlit_head = Switch { kind: Kind::Front, lamp: 1, ..unlit_brake };
        assert!(!unlit_head.shown(Inputs::default()));
    }

    #[test]
    fn lamp_parts_the_game_never_lights_follow_their_lamp_by_name() {
        let parts = sections(
            "[e_light_lb]\r\nSwitch = false\r\nSwitchBox = light\r\nPredicate = off\r\n\
             [e_light_lb_lit]\r\nSwitch = true\r\nSwitchBox = light_lb\r\nPredicate = NotUsed\r\n\
             [e_light_brake_rb_lit]\r\nSwitch = true\r\nSwitchBox = brake\r\nPredicate = on\r\n\
             [e_light_reverse_lb]\r\nSwitch = false\r\nSwitchBox = reverse_lb\r\nPredicate = off\r\n\
             [e_light_reverse_lb_lit]\r\nSwitch = true\r\nSwitchBox = reverse_lb\r\nPredicate = on\r\n\
             [e_light_rb]\r\nSwitch = true\r\nSwitchBox = light\r\nPredicate = NotUsed\r\n\
             [e_light_rb_lit]\r\nSwitch = false\r\nSwitchBox = light\r\nPredicate = NotUsed\r\n\
             [e_light_m]\r\nSwitch = false\r\nSwitchBox = light\r\nPredicate = NotUsed\r\n\
             [e_light_lf_lit]\r\nSwitch = true\r\nSwitchBox = light\r\nPredicate = on\r\n",
        );
        let switch = |name| Switch::of_part(car_parts::section(&parts, name).unwrap(), &parts);
        let tail = Switch { kind: Kind::Tail, lamp: 0, lit: true, glass: false, steady: false };
        assert_eq!(switch("e_light_lb_lit"), Some(tail));
        assert_eq!(switch("e_light_lb"), Some(Switch { lit: false, ..tail }));
        assert_eq!(switch("e_light_brake_rb_lit"), Some(Switch { kind: Kind::Brake, lamp: 1, ..tail }));
        assert_eq!(switch("e_light_reverse_lb"), None, "its lit pair has its box");
        assert_eq!(switch("e_light_rb_lit"), None, "the game always draws it");
        assert_eq!(switch("e_light_rb"), None, "its lit pair is always drawn");
        assert_eq!(switch("e_light_m"), None, "no lit pair");
        assert_eq!(switch("e_light_lf_lit"), Some(Switch { kind: Kind::Front, ..tail }));
        assert_eq!(tail.glow(0.01)[..3], [1.0, 0.0, 0.0], "red");
        assert_eq!(Switch { kind: Kind::Brake, ..tail }.glow(0.01)[..3], [1.0, 0.0, 0.0], "red whatever its texture");
        assert_eq!(Switch { kind: Kind::Front, ..tail }.glow(0.01)[..3], [1.0; 3], "in its texture's colour");
    }

    #[test]
    fn lit_parts_the_game_always_draws_take_their_lamp_by_name_then_place() {
        let parts = sections(
            "[e_light_rb_lit]\r\nSwitch = false\r\n\
             [e_lightpod_lit]\r\nSwitch = false\r\n\
             [e_lightpod]\r\nSwitch = false\r\n\
             [e_light_lf_lit]\r\nSwitch = true\r\nSwitchBox = light\r\nPredicate = on\r\n\
             [e_light_m_lit]\r\nSwitch = true\r\nSwitchBox = light_m\r\nPredicate = off\r\n\
             [Point_light_rb]\r\nNormal = 0 0 1\r\nPos = -0.6 0.5 2\r\n\
             [Point_light_pod]\r\nNormal = 0 0 -1\r\nPos = 0.3 0.8 -2\r\n",
        );
        let settings = sections(
            "[Light0]\r\nId = 13\r\nCar Part = Point_light_rb\r\n[Light1]\r\nId = 6\r\nCar Part = Point_light_pod\r\n",
        );
        let points = lamp_points(&settings, &parts, RETAIL_HEADLIGHT);
        let drawn = |name, centre| Switch::of_drawn(car_parts::section(&parts, name).unwrap(), centre, &points);
        let tail = Switch { kind: Kind::Tail, lamp: 1, lit: true, glass: false, steady: true };
        assert_eq!(drawn("e_light_rb_lit", Vec3::new(0.3, 0.8, -2.0)), Some(tail), "by its name wherever it is");
        let pod = Switch { kind: Kind::Front, lamp: 2, ..tail };
        assert_eq!(drawn("e_lightpod_lit", Vec3::new(0.3, 0.6, -2.1)), Some(pod), "by the nearest point");
        assert_eq!(drawn("e_lightpod_lit", Vec3::new(0.3, 0.4, -2.0)), None, "too far from every point");
        assert_eq!(drawn("e_lightpod", Vec3::new(0.3, 0.8, -2.0)), None, "not a lit part");
        // A part lit with the car's own headlamp, by the pod's point: the pod's, unless its name says the headlamp's.
        let extra = |kind, name, centre| {
            let own = Switch { kind, lamp: 0, lit: true, glass: false, steady: false };
            own.extra(car_parts::section(&parts, name).unwrap(), centre, &points)
        };
        assert_eq!(extra(Kind::Front, "e_lightpod_lit", Vec3::new(0.3, 0.6, -2.1)), Some(2));
        assert_eq!(extra(Kind::Tail, "e_lightpod_lit", Vec3::new(0.3, 0.6, -2.1)), Some(2), "a tail lamp's box");
        assert_eq!(extra(Kind::Front, "e_lightpod_lit", Vec3::new(0.3, 0.4, -2.0)), None);
        assert_eq!(extra(Kind::Front, "e_light_lf_lit", Vec3::new(0.3, 0.6, -2.1)), None);
        assert_eq!(drawn("e_light_lf_lit", Vec3::ZERO), None, "hidden until switched");
        assert_eq!(drawn("e_light_m_lit", Vec3::new(0.3, 0.8, -2.0)), None, "its box switches it");
        let dark = Inputs { game: Some(Lamps::default()), ..Inputs::default() };
        assert!(tail.shown(dark) && pod.shown(Inputs::default()), "always drawn");
    }

    #[test]
    fn lamps_with_no_switched_lit_part_take_the_lens_at_them() {
        let point = |part: &str, x: f32, fixed| LampPoint {
            light: Light {
                kind: Kind::Front,
                lamp: 0,
                part: part.to_owned(),
                fade_in: 1.0,
                fade_out: 1.0,
                colour: RETAIL_HEADLIGHT,
                candela: CANDELA[0],
                fixed,
            },
            position: Vec3::new(x, 0.0, 0.0),
            normal: Vec3::NEG_Z,
        };
        let points = [point("pod", 0.0, Some(true)), point("lf", 1.0, None), point("unlit", 2.0, Some(false))];
        let headlamp = [Vec3::new(1.05, 0.0, 0.0)];
        let bare = bare(&points, &[(Kind::Front, &headlamp), (Kind::Tail, &[Vec3::ZERO])]);
        assert_eq!(bare.iter().map(|p| p.light.part.as_str()).collect::<Vec<_>>(), ["pod"], "a tail part shows no pod");
        let lens = lens_of(&[Vec3::new(0.1, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0)], &bare);
        assert_eq!(lens.map(|p| p.light.part.as_str()), Some("pod"));
        assert_eq!(lens_of(&[Vec3::new(0.3, 0.0, 0.0)], &bare), None, "too far from the pod");
    }

    #[test]
    fn lamp_classes_are_the_lens_and_reflector() {
        assert!(["CarLight", "CarGlass", "CarPlastic"].into_iter().all(lamp_class));
        assert!(!["CarPaint", "CarChrome", "CarIntGlass"].into_iter().any(lamp_class));
    }

    #[test]
    fn settings_give_each_lamp_its_record_and_defaults() {
        let settings = sections(
            "[Light0]\r\nId = 16\r\nCar Part = Point_light_brake_lb\r\nFade In Time = 0.025\r\nFade Out Time = 0.05\r\n\
             Red = 255\r\nGreen = 0\r\nBlue = 0\r\nTexture = Light.dds\r\nSize = 0.25\r\n\
             [Light1]\r\nId = 4\r\nCar Part = Point_light_lf\r\n\
             [Light2]\r\nId = 8\r\nCar Part = Point_light_nothing\r\n",
        );
        let brake = light(&settings[0]).expect("brake");
        assert_eq!((brake.kind, brake.lamp), (Kind::Brake, 0));
        assert_eq!((brake.fade_in, brake.fade_out), (0.025, 0.05));
        assert_eq!(brake.colour, [1.0, 0.0, 0.0]);
        let front = light(&settings[1]).expect("front");
        assert_eq!((front.kind, front.lamp, front.fade_in, front.fade_out), (Kind::Front, 0, 1.0, 1.0));
        assert_eq!(front.colour, [1.0; 3]);
        assert!(light(&settings[2]).is_none(), "kind 2 has no lamps");
    }

    #[test]
    fn lamps_sit_at_their_part() {
        let parts = sections("[Point_light_lf]\r\nNormal = 0 0 -1\r\nPos = 1 2 3\r\n");
        let settings = sections(
            "[Light0]\r\nId = 4\r\nCar Part = Point_light_lf\r\nActive = true\r\n\
             [Light1]\r\nId = 5\r\nCar Part = Point_light_gone\r\n",
        );
        let [point] = &lamp_points(&settings, &parts, RETAIL_HEADLIGHT)[..] else {
            panic!("one lamp");
        };
        assert_eq!((point.position, point.normal), (Vec3::new(1.0, 2.0, 3.0), Vec3::NEG_Z));
    }

    #[test]
    fn only_the_first_record_of_a_lamp_with_its_box_switches() {
        // As the RSF Evo IX's light pods: three records share the right headlight's `Id`; the reverse lamp has no box.
        let parts = sections(
            "[e_light_rf_lit]\r\nSwitch = true\r\nSwitchBox = light_rf\r\nPredicate = on\r\n\
             [e_reverse_lb]\r\nSwitch = false\r\nSwitchBox = reverse_lb\r\nPredicate = on\r\n\
             [Point_light_rf]\r\nPos = 0 0 0\r\nNormal = 0 0 -1\r\n[Point_light_bon1]\r\nPos = 0 1 0\r\nNormal = 0 0 -1\r\n\
             [Point_light_bon2]\r\nPos = 0 2 0\r\nNormal = 0 0 -1\r\n[Point_light_reverse_lb]\r\nPos = 0 0 1\r\nNormal = 0 0 1\r\n",
        );
        let settings = sections(
            "[Light0]\r\nId = 5\r\nCar Part = Point_light_rf\r\nActive = false\r\n\
             [Light1]\r\nId = 5\r\nCar Part = Point_light_bon1\r\nActive = true\r\n\
             [Light3]\r\nId = 5\r\nCar Part = Point_light_bon2\r\nActive = true\r\n\
             [Light2]\r\nId =\r\nCar Part =\r\n\
             [Light4]\r\nId = 20\r\nCar Part = Point_light_reverse_lb\r\n\
             [Light6]\r\nId = 16\r\nCar Part = Point_light_rf\r\n",
        );
        let points = lamp_points(&settings, &parts, RETAIL_HEADLIGHT);
        let fixed: Vec<(&str, Option<bool>)> = points.iter().map(|p| (p.light.part.as_str(), p.light.fixed)).collect();
        assert_eq!(
            fixed,
            [
                ("Point_light_rf", None),
                ("Point_light_bon1", Some(true)),
                ("Point_light_bon2", Some(true)),
                ("Point_light_reverse_lb", Some(false)),
            ],
            "the empty Id is read and skipped, and the reading stops at the missing Light5"
        );
        let lit_with = |headlights| {
            let inputs = Inputs { headlights, ..Inputs::default() };
            points.iter().map(|p| on(&p.light, inputs)).collect::<Vec<_>>()
        };
        assert_eq!(lit_with(Headlights::Main), [true, true, true, false]);
        assert_eq!(lit_with(Headlights::Off), [false; 4], "the headlight key puts the pods out too");
    }

    #[test]
    fn forward_tail_records_are_always_on_headlights() {
        // As the Escort Cosworth's lights-on option: its headlamps and pods on tail `Id`s 14 and 15.
        let parts = sections(
            "[Point_light_lf]\r\nPos = 0.7 0.5 -3\r\nNormal = 0 0 -1\r\n[Point_light_lb]\r\nPos = 0.7 0.7 0.7\r\nNormal = 0 0 1\r\n\
             [Point_light_bon1]\r\nPos = 0.3 0.7 -2.8\r\nNormal = 0.34 0 -0.94\r\n",
        );
        let settings = sections(
            "[Light0]\r\nId = 4\r\nCar Part = Point_light_lf\r\nActive = true\r\n\
             [Light1]\r\nId = 12\r\nCar Part = Point_light_lb\r\nRed = 255\r\nGreen = 0\r\nBlue = 0\r\n\
             [Light2]\r\nId = 14\r\nCar Part = Point_light_lf\r\nActive = true\r\nBlue = 100\r\n\
             [Light3]\r\nId = 15\r\nCar Part = Point_light_bon1\r\nActive = true\r\nBlue = 233\r\n",
        );
        let points = lamp_points(&settings, &parts, RETAIL_HEADLIGHT);
        let kinds: Vec<(Kind, &str)> = points.iter().map(|p| (p.light.kind, p.light.part.as_str())).collect();
        assert_eq!(
            kinds,
            [(Kind::Front, "Point_light_lf"), (Kind::Tail, "Point_light_lb"), (Kind::Front, "Point_light_bon1")],
            "the one on the headlight's point goes"
        );
        let pod = &points[2].light;
        assert_eq!((pod.candela, pod.fixed, pod.colour), (CANDELA[0], Some(true), RETAIL_HEADLIGHT));
        assert!(on(pod, Inputs::default()) && !on(pod, Inputs { headlights: Headlights::Off, ..Inputs::default() }));
        // Alone, they are the car's headlights: no beams are added on top.
        let only = sections("[Light0]\r\nId = 14\r\nCar Part = Point_light_lf\r\nActive = true\r\n");
        let points = lamp_points(&only, &parts, RETAIL_HEADLIGHT);
        assert_eq!(points.iter().map(|p| p.light.kind).collect::<Vec<_>>(), [Kind::Front]);
    }

    #[test]
    fn a_car_without_headlight_records_gets_beams() {
        // As the RSF Focus WRC 2006 as installed (its "lights off" option): brake records only, both headlight points.
        let parts = sections(
            "[Point_light_lf]\r\nPos = -1 0 0\r\nNormal = 0 0 -1\r\n[Point_light_rf]\r\nPos = 1 0 0\r\nNormal = 0 0 -1\r\n\
             [Point_light_brake_lb]\r\nPos = 0 0 2\r\nNormal = 0 0 1\r\n",
        );
        let settings = sections("[Light0]\r\nId = 16\r\nCar Part = Point_light_brake_lb\r\nActive = false\r\n");
        let warm = [1.0, 0.8, 0.6];
        let points = lamp_points(&settings, &parts, warm);
        assert_eq!(points[1].light.colour, warm);
        let beams: Vec<(Kind, u32, Option<bool>)> =
            points.iter().map(|p| (p.light.kind, p.light.lamp, p.light.fixed)).collect();
        assert_eq!(beams, [(Kind::Brake, 0, Some(false)), (Kind::Front, 0, None), (Kind::Front, 1, None)]);
    }

    #[test]
    fn a_car_whose_headlight_records_never_light_gets_beams() {
        // As the RSF Escort Mk II as installed: headlight records `Active = false`, its lamps' parts on the `light` box.
        let parts = sections(
            "[e_light_lf_lit]\r\nSwitch = true\r\nSwitchBox = light\r\nPredicate = off\r\n\
             [Point_light_lf]\r\nPos = -1 0 0\r\nNormal = 0 0 -1\r\n[Point_light_rf]\r\nPos = 1 0 0\r\nNormal = 0 0 -1\r\n",
        );
        let off = "[Light0]\r\nId = 4\r\nCar Part = Point_light_lf\r\nActive = false\r\n\
                   [Light1]\r\nId = 5\r\nCar Part = Point_light_rf\r\nActive = false\r\n";
        let beams = |settings: &str| -> Vec<(u32, Option<bool>)> {
            lamp_points(&sections(settings), &parts, RETAIL_HEADLIGHT)
                .iter()
                .map(|p| (p.light.lamp, p.light.fixed))
                .collect()
        };
        assert_eq!(beams(off), [(0, Some(false)), (1, Some(false)), (0, None), (1, None)]);
        let on = off.replace("false", "true");
        assert_eq!(beams(&on), [(0, Some(true)), (1, Some(true))], "the \"on\" option's lamps always light");
    }

    #[test]
    fn a_car_without_headlight_points_takes_them_from_its_lights_on_option() {
        // As the RSF GR Yaris Rally2 as installed: no headlight records and no headlight points, which its "lights on"
        // option's `<car>.ini` has.
        let parts = sections("[Point_light_rf]\r\nPos = 1 0 0\r\nNormal = 0 0 -1\r\n");
        let on = sections(
            "[Point_light_rf]\r\nPos = 5 0 0\r\nNormal = 0 0 -1\r\n[Point_light_lf]\r\nPos = -1 0 0\r\nNormal = 0 0 -1\r\n",
        );
        let parts = with_headlight_points(&parts, &on);
        let points = lamp_points(&[], &parts, RETAIL_HEADLIGHT);
        let beams: Vec<(Kind, u32, Vec3)> = points.iter().map(|p| (p.light.kind, p.light.lamp, p.position)).collect();
        assert_eq!(beams, [(Kind::Front, 0, Vec3::new(-1.0, 0.0, 0.0)), (Kind::Front, 1, Vec3::X)]);
        assert_eq!(with_headlight_points(&parts, &[]), parts, "nothing to take");
    }

    #[test]
    fn the_headlight_colour_is_the_first_front_record_of_an_option() {
        // As the RSF Escort Cosworth's "lights on" option: tail records only, on the front points.
        let tails =
            sections("[Light6]\r\nId = 14\r\nCar Part = Point_light_lf\r\nRed = 255\r\nGreen = 255\r\nBlue = 100\r\n");
        assert_eq!(headlight_colour(&tails), RETAIL_HEADLIGHT);
        let on = sections(
            "[Light2]\r\nId = 16\r\nCar Part = Point_light_brake_lb\r\nRed = 255\r\nGreen = 0\r\nBlue = 0\r\n\
             [Light4]\r\nId = 4\r\nCar Part = Point_light_lf\r\nRed = 255\r\nGreen = 255\r\nBlue = 200\r\n",
        );
        assert_eq!(headlight_colour(&on), [1.0, 1.0, 200.0 / 255.0]);
    }

    #[test]
    fn fades_run_in_while_on_and_out_while_off() {
        let settings = sections("[Light0]\r\nId = 4\r\nCar Part = p\r\nFade In Time = 1\r\nFade Out Time = 0.5\r\n");
        let light = light(&settings[0]).expect("light");
        assert_eq!(fade(&light, true, 0.0), Some(0.0));
        assert_eq!(fade(&light, true, 0.25), Some(0.25));
        assert_eq!(fade(&light, true, 2.0), Some(1.0));
        assert_eq!(fade(&light, false, 0.25), Some(0.5));
        assert_eq!(fade(&light, false, 0.5), None);
    }

    #[test]
    fn since_switch_counts_back_to_the_last_change_within_the_horizon() {
        // Frames of 0.1 s; the lamp is lit from frame 2 on, and the end of frame 4 is 0.5 s.
        let starts = |i: usize| i as f64 * 0.1;
        let lit_at = |i: usize| i >= 2;
        assert!((since_switch(0.5, 4, starts, lit_at, 1.0) - 0.3).abs() < 1e-6);
        assert!((since_switch(0.5, 4, starts, lit_at, 0.1) - 0.1).abs() < 1e-6);
        // Unlit from the first frame: settled, not fading out from a light it never had.
        assert_eq!(since_switch(0.15, 1, starts, lit_at, 1.0), 1.0);
    }
}

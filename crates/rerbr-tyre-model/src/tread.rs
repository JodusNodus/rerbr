//! The physical car's tyre temperature (ours): per wheel a thin skin of
//! the tread, the tread under it and the carcass, heated by the patch's friction power and the rolling resistance,
//! cooled by the air and the road, with the grip a published curve of the tread's temperature. The structure and the
//! convection, conduction and heat-share functions are [`crate::thermal`]'s; none of
//! NGP's numbers is used here: the capacities from the rubber's published properties and the size, the road
//! coupling from West & Limebeer's, the working window from the maker's table (`data/tyres/SOURCES.md`).
//!
//! Flows, W: into the tread the share of the tread blocks' deformation cycle the rubber keeps ([`deformation_heat`]);
//! into the skin the tyre's share of the rest of the slip power, the surface's friction; from the skin conduction into
//! the tread, convection to the air and conduction to the road over the patch's non-sliding share; into the tread and
//! the carcass the rolling resistance's power by their capacities; from the tread conduction into the carcass; from the
//! carcass convection to the air over the sidewalls. Explicit steps; the skin's time constant, the shortest, is under
//! a second.

use crate::thermal::{convection, Temperatures, RUBBER_CONDUCTIVITY, TYRE_SHARE};
use serde::Deserialize;

/// Whether the brush's grip follows the tread's temperature: on (user decision, with the preheated start
/// [`Tread::start`]), since the heating matches Pirelli's window and pressure rise under a person's driving
/// ([`RIM_SHARE`]). Off, the temperatures are tracked and reported and the factor is 1.
pub const GRIP_FROM_TEMPERATURE: bool = true;

/// The share of the abrasion a wet road takes away, at wetness 1, a guess: friction lost in a water film wears little
/// (Persson, arXiv 2503.19494), about 30 % less tread wear is quoted for wet roads (an excerpt of Tribology
/// International S0301679X25002476), and locked skids wore tyres little wet, to the cords dry (`lambourn-wesley-2010`).
const WET_WEAR_RELIEF: f64 = 0.3;

/// The abrasion a tread over its window's top gains per kelvin. A guess: two road treads on a test trailer gain 1.5 and
/// 2.4 % of their wear at 75-80 °C per kelvin, from 50 to 80 °C (Gent & Walter, Fig. 13.45); no rally compound is
/// measured. Counted from the window's top because the types' coefficients hold inside it.
const HOT_WEAR: f64 = 0.02;

/// The grip a tread worn out has lost of a new one's ([`wear_grip`]), a guess: a racing compound is down 2 % at 0.4
/// worn, 9 at 0.8 and 20 worn out (`west-e-thesis-2020`, Fig. 3.15), a bald road tyre 9-15 % on gravel
/// (`proctor-parker-2019-satc`) and nothing on dry asphalt before the cords (`lambourn-wesley-2010`). A tenth, as the
/// square: one stage's wear (about 14 %) costs 0.2 %, a loop of three 1.8 %.
const WEAR_GRIP_LOSS: f64 = 0.10;

/// The grip factor of a tread worn by `worn` (0 new to 1): 1 new, falling as the square of the wear (the blocks' edges
/// round off slowly and the tread goes off at its end). Not a summer road tyre's, whose dry
/// grip rises as it wears (`data/tyres/SOURCES.md` "Tyre wear").
pub fn wear_grip(worn: f64) -> f64 {
    1.0 - WEAR_GRIP_LOSS * worn * worn
}

/// The air's temperature where a stage gives none ([`Params::on_stage`]), K. A setting of ours: a mild stage day, the
/// brakes' 20 °C.
pub const AMBIENT: f64 = 293.15;
/// The road's temperature over the air's where a stage gives none, K: West & Limebeer's 35 °C track in 25 °C air (VSD 2022, Table 2).
pub const ROAD_OVER_AIR: f64 = 10.0;
/// Maximum artificial heating at a stage start, °C (WRC Sporting Regulations 13.1.3).
/// Ambient heat can take the tyre above this. The research rig sets its own initial state.
pub const START_C: f32 = 35.0;

/// The tread rubber's density, kg/m³: a carbon-black filled NR/SBR tread compound 1052 (Polymers 15 (2023) 4503,
/// recipe 1).
const RUBBER_DENSITY: f64 = 1052.0;
/// The tread's specific heat, J/(kg·K), and the carcass's: West & Limebeer's race tyre (VSD 2022, Table 2: 2.4 and
/// 1.6 kJ/kg·K; Gent & Walter give 1300 for a whole passenger tyre, rolling resistance chapter).
const TREAD_SPECIFIC_HEAT: f64 = 2400.0;
const CARCASS_SPECIFIC_HEAT: f64 = 1600.0;
/// The share of the tread band's area the grooves take, from the tread rule of the FIA 2006 (17 % at least): the
/// rubber is the rest. Makers' own treads have more: 31 % on tarmac (`pirelli-citroen-racing-trophy-2011`), 39 % by
/// volume on gravel (`ep4605249b1-michelin-rally-block`).
const GROOVE_SHARE: f64 = 0.17;
/// The skin's thickness, m. A setting of ours, the size of the model's top node: the depth heat reaches in a corner's
/// time, sqrt(α t) with α = k/(ρ c) = 1e-7 m²/s and t about 2.5 s; 1 to 10 s give 0.3 to 1 mm.
const SKIN: f64 = 0.0005;
/// The areal densities of a tyre's tread band and sidewall, kg/m²: 20.2 and 5.9 (Gent & Walter, ch. 10, a car tyre's
/// bands), for the carcass's mass: band and sidewalls less the tread rubber. The tarmac type's tyre comes to 10.1 kg,
/// where makers' weigh 9.5-11.5; the gravel type's to 10.0, where theirs weigh 12.1-16.2
/// (`michelin-recommendations-2018-03`, `versenyabroncs-hankook-rally-weights`,
/// `dmack-2011-wrc-technical-information`): it lacks a gravel tyre's stronger carcass and warms too fast.
const BAND_DENSITY: f64 = 20.2;
const SIDEWALL_DENSITY: f64 = 5.9;
/// The road's conduction coefficient over the patch, W/(m²·K): Kelly & Sharp's as West & Limebeer take it (VSD 2022,
/// Table 2).
const ROAD_CONDUCTION: f64 = 12_000.0;
/// The share of the patch that conducts to the road: the mean of West & Limebeer's non-sliding shares of the patch
/// (0.3 and 0.8; VSD 2022, Table 2, eq. 14).
const ROAD_SHARE: f64 = 0.55;
/// The conductance between the tread and the carcass per tread area, W/(m²·K): West & Limebeer's fitted `p3` for the
/// four tyres of a race car (252.5, 263.5, 174.9 and 181.4: `west-e-thesis-2020` Table B.5), over the tread's area
/// πDW as they take it; their fits to telemetry stand for the whole path through the belt packages. The skin-tread
/// conduction is the rubber's across the nodes' distance, half the tread's depth.
const TREAD_CARCASS_CONDUCTION: f64 = 218.1;
/// The share of the brake disc's radiation that reaches the rim and through it the tyre's carcass and gas; it stands for
/// the whole disc-to-wheel path (radiation onto the rim barrel, conduction through the hat and bolts, the air inside
/// the wheel). No published split (Stefanelli et al., Vehicles 6 (2024) 77, model the disc-to-wheel conduction with a
/// fitted coefficient). Set to match Pirelli's measured pressure rise on a tarmac stage (`pirelli-ra-asphalt-pdf`: the
/// medium RA7 from 1.6 bar cold to 2.0-2.3 hot, a mean gas temperature of 66-97 °C, 81 in the middle, from a cold start at
/// the air's) under a driver at a person's intensity (the autopilot's plan at 10 and 8 m/s², |a| p95 1.04 g against
/// 1.03 g on a recorded drive): on RSF 179 0.25 gives the carcass 68 °C at most, 0.4 79, 0.5 87. The sheet's text has
/// 2.2-2.5 bar hot, 86-119 °C, which would ask for a larger share. A view factor's size: the rim barrel sees part of
/// the disc, the upright, calliper and air the rest.
const RIM_SHARE: f64 = 0.4;
/// A wet road's extra cooling of the tread over a dry one, per unit wetness, on both the road's conduction and the
/// air's convection (spray and the water film). Set to match the one measurement, a sidewall 6-7 K cooler in the wet at
/// 50 km/h (`ejsmont-2015-road-wetness-rolling-resistance`, Figs 14-16): a tread rolling at 80 km/h runs 6.7 K cooler.
const WET_COOLING: f64 = 0.8;
/// The tread rubber's loss tangent, tan δ, at its working temperature. A guess, no rally compound is measured: at
/// 60 °C, the rolling-resistance indicator, passenger treads have 0.06-0.15 for low resistance and 0.23-0.29
/// "moderate" (US 12,371,552 B2, 2025; US 5,239,009; US 8,071,668: 0.063-0.102); three road treads strained by 1-10 %
/// at 20 °C have 0.24-0.34 (`tolpekina-persson-2019-three-tread-compounds`, Fig. 6). A slick's tread has 0.28-0.30 from
/// 40 to 80 °C (`surrey-fina-2016-friction-of-racing-tyres`), which would add 8-12 % of heat.
const TREAD_TAN_DELTA: f64 = 0.25;

/// The share of a tread block's elastic energy the rubber keeps as heat over one load and release (the rest is given
/// back and, the block released at the patch's end, lost to sliding at the surface): one minus the rebound resilience,
/// `R = exp(-π tan δ)` (a lightly damped body's energy over a half cycle; the rebound test is the tread's other
/// rolling-resistance indicator): 0.54 at [`TREAD_TAN_DELTA`].
pub fn deformation_loss() -> f64 {
    1.0 - libm::exp(-std::f64::consts::PI * TREAD_TAN_DELTA)
}

/// The heat the tread keeps of the patch's slip power `slip` (W): [`deformation_loss`] of the tread blocks' elastic
/// cycle, `deformation` (W, [`elastic_power`]), never more than the slip power itself (energy: every watt the patch
/// takes is the slip power, the blocks' cycle a part of it; the rest is the surface's friction).
pub fn deformation_heat(deformation: f64, slip: f64) -> f64 {
    deformation_loss() * deformation.min(slip).max(0.0)
}

/// The tread blocks' elastic cycle, W: the energy the forces `fx`, `fy` (N) store in the blocks at the slip
/// stiffnesses `cx`, `cy` (N per unit slip) passed through the patch at the rolling speed `vr` (m/s), `vr (Fx²/Cx +
/// Fy²/Cy)`. In the brush's linear range it is the whole slip power (the brush's adhering bristles store `F²/C` per
/// unit length rolled and give it up at the patch's end: Pacejka, Tire and Vehicle Dynamics, ch. 3); at the limit the
/// blocks still go through a cycle of about 0.56 of it (parabolic pressure: peak shear μp at 3/4 of the mean),
/// while the slip power grows with the sliding.
pub fn elastic_power(fx: f64, fy: f64, cx: f64, cy: f64, vr: f64) -> f64 {
    let part = |f: f64, c: f64| if c > 0.0 { f * f / c } else { 0.0 };
    vr.abs() * (part(fx, cx) + part(fy, cy))
}

/// A type's thermal data (`data/tyres/*.json`): the compound's working window and how grip falls outside it.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Data {
    /// The compound's working tread temperature, °C: the grip is flat inside it (the maker's table).
    pub window_c: [f64; 2],
    /// The tread temperature the type's friction levels stand for, °C: the grip factor is 1 there, so a tyre at that
    /// temperature gives the catalogue's levels whole (the levels are not counted twice).
    pub reference_c: f64,
    /// Grip lost per kelvin below and above the window (cold: Sensors 22 (2022) 6380's passenger tyre, 0.7 to 1.05
    /// warming over 70 K; hot: West & Limebeer's race tyre, 0.15 to 0.3 %/K).
    pub cold_slope: f64,
    pub hot_slope: f64,
    /// The grip factor's floor.
    pub floor: f64,
    /// The tread's depth, m.
    pub depth: f64,
    /// The abrasion coefficient, m³ of tread rubber worn per J of frictional work in the patch: Archard's law as
    /// Schallamach and Grosch have it for rubber (Heinz & Grosch, Rubber Chem. Technol. 80 (2007) 580, eqs. 1-4, at
    /// exponent 1). The hard types' is set so a person's gravel drives in 4WD rally cars wear Hankook's WRC figure, 13
    /// to 14 % of the tread a stage; the soft ones' is 1.5 times that, a guess (`data/tyres/SOURCES.md` "Tyre wear").
    /// The surface's abrasivity is not in it: the world carries none. It holds up to the window's top; a hotter tread
    /// wears faster ([`HOT_WEAR`]).
    pub abrasion: f64,
}

/// The compound's grip at the tread temperature `temp_c` (°C): 1 in the window, falling linearly outside it to the floor.
fn raw_grip(d: &Data, temp_c: f64) -> f64 {
    let below = (d.window_c[0] - temp_c).max(0.0);
    let above = (temp_c - d.window_c[1]).max(0.0);
    (1.0 - d.cold_slope * below - d.hot_slope * above).max(d.floor)
}

/// The grip factor on the catalogue's levels at the tread temperature `temp_c` (°C): the compound's grip over its
/// grip at the reference temperature, so 1 where the levels were measured.
pub fn grip_factor(d: &Data, temp_c: f64) -> f64 {
    raw_grip(d, temp_c) / raw_grip(d, d.reference_c)
}

/// Physical sets the air charge at departure. The rig and historical replay comparisons
/// can hold pressure fixed or specify a charge at a measured temperature. All allow leaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inflation {
    /// The requested gauge pressure at the initial carcass temperature.
    FromStart { kpa: f64 },
    /// Hold the built pressure.
    Fixed,
    /// Calculate the starting pressure and hold it there.
    AtStart { kpa: f64, reference_c: f64 },
    /// Use the same starting pressure, then follow carcass temperature as a proxy for the gas.
    Carcass { kpa: f64, reference_c: f64 },
}

/// A wheel's thermal parameters: the type's data on the tyre's size.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub data: Data,
    pub inflation: Inflation,
    /// Conductance into the road (W/m²K) and effective conduction distance into the tread (m).
    pub road_conduction: f64,
    pub skin_path: f64,
    /// The temperature the tyre starts at, through, the air's and the road's, K.
    pub(crate) start: f64,
    air: f64,
    road: f64,
    /// The share of the tread's depth worn off at the start (0 new).
    worn: f64,
    /// Heat capacities, J/K.
    skin_capacity: f64,
    tread_capacity: f64,
    carcass_capacity: f64,
    /// The tread band's area (m²), its width and the outer diameter (m), the sidewalls' area (m²).
    tread_area: f64,
    tread_width: f64,
    diameter: f64,
    sidewall_area: f64,
}

impl Params {
    /// The thermal parameters of `data` on a tyre of outer `radius`, `rim_radius` (m) and `tread_width` (m).
    pub fn new(data: Data, radius: f64, rim_radius: f64, tread_width: f64) -> Params {
        let tread_area = std::f64::consts::TAU * radius * tread_width;
        let sidewall_area = 2.0 * std::f64::consts::PI * (radius * radius - rim_radius * rim_radius);
        let rubber = tread_area * data.depth * (1.0 - GROOVE_SHARE) * RUBBER_DENSITY;
        let carcass = (BAND_DENSITY * tread_area + SIDEWALL_DENSITY * sidewall_area - rubber).max(0.0);
        Params {
            data,
            inflation: Inflation::Fixed,
            road_conduction: ROAD_CONDUCTION,
            skin_path: data.depth / 2.0,
            start: data.reference_c + 273.15,
            air: AMBIENT,
            road: AMBIENT + ROAD_OVER_AIR,
            worn: 0.0,
            skin_capacity: rubber * TREAD_SPECIFIC_HEAT * SKIN / data.depth,
            tread_capacity: rubber * TREAD_SPECIFIC_HEAT * (1.0 - SKIN / data.depth),
            carcass_capacity: carcass * CARCASS_SPECIFIC_HEAT,
            tread_area,
            tread_width,
            diameter: 2.0 * radius,
            sidewall_area,
        }
    }
}

impl Params {
    /// The same tyre on a stage in air of `air_c` on a road of `road_c`, started at `start_c` (°C); a tyre never starts
    /// colder than the air.
    pub fn on_stage(self, start_c: f64, air_c: f64, road_c: f64) -> Params {
        Params { start: start_c.max(air_c) + 273.15, air: air_c + 273.15, road: road_c + 273.15, ..self }
    }

    /// The same tyre started with `share` of its tread worn off (0 new to 1: the stages since the last service).
    pub fn worn(self, share: f64) -> Params {
        Params { worn: share.clamp(0.0, 1.0), ..self }
    }

    /// The patch's area, m², for a contact half length `half_length` (m).
    pub fn patch_area(&self, half_length: f64) -> f64 {
        2.0 * half_length * self.tread_width
    }
}

/// The heat each path has moved through a wheel, J, and the time it ran, s (for a heat budget).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Budget {
    pub seconds: f64,
    /// In: the tread blocks' kept deformation heat ([`deformation_heat`]), the tyre's share of the surface's
    /// friction, and the rolling resistance's.
    pub deformation: f64,
    pub friction: f64,
    pub slip_long: f64,
    pub slip_lat: f64,
    pub rolling: f64,
    pub rim: f64,
    /// Out: the tread's convection, the road's conduction, the sidewalls' convection.
    pub air: f64,
    pub road: f64,
    pub sidewalls: f64,
}

/// One wheel's temperatures, K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tread {
    pub temps: Temperatures,
    pub carcass: f64,
    pub budget: Budget,
    /// The tread rubber worn off, m of depth (even over the band: the patch's work spread over the tread's area).
    pub worn: f64,
}

/// What a step reads (SI units).
#[derive(Clone, Copy, Debug)]
pub struct Input {
    pub dt: f64,
    /// The patch's slip power, longitudinal and lateral, the tread blocks' elastic cycle ([`elastic_power`]) and the
    /// rolling resistance's power, W.
    pub slip_long: f64,
    pub slip_lat: f64,
    pub deformation: f64,
    pub rolling_power: f64,
    /// The brake disc's radiation onto the rim, W.
    pub rim_power: f64,
    /// The share of the surface friction's return to the tyre (the rest is dissipated in or on the ground: the
    /// shear plane in a loose layer is in the soil, not at the rubber); 1 on a hard
    /// surface.
    pub surface_share: f64,
    /// The patch (m², 0 off the ground) and the road's wetness (0-1).
    pub contact_area: f64,
    pub wetness: f64,
    /// The speed over the road, m/s.
    pub speed: f64,
}

/// What a presentation reads of a wheel's tread: temperatures (°C) and the grip factor they give.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub budget: Budget,
    pub surface: f64,
    pub tread: f64,
    pub carcass: f64,
    pub grip: f64,
    /// The share of the tread's depth worn off, 0 new to 1 ([`Tread::worn_share`]).
    pub worn: f64,
    /// The middle of the compound's working window, °C (the HUD's cold and hot sides meet there).
    pub optimum: f64,
}

impl Tread {
    /// A tyre at a stage start, at one temperature through: the stage's ([`Params::on_stage`]), or with none given the
    /// one its type's levels stand for (`data.reference_c`, grip factor 1); new, or as worn as the stage starts it
    /// ([`Params::worn`]). The liaison's cooling is not modelled.
    pub fn start(p: &Params) -> Tread {
        let t = p.start;
        Tread {
            temps: Temperatures { surface: t, bulk: t },
            carcass: t,
            budget: Budget::default(),
            worn: p.worn * p.data.depth,
        }
    }

    /// The share of the tread's depth worn off, 0 new to 1.
    pub fn worn_share(&self, p: &Params) -> f64 {
        (self.worn / p.data.depth).clamp(0.0, 1.0)
    }

    /// The temperature the grip reads, °C: the tread's, not the skin's. The makers' windows are probe readings in the
    /// tread (Pirelli: "temperatures measured on the tread", inner, centre and outer, `pirelli-ra-asphalt-pdf`), and
    /// Farroni et al. 2020 tie the grip to the tread core; the skin's slide spikes would only pull the factor down.
    pub fn grip_temperature(&self) -> f64 {
        self.temps.bulk - 273.15
    }

    pub fn report(&self, p: &Params) -> Report {
        Report {
            budget: self.budget,
            surface: self.temps.surface - 273.15,
            tread: self.temps.bulk - 273.15,
            carcass: self.carcass - 273.15,
            grip: grip_factor(&p.data, self.grip_temperature()),
            worn: self.worn_share(p),
            optimum: 0.5 * (p.data.window_c[0] + p.data.window_c[1]),
        }
    }

    /// The temperatures after one step.
    pub fn step(&self, p: &Params, x: &Input) -> Tread {
        let (s, b, c) = (self.temps.surface, self.temps.bulk, self.carcass);
        let wet = 1.0 + WET_COOLING * x.wetness;
        let conduction = RUBBER_CONDUCTIVITY * p.tread_area;
        let into_tread = conduction / p.skin_path * (s - b);
        let to_carcass = TREAD_CARCASS_CONDUCTION * p.tread_area * (b - c);
        let h = convection(x.speed, p.diameter, p.tread_width) * wet;
        let to_air = h * (p.tread_area - x.contact_area) * (s - p.air);
        let to_road = p.road_conduction * wet * ROAD_SHARE * x.contact_area * (s - p.road);
        let sidewalls = h * p.sidewall_area * (c - p.air);
        let tread_share = p.tread_capacity / (p.tread_capacity + p.carcass_capacity);
        let rim = RIM_SHARE * x.rim_power;
        let slip = x.slip_long + x.slip_lat;
        let kept = deformation_heat(x.deformation, slip);
        let friction = TYRE_SHARE * x.surface_share * (slip - kept);
        let surface = s + (friction - into_tread - to_air - to_road) * x.dt / p.skin_capacity;
        let bulk = b + (kept + x.rolling_power * tread_share + into_tread - to_carcass) * x.dt / p.tread_capacity;
        let carcass =
            c + (x.rolling_power * (1.0 - tread_share) + rim + to_carcass - sidewalls) * x.dt / p.carcass_capacity;
        let b = Budget {
            seconds: self.budget.seconds + x.dt,
            deformation: self.budget.deformation + kept * x.dt,
            friction: self.budget.friction + friction * x.dt,
            slip_long: self.budget.slip_long + x.slip_long * x.dt,
            slip_lat: self.budget.slip_lat + x.slip_lat * x.dt,
            rolling: self.budget.rolling + x.rolling_power * x.dt,
            rim: self.budget.rim + rim * x.dt,
            air: self.budget.air + to_air * x.dt,
            road: self.budget.road + to_road * x.dt,
            sidewalls: self.budget.sidewalls + sidewalls * x.dt,
        };
        // Abrasion: the volume worn is the compound's coefficient times the frictional work of the patch (all the slip
        // power, the brush's whole dissipation), less in the wet, more on a tread over its window, spread over the band.
        let over = (self.grip_temperature() - p.data.window_c[1]).max(0.0);
        let abrasion = p.data.abrasion * (1.0 - WET_WEAR_RELIEF * x.wetness.clamp(0.0, 1.0)) * (1.0 + HOT_WEAR * over);
        let worn = (self.worn + abrasion * slip * x.dt / p.tread_area).min(p.data.depth);
        Tread { temps: Temperatures { surface, bulk }, carcass, budget: b, worn }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEDIUM: Data = Data {
        window_c: [50.0, 90.0],
        reference_c: 75.0,
        cold_slope: 0.005,
        hot_slope: 0.003,
        floor: 0.6,
        depth: 0.008,
        abrasion: 0.6e-10,
    };

    fn params() -> Params {
        Params::new(MEDIUM, 0.3226, 0.2286, 0.2)
    }

    fn input(power: f64, speed: f64) -> Input {
        Input {
            dt: 1.0 / 144.0,
            slip_long: 0.0,
            slip_lat: power,
            deformation: 0.0,
            rolling_power: 0.0,
            rim_power: 0.0,
            surface_share: 1.0,
            contact_area: 0.028,
            wetness: 0.0,
            speed,
        }
    }

    fn run(mut t: Tread, p: &Params, x: &Input, secs: f64) -> Tread {
        for _ in 0..(secs / x.dt) as usize {
            t = t.step(p, x);
        }
        t
    }

    /// A tyre 10 K over the air, through (the heat flows' tests are of a cold tyre).
    fn cold() -> Tread {
        Tread::start(&params().on_stage(30.0, 20.0, 30.0))
    }

    #[test]
    fn the_grip_is_the_whole_inside_the_window_and_falls_outside_to_the_floor() {
        let g = |c| grip_factor(&MEDIUM, c);
        assert_eq!((g(50.0), g(70.0), g(90.0)), (1.0, 1.0, 1.0));
        assert!((g(20.0) - 0.85).abs() < 1e-12 && (g(110.0) - 0.94).abs() < 1e-12);
        assert_eq!((g(-40.0), g(300.0)), (0.6, 0.6));
    }

    #[test]
    fn the_factor_is_one_at_the_reference_whatever_the_window() {
        // Levels measured above the window's top (the reference outside it) read 1 there, and more inside the window.
        let d = Data { reference_c: 110.0, ..MEDIUM };
        assert!((grip_factor(&d, 110.0) - 1.0).abs() < 1e-12);
        assert!((grip_factor(&d, 70.0) - 1.0 / 0.94).abs() < 1e-12);
    }

    #[test]
    fn without_heat_everything_goes_to_the_air() {
        let p = params();
        let hot = Tread {
            temps: Temperatures { surface: 360.0, bulk: 350.0 },
            carcass: 345.0,
            budget: Budget::default(),
            worn: 0.0,
        };
        let x = Input { contact_area: 0.0, ..input(0.0, 20.0) };
        for (p, air) in [(p, AMBIENT), (p.on_stage(35.0, -5.0, 5.0), 268.15)] {
            let t = run(hot, &p, &x, 7200.0);
            assert!((t.temps.surface - air).abs() < 1.0 && (t.carcass - air).abs() < 1.0, "{t:?}");
        }
    }

    #[test]
    fn the_energy_balances() {
        // Over a step the stored heat equals what came in less what left to the air and the road.
        let p = params();
        let x = Input { rolling_power: 900.0, rim_power: 400.0, deformation: 4000.0, ..input(9000.0, 20.0) };
        let t = Tread {
            temps: Temperatures { surface: 340.0, bulk: 330.0 },
            carcass: 320.0,
            budget: Budget::default(),
            worn: 0.0,
        };
        for p in [p, Params { road_conduction: 1400.0, skin_path: 0.0008, ..p }] {
            let n = t.step(&p, &x);
            let stored = (n.temps.surface - t.temps.surface) * p.skin_capacity
                + (n.temps.bulk - t.temps.bulk) * p.tread_capacity
                + (n.carcass - t.carcass) * p.carcass_capacity;
            let h = convection(x.speed, p.diameter, p.tread_width);
            let out = h * (p.tread_area - x.contact_area) * (t.temps.surface - AMBIENT)
                + p.road_conduction * ROAD_SHARE * x.contact_area * (t.temps.surface - AMBIENT - ROAD_OVER_AIR)
                + h * p.sidewall_area * (t.carcass - AMBIENT);
            let slip = x.slip_long + x.slip_lat;
            let kept = deformation_heat(x.deformation, slip);
            let net = (kept + TYRE_SHARE * x.surface_share * (slip - kept) + x.rolling_power + RIM_SHARE * x.rim_power
                - out)
                * x.dt;
            assert!((stored - net).abs() < 1e-9 * net.abs().max(1.0), "{stored} {net}");
        }
    }

    #[test]
    fn a_slide_heats_the_skin_in_seconds_and_the_tread_in_tens_of_seconds() {
        let p = params();
        let start = cold();
        let slide = run(start, &p, &input(40_000.0, 20.0), 1.0);
        assert!(slide.temps.surface - start.temps.surface > 25.0, "{slide:?}");
        assert!(slide.temps.bulk - start.temps.bulk < 3.0, "{slide:?}");
        let long = run(start, &p, &input(6_000.0, 20.0), 60.0);
        assert!(long.temps.bulk - start.temps.bulk > 1.0, "{long:?}");
    }

    #[test]
    fn the_tread_keeps_its_share_of_the_blocks_cycle_and_never_more_than_the_slip_power() {
        assert!((deformation_loss() - 0.544).abs() < 0.001, "{}", deformation_loss());
        // The brush's linear range: the cycle is the whole slip power (F = C s, power F s V = V F²/C).
        let (c, s, v) = (90_000.0, 0.02, 25.0);
        let f = c * s;
        let cycle = elastic_power(0.0, f, c, c, v);
        assert!((cycle - f * s * v).abs() < 1e-9 * cycle, "{cycle}");
        assert!((deformation_heat(cycle, f * s * v) - deformation_loss() * cycle).abs() < 1e-9);
        // A slide whose slip power is below the blocks' cycle (an estimate there) keeps at most its share of it.
        assert!((deformation_heat(5000.0, 2000.0) - deformation_loss() * 2000.0).abs() < 1e-9);
        assert_eq!(deformation_heat(5000.0, 0.0), 0.0);
    }

    #[test]
    fn the_same_slip_power_heats_the_tread_more_through_the_blocks_than_through_the_skin() {
        // 2 kW of slip power at 25 m/s for a minute: as surface friction only, and as the blocks' cycle (linear range).
        let p = params();
        let surface = Input { slip_lat: 2000.0, ..input(0.0, 25.0) };
        let blocks = Input { deformation: 2000.0, ..surface };
        let (a, b) = (run(cold(), &p, &surface, 60.0), run(cold(), &p, &blocks, 60.0));
        assert!(b.temps.bulk - a.temps.bulk > 1.5, "{a:?} {b:?}");
        assert!(b.temps.surface < a.temps.surface, "{a:?} {b:?}");
    }

    #[test]
    fn rolling_alone_heats_the_carcass_enough_to_raise_pressure_without_overheating() {
        // TNO 2015 R10955 Appendix F, 205/55 R16. Equal loading, weather, tread width and
        // rolling resistance are estimates. Allow for them in a broad check of the heat balance.
        let p = Params::new(MEDIUM, 0.31595, 0.2032, 0.175).on_stage(20.0, 20.0, 30.0);
        let speed = 117.0 / 3.6;
        let load = 1443.0 * 9.81 / 4.0;
        let x = Input { rolling_power: 0.0084 * load * speed, contact_area: load / 210_000.0, ..input(0.0, speed) };
        let t = run(Tread::start(&p), &p, &x, 25.0 * 60.0);
        let kpa = crate::pressure::at_temperature(210.0, p.start, t.carcass);
        assert!((1.06..1.12).contains(&(kpa / 210.0)), "{kpa} kPa");
    }

    #[test]
    fn a_wet_road_runs_the_rolling_tread_cooler_by_the_fitted_margin() {
        // 80 km/h on a dry and a wet road, the rolling resistance's 0.012 of a 4 kN load heating it (Ejsmont: 6-7 K).
        let p = params();
        let dry = Input { rolling_power: 0.012 * 4000.0 * 22.2, ..input(0.0, 22.2) };
        let wet = Input { wetness: 1.0, ..dry };
        let (d, w) = (run(cold(), &p, &dry, 1800.0), run(cold(), &p, &wet, 1800.0));
        let cooler = d.temps.bulk - w.temps.bulk;
        assert!((6.0..7.5).contains(&cooler), "{cooler} {d:?} {w:?}");
    }

    #[test]
    fn a_wet_road_cools_the_preheated_tyre_by_the_fitted_margin_at_equilibrium() {
        // The catalogue tarmac size (0.645 m across, 0.235 m
        // wide, half-length 60 mm), from the preheated start (75 °C), 80 km/h free rolling.
        // Wait for equilibrium so the preheated tyre's initial cooling does not dominate.
        let p = Params::new(MEDIUM, 0.3226, 0.2286, 0.235);
        let contact = p.patch_area(0.06);
        let dry = Input { rolling_power: 0.012 * 4000.0 * 22.2, contact_area: contact, ..input(0.0, 22.2) };
        let wet = Input { wetness: 1.0, ..dry };
        let start = Tread::start(&p);
        let (d, w) = (run(start, &p, &dry, 1800.0), run(start, &p, &wet, 1800.0));
        let cooler = d.temps.bulk - w.temps.bulk;
        assert!((5.0..8.0).contains(&cooler), "{cooler} {d:?} {w:?}");
    }

    #[test]
    fn the_soil_takes_the_surface_friction_where_the_patch_slides_in_it() {
        // On a loose surface the failure plane is in the soil: the surface friction's return to the tyre falls to
        // the rubber share (0 on a full loose layer), while the blocks' kept deformation heat stays (the force
        // still passes through the blocks). Energy still balances, with the soil's share simply not entering.
        let p = params();
        let base = Input { deformation: 4000.0, ..input(9000.0, 20.0) };
        let soil = Input { surface_share: 0.0, ..base };
        let t = Tread {
            temps: Temperatures { surface: 340.0, bulk: 330.0 },
            carcass: 320.0,
            budget: Budget::default(),
            worn: 0.0,
        };
        let n = t.step(&p, &soil);
        assert_eq!(n.budget.friction, 0.0);
        assert!(n.budget.deformation > 0.0);
        let kept = deformation_heat(base.deformation, 9000.0);
        assert!((n.budget.deformation - kept * base.dt).abs() < 1e-9);
        // Half the return: half the surface heat of the whole-return step, the bulk's kept heat unchanged.
        let half = t.step(&p, &Input { surface_share: 0.5, ..base });
        let whole = t.step(&p, &base);
        assert!((half.budget.friction * 2.0 - whole.budget.friction).abs() < 1e-9);
        assert_eq!(half.budget.deformation, whole.budget.deformation);
    }

    #[test]
    fn wear_is_the_abrasion_times_the_frictional_work_and_nil_when_rolling_freely() {
        let p = params();
        let free = run(cold(), &p, &input(0.0, 20.0), 10.0);
        assert_eq!((free.worn, free.report(&p).worn), (0.0, 0.0));
        // A slide of 5 kW for 10 s, and twice that power: the volume worn is the work's, spread over the tread band.
        let slide = run(cold(), &p, &input(5_000.0, 20.0), 10.0);
        let twice = run(cold(), &p, &input(10_000.0, 20.0), 10.0);
        let work = 5_000.0 * 10.0;
        assert!((slide.worn - MEDIUM.abrasion * work / p.tread_area).abs() < 1e-6 * slide.worn, "{}", slide.worn);
        assert!((twice.worn / slide.worn - 2.0).abs() < 1e-6, "{} {}", twice.worn, slide.worn);
        assert!(slide.worn > 0.0 && slide.report(&p).worn == slide.worn / MEDIUM.depth);
        // The slip power of either axis counts, and the tread cannot wear past its depth.
        let along = Input { slip_long: 5_000.0, slip_lat: 0.0, ..input(0.0, 20.0) };
        assert!((run(cold(), &p, &along, 10.0).worn / slide.worn - 1.0).abs() < 1e-6);
        // Less in the wet; and a tyre started worn wears on from there.
        let wet = run(cold(), &p, &Input { wetness: 1.0, ..along }, 10.0);
        assert!((wet.worn / slide.worn - 0.7).abs() < 1e-6, "{} {}", wet.worn, slide.worn);
        let kept = run(Tread::start(&p.worn(0.25)), &p, &along, 10.0);
        assert!((kept.worn - slide.worn - 0.25 * MEDIUM.depth).abs() < 1e-9, "{} {}", kept.worn, slide.worn);
        let gone = Tread { worn: MEDIUM.depth, ..cold() }.step(&p, &input(1e9, 20.0));
        assert_eq!(gone.report(&p).worn, 1.0);
    }

    #[test]
    fn a_tread_over_its_window_wears_faster_and_one_inside_it_as_a_cold_one() {
        let p = params();
        let worn = |c: f64| {
            let k = c + 273.15;
            let t = Tread { temps: Temperatures { surface: k, bulk: k }, ..cold() };
            t.step(&p, &input(5_000.0, 20.0)).worn
        };
        assert_eq!(worn(20.0), worn(90.0));
        assert!((worn(100.0) / worn(90.0) - 1.2).abs() < 1e-9, "{}", worn(100.0) / worn(90.0));
    }
}

//! A car's wheels from its pack's files and NGP's tyre presets, and the brush compound calibrated from them.
//!
//! The game builds a [`Wheel`] from the running car's tyre definitions ([`crate::Wheel::new`] on the setup the
//! boot held). A run without the NGP car (our physical car taking its tyres from the caller) needs the same
//! wheel without a boot: the preset tables of the tyre kind (`rbr_formats::ngp::Tables`, read at run time
//! from the installed NGP 7.4.778 DLL, never committed and never put in the car spec), the pack wheel's own
//! geometry and performance from its files, and the per-car scaling NGP's car init applies to a tyre
//! (`ngp::layout::car_init::tyre`: the load axis and stiffness tables by the car's mass ratio, the stiffness
//! tables by the reference friction squared, the temperature axis from the DLL's rows). [`wheel_from_tables`]
//! replicates that scaling on plain values; the caller reads the pack values from the pack's files at run time
//! (the surface file's per-wheel Tyre block and the common file's `InverseMass`).

use crate::fit;
use crate::tuning::Tuning;
use crate::Wheel;
use rbr_formats::ngp::Tables;
use rerbr_tyre_model::wheel::{BrushCompound, Vertical};

/// One pack wheel's stated tyre values, read from the pack's files by the caller (0 where the pack states
/// none, in which case the preset's value stands). `reference_friction` is the Tyre block's
/// `Performance_NGP`; `inverse_mass` is the common file's `CAR_ROOT InverseMass` (the car's, not the
/// wheel's), which the per-car ratio is taken from.
#[derive(Clone, Copy, Debug, Default)]
pub struct PackWheel {
    pub carcass_radius: f32,
    pub tread_depth: f32,
    pub tread_width: f32,
    pub carcass_width: f32,
    pub sidewall_height: f32,
    pub carcass_thickness: f32,
    pub tread_coverage: f32,
    pub pressure_ratio: f32,
    pub carcass_stiffness_lateral: f32,
    pub carcass_stiffness_torsional: f32,
    pub vertical_stiffness: f32,
    pub reference_friction: f32,
    pub inverse_mass: f32,
}

/// The car's factor (`car_init::ratio`): 0.000714 over the car's `InverseMass`, 1 without one.
fn ratio(inverse_mass: f32) -> f32 {
    if inverse_mass > 0.0 {
        (f64::from(0.000_714_f32) / f64::from(inverse_mass)) as f32
    } else {
        1.0
    }
}

/// One wheel's [`Wheel`] at `tyre` (the caller's address for it), of tyre kind `kind` (0 tarmac dry, 1 damp,
/// 2 wet, 3 gravel dry, 4 damp gravel, 5 snow dry... by NGP's kinds, the race's tyre choice), from the DLL's
/// preset tables scaled as NGP's car init scales them and the pack wheel `pack`'s stated values overlaid.
pub fn wheel_from_tables(tables: &Tables, kind: u32, tyre: u32, pack: &PackWheel) -> Wheel {
    let preset = &tables.tyres[(kind as usize).min(6)];
    // The preset's definition words at their definition offsets (0x56c is the wheel definition's tyre block).
    let word = |off: u32| -> f32 {
        preset.definition.iter().find(|&&(at, _)| at == 0x56c + off).map(|&(_, w)| f32::from_bits(w)).unwrap_or(0.0)
    };
    let table = |off: u32, n: usize| -> Vec<f32> { (0..n).map(|k| word(off + 4 * k as u32)).collect() };
    let wheel_at = |at: u32| -> f32 {
        preset.wheel.iter().find(|&&(a, _)| a == at).map(|&(_, w)| f32::from_bits(w)).unwrap_or(0.0)
    };
    let r = ratio(pack.inverse_mass);
    let reference_friction = if pack.reference_friction > 0.0 { pack.reference_friction } else { 1.0 };
    let (load_axis0, pressure_axis) = rbr_physics::tyre::layout::def_axes();
    // The load axis and the stiffness tables scale by the car's ratio, the stiffness tables again by the
    // reference friction squared (the init's two passes, in its order).
    let scaled = |values: Vec<f32>| -> Vec<f32> {
        let by_ref = reference_friction * reference_friction;
        values.into_iter().map(|v| v * r * by_ref).collect()
    };
    let temperatures = tables.temperatures[usize::from(kind > 2)];
    let offset = tables.temperature_offsets[(kind as usize).min(6)];
    let temperature_axis: Vec<f32> = temperatures.iter().map(|t| t + offset).collect();
    // Geometry and scalars: the pack's where it states one (the init's copies onto the definition), else the preset's.
    let pick = |stated: f32, at: u32| if stated > 0.0 { stated } else { word(at) };
    let carcass = |stated: f32, at: u32| if stated > 0.0 { stated } else { word(at) * r };
    // The wheel state's vertical stiffness and tread elasticity (the preset's wheel words by the ratio), with
    // the pack's vertical stiffness over them as the init takes it (the elasticity follows the ratio).
    let mut vertical_stiffness = wheel_at(0x700) * r;
    let mut tread_elasticity = wheel_at(0x704) * r;
    if pack.vertical_stiffness > 0.0 {
        if vertical_stiffness != 0.0 {
            tread_elasticity *= pack.vertical_stiffness / vertical_stiffness;
        }
        vertical_stiffness = pack.vertical_stiffness;
    }
    let tread_coverage = if pack.tread_coverage > 0.0 {
        pack.tread_coverage
    } else if wheel_at(0x708) != 0.0 {
        wheel_at(0x708)
    } else {
        word(0xbc)
    };
    Wheel {
        tyre,
        reference_friction,
        load_axis: load_axis0.iter().map(|v| v * r).collect(),
        cornering_friction: table(0x244, 8),
        traction_friction: table(0x264, 8),
        cornering_peak_slip: table(0x284, 8),
        traction_peak_slip: table(0x2a4, 8),
        cornering_stiffness: scaled(table(0x204, 8)),
        traction_stiffness: scaled(table(0x224, 8)),
        temperature_axis,
        rubber_friction: table(0x1a4, 8),
        pressure_axis: pressure_axis.to_vec(),
        stiffness_factor: table(0x144, 4),
        class_friction: std::array::from_fn(|k| word(0x2c4 + 4 * k as u32)),
        class_wet_slope: std::array::from_fn(|k| word(0x2e0 + 4 * k as u32)),
        design_wetness: word(0x2dc),
        carcass_stiffness_lateral: carcass(pack.carcass_stiffness_lateral, 0x4c),
        carcass_stiffness_torsional: carcass(pack.carcass_stiffness_torsional, 0x5c),
        carcass_radius: pick(pack.carcass_radius, 0x7c),
        tread_depth: pick(pack.tread_depth, 0x8c),
        tread_width: pick(pack.tread_width, 0xac),
        carcass_width: pick(pack.carcass_width, 0xcc),
        sidewall_height: pick(pack.sidewall_height, 0xec),
        carcass_thickness: pick(pack.carcass_thickness, 0x9c),
        tread_coverage,
        pressure_ratio: pick(pack.pressure_ratio, 0x2c),
        vertical_stiffness,
        tread_elasticity,
    }
}

/// The vertical behaviour of a wheel, for the brush compound: the wheel's stated
/// vertical stiffness and tread elasticity where it has them, else the plain spring guess of the default
/// compound; the inflation pressure the setup's default (2 bar) where no pressure is modelled.
pub(crate) fn vertical_of(w: &Wheel) -> Vertical {
    Vertical {
        stiffness: if w.vertical_stiffness > 0.0 { f64::from(w.vertical_stiffness) } else { 500_000.0 },
        tread_elasticity: f64::from(w.tread_elasticity),
        pressure_ratio: if w.pressure_ratio > 0.0 { f64::from(w.pressure_ratio) } else { 0.7 },
        air_pressure: 200_000.0,
        carcass_width: f64::from(w.carcass_width),
        thickness: f64::from(w.carcass_thickness),
        tread_depth: f64::from(w.tread_depth),
        coverage: if w.tread_coverage > 0.0 { f64::from(w.tread_coverage) } else { 1.0 },
    }
}

/// The brush compound calibrated from `w`'s tables ([`fit::calibration`], the `ngp-brush` profile's), with
/// the wheel's carcass lateral stiffness, its vertical behaviour, and its per-class friction (the default
/// compound's roles where the wheel states none). Rolling resistance stays the default compound's
/// published figures per material class ([`rerbr_tyre_model::wheel::ROLLING_RESISTANCE`]): NGP's tyre tables state none (its
/// `RollingResistance` is the surface material's, a wheel torque applied in NGP's step outside the patch
/// forces, which the experimental hook keeps there), and no per-wheel value is read here.
pub fn brush_compound(w: &Wheel, tuning: &Tuning) -> Result<BrushCompound, String> {
    let calibration = fit::calibration(w, tuning)?;
    let class_friction =
        if w.class_friction.iter().all(|&v| v == 0.0) { [1.0; 6] } else { w.class_friction.map(f64::from) };
    Ok(BrushCompound {
        calibration,
        carcass_y: if w.carcass_stiffness_lateral > 0.0 {
            f64::from(w.carcass_stiffness_lateral)
        } else {
            rerbr_tyre_model::wheel::default_compound().carcass_y
        },
        half_length: 0.07,
        half_length_width: 0.20,
        rolling_resistance: rerbr_tyre_model::wheel::default_compound().rolling_resistance,
        rolling_speed: rerbr_tyre_model::wheel::default_compound().rolling_speed,
        vertical: vertical_of(w),
        class_friction,
        class_wet_slope: w.class_wet_slope.map(f64::from),
        design_wetness: f64::from(w.design_wetness),
        camber_mu: [0.0; 2],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_formats::ngp::Tyre;

    fn tables() -> Tables {
        // One preset word per kind at a few offsets, enough to see the scaling and the pack overlay.
        let definition = vec![
            (0x56c + 0x4c, 410_000f32.to_bits()),
            (0x56c + 0x7c, 0.305f32.to_bits()),
            (0x56c + 0x8c, 0.010f32.to_bits()),
            (0x56c + 0x204, 60_000f32.to_bits()),
            (0x56c + 0x244, 1.09f32.to_bits()),
            (0x56c + 0x2c4, 0.9f32.to_bits()),
            (0x56c + 0x2dc, 0.0f32.to_bits()),
        ];
        let wheel = vec![(0x700, 250_000f32.to_bits()), (0x704, 1_000_000f32.to_bits()), (0x708, 0.83f32.to_bits())];
        Tables {
            stage: [vec![], vec![]],
            tyres: std::array::from_fn(|_| Tyre { definition: definition.clone(), wheel: wheel.clone() }),
            keys: vec![],
            removed: vec![],
            engine_defaults: vec![],
            probe_defaults: [0.0; 3],
            temperatures: [[300.0; 8], [305.0; 8]],
            tyre_ambient: [293.0; 7],
            temperature_offsets: [0.0; 7],
            road_surfaces: vec![],
            rdata: rbr_formats::pe::Section { name: String::new(), address: 0, bytes: vec![] },
        }
    }

    #[test]
    fn a_pack_wheel_takes_the_preset_scaled_and_its_geometry_overlaid() {
        let pack = PackWheel { carcass_radius: 0.260, inverse_mass: 0.000_699, ..PackWheel::default() };
        let w = wheel_from_tables(&tables(), 0, 7, &pack);
        let r = (f64::from(0.000_714_f32) / f64::from(0.000_699f32)) as f32;
        assert_eq!(w.tyre, 7);
        assert_eq!(w.carcass_radius, 0.260, "the pack's geometry over the preset's");
        assert_eq!(w.tread_depth, 0.010, "the preset's where the pack states none");
        assert_eq!(w.load_axis[1], 2000.0 * r);
        assert_eq!(w.cornering_stiffness[0], 60_000.0 * r);
        assert_eq!(w.cornering_friction[0], 1.09);
        assert_eq!(w.carcass_stiffness_lateral, 410_000.0 * r);
        assert_eq!(w.vertical_stiffness, 250_000.0 * r);
        assert_eq!(w.tread_elasticity, 1_000_000.0 * r);
        assert_eq!(w.tread_coverage, 0.83);
        assert_eq!(w.temperature_axis[0], 300.0);
        assert_eq!(w.reference_friction, 1.0);
        // With a reference friction and a pack vertical stiffness, the init's second scaling and follow-on.
        let pack = PackWheel { reference_friction: 0.9, vertical_stiffness: 300_000.0, ..pack };
        let w = wheel_from_tables(&tables(), 0, 7, &pack);
        assert_eq!(w.cornering_stiffness[0], 60_000.0 * r * (0.9f32 * 0.9));
        assert_eq!(w.vertical_stiffness, 300_000.0);
        assert!((w.tread_elasticity / (1_000_000.0 * r) - 300_000.0 / (250_000.0 * r)).abs() < 1e-6);
    }
}

//! Physical's setup choices for imported packs. The pack, its export and player setups keep their own values.

use rbr_car_spec::car::{Car, Setup};
use rbr_car_spec::parts::DiffKind;
use rbr_car_spec::Layout;

const REAR_POWER: &str = "driveline.diffs.rear.lock_power";

// Pack, tested gravel power lock, Physical power lock. Five-point steps on the nine AWD cars that
// spun only in Physical (notes/physical-car-validation.md, AWD gravel steering ramp).
const GRAVEL: &[(&str, f64, f64)] = &[
    ("Audi_quattro_A1_GrpB_ngp6", 0.60, 0.45),
    ("Audi_quattro_A2_GrpB_ngp6", 0.60, 0.45),
    ("Citroen_Xsara_WRC_2006_ngp6", 0.50, 0.30),
    ("Ford_Fiesta_Rally3_Evo_ngp7", 0.50, 0.35),
    ("Mitsubishi_Lancer_Evo_X_R4_V1.2_ngp6", 0.60, 0.35),
    ("Renault_Clio_Rally3_ngp7", 0.50, 0.40),
    ("Subaru_Impreza_GC8_555_GrpA_ngp6", 0.50, 0.35),
    ("Subaru_Impreza_N15_R4_ngp6", 0.60, 0.35),
    ("Toyota_Celica_2000GT-FOUR_RC_ST185_GrpA_ngp6", 0.50, 0.40),
];

/// An alternative default for a freshly imported pack only. A changed diff, default or adjustment
/// range can mean a different pack revision. Leave it alone until that revision has been tested.
pub fn pack_default(car: &Car, surface: &str) -> Option<Setup> {
    if surface != "gravel" {
        return None;
    }
    let name = car.name.to_ascii_lowercase();
    let name = name.strip_suffix(".zip").unwrap_or(&name);
    let &(_, stock, tuned) = GRAVEL.iter().find(|(pack, ..)| pack.eq_ignore_ascii_case(name))?;
    let mut setup = car.setups.get("default-gravel")?.clone();
    let resolved = car.resolve(car.variant_for(surface), Some("default-gravel")).ok()?;
    let rear = &resolved.driveline.diffs.rear;
    let range = resolved.setup.get(REAR_POWER)?;
    if resolved.driveline.layout != Some(Layout::Awd)
        || rear.kind != Some(DiffKind::TorqueBiasing)
        || rear.lock_power? as f32 != stock as f32
        || !(range.min?..=range.max?).contains(&tuned)
    {
        return None;
    }
    setup.patch.insert(REAR_POWER.into(), tuned.into());
    Some(setup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_car_spec::parts::SetupParam;

    fn example() -> Car {
        let mut car = Car::new(GRAVEL[0].0);
        car.driveline.layout = Some(Layout::Awd);
        car.driveline.diffs.rear.kind = Some(DiffKind::TorqueBiasing);
        car.driveline.diffs.rear.lock_power = Some(0.50);
        car.setup.insert(REAR_POWER.into(), SetupParam { min: Some(0.0), max: Some(0.75), ..Default::default() });
        let mut setup = Setup::default();
        setup.patch.insert(REAR_POWER.into(), 0.60.into());
        car.setups.insert("default-gravel".into(), setup);
        car
    }

    #[test]
    fn only_a_matching_gravel_pack_gets_the_alternative() {
        let mut car = example();
        assert_eq!(pack_default(&car, "gravel").unwrap().patch[REAR_POWER], 0.45);
        assert!(pack_default(&car, "snow").is_none());
        assert!(pack_default(&car, "tarmac").is_none());
        car.name = "unknown".into();
        assert!(pack_default(&car, "gravel").is_none());
        car.name = format!("{}.ZIP", GRAVEL[0].0.to_uppercase());
        assert_eq!(pack_default(&car, "gravel").unwrap().patch[REAR_POWER], 0.45);
        car.driveline.layout = Some(Layout::Rwd);
        assert!(pack_default(&car, "gravel").is_none());
        car.driveline.layout = Some(Layout::Awd);
        car.driveline.diffs.rear.kind = Some(DiffKind::Mapped);
        assert!(pack_default(&car, "gravel").is_none());
        let mut car = example();
        car.setup.get_mut(REAR_POWER).unwrap().min = Some(0.50);
        assert!(pack_default(&car, "gravel").is_none());
        let mut car = example();
        car.setups.get_mut("default-gravel").unwrap().patch.insert(REAR_POWER.into(), 0.55.into());
        assert!(pack_default(&car, "gravel").is_none());
    }
}

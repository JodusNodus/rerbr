//! Physical's setup choices for imported packs. The pack, its export and player setups keep their own values.

use rbr_car_spec::car::{Car, Setup};
use rbr_car_spec::parts::DiffKind;
use rbr_car_spec::Layout;

const REAR_POWER: &str = "driveline.diffs.rear.lock_power";

// Physics files, tested gravel power lock, Physical power lock. Five-point steps on the nine AWD
// cars that spun only in Physical (notes/physical-car-validation.md, AWD gravel steering ramp).
const GRAVEL: &[(u64, f64, f64)] = &[
    (0x246c_e4a3_9e42_f408, 0.60, 0.35), // Audi quattro A1 GrpB
    (0xab69_8944_97f2_6ee0, 0.60, 0.35), // Audi quattro A2 GrpB
    (0x3a63_8722_4f4a_410e, 0.50, 0.30), // Citroen Xsara WRC 2006
    (0xce08_3e63_5570_de2b, 0.50, 0.35), // Ford Fiesta Rally3 Evo
    (0xa7f0_db35_7e82_111e, 0.60, 0.35), // Mitsubishi Lancer Evo X R4 (V1.2)
    (0xd749_0987_2818_3e10, 0.50, 0.40), // Renault Clio Rally3
    (0x75ab_b286_8a15_02ed, 0.50, 0.35), // Subaru Impreza GC8 555 GrpA
    (0xd7ca_4fa3_7b45_0b15, 0.60, 0.35), // Subaru Impreza N15 R4
    (0xddc8_e89a_717e_b69c, 0.50, 0.40), // Toyota Celica 2000GT-FOUR RC (ST185) GrpA
];

/// FNV-1a over the common, surface, range and default setup files in the importer’s export
/// format. Include paths and lengths to delimit files. Packaging, model and readme are irrelevant.
fn physics_id(files: &[crate::PackFile]) -> u64 {
    let mut scripts: Vec<_> = files
        .iter()
        .filter(|f| crate::slots::file_role(&f.name).is_some())
        .map(|f| (f.name.to_ascii_lowercase(), &f.bytes))
        .collect();
    scripts.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for (name, data) in scripts {
        for byte in name.bytes().chain([0]).chain((data.len() as u64).to_le_bytes()).chain(data.iter().copied()) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    hash
}

/// An alternative default for a freshly imported pack only. A changed diff, default or adjustment
/// range can mean a different pack revision. Leave it alone until that revision has been tested.
pub fn pack_default(car: &Car, surface: &str) -> Option<Setup> {
    if surface != "gravel" || car.driveline.layout != Some(Layout::Awd) {
        return None;
    }
    // Export normalizes the mapped numbers. Generate the table from that same representation
    // before applying any setup edits. Engine metadata and folder names do not participate.
    let id = physics_id(&crate::export(car).ok()?);
    let &(_, stock, tuned) = GRAVEL.iter().find(|(key, ..)| *key == id)?;
    adjusted(car, stock, tuned)
}

fn adjusted(car: &Car, stock: f64, tuned: f64) -> Option<Setup> {
    let mut setup = car.setups.get("default-gravel")?.clone();
    let resolved = car.resolve(car.variant_for("gravel"), Some("default-gravel")).ok()?;
    let rear = &resolved.driveline.diffs.rear;
    let range = resolved.setup.get(REAR_POWER)?;
    if rear.kind != Some(DiffKind::TorqueBiasing)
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

    #[test]
    fn only_the_physics_scripts_and_their_roles_identify_a_pack() {
        let file = |name: &str, data: &[u8]| crate::PackFile { name: name.into(), bytes: data.to_vec() };
        let mut files = vec![file("common.lsp", b"one"), file("setups/d_gravel.lsp", b"two")];
        let id = physics_id(&files);
        files[0].name = "COMMON.LSP".into();
        files.push(file("description", b"other model"));
        files.push(file("setups/player.lsp", b"saved"));
        files.reverse();
        assert_eq!(physics_id(&files), id);
        files[2].name = "setups/d_snow.lsp".into();
        assert_ne!(physics_id(&files), id);
        files[2].name = "setups/d_gravel.lsp".into();
        files[2].bytes.push(b'1');
        assert_ne!(physics_id(&files), id);
    }

    #[test]
    fn calibrated_scripts_survive_import_and_renaming() {
        let Some(root) = std::env::var_os("RBR_RSF") else { return };
        let dir = std::path::Path::new(&root).join("rsfdata/cars");
        for (name, expected) in [
            ("Audi_quattro_A1_GrpB_ngp6", 0.35),
            ("Audi_quattro_A2_GrpB_ngp6", 0.35),
            ("Citroen_Xsara_WRC_2006_ngp6", 0.30),
            ("Ford_Fiesta_Rally3_Evo_ngp7", 0.35),
            ("Mitsubishi_Lancer_Evo_X_R4_V1.2_ngp6", 0.35),
            ("Renault_Clio_Rally3_ngp7", 0.40),
            ("Subaru_Impreza_GC8_555_GrpA_ngp6", 0.35),
            ("Subaru_Impreza_N15_R4_ngp6", 0.35),
            ("Toyota_Celica_2000GT-FOUR_RC_ST185_GrpA_ngp6", 0.40),
        ] {
            let path = dir.join(format!("{name}.zip"));
            if !path.exists() {
                continue;
            }
            let files = rbr_formats::car_pack::Pack::open(&path).unwrap().files().unwrap();
            let files: Vec<_> = files.into_iter().map(|(name, bytes)| crate::PackFile { name, bytes }).collect();
            let mut car = crate::import("renamed pack", &files).unwrap().car;
            let setup = pack_default(&car, "gravel").unwrap_or_else(|| panic!("{name} no longer matches"));
            assert_eq!(setup.patch[REAR_POWER], expected, "{name}");
            assert!(pack_default(&car, "snow").is_none());
            car.name = name.to_string();
            assert_eq!(pack_default(&car, "gravel"), Some(setup));
            car.setups.get_mut("default-gravel").unwrap().patch.insert(REAR_POWER.into(), 0.55.into());
            assert!(pack_default(&car, "gravel").is_none());
        }
    }

    fn example() -> Car {
        let mut car = Car::new("example");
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
        assert_eq!(adjusted(&car, 0.60, 0.45).unwrap().patch[REAR_POWER], 0.45);
        assert!(pack_default(&car, "snow").is_none());
        assert!(pack_default(&car, "tarmac").is_none());
        assert!(pack_default(&car, "gravel").is_none());

        car.driveline.diffs.rear.kind = Some(DiffKind::Mapped);
        assert!(adjusted(&car, 0.60, 0.45).is_none());
        let mut car = example();
        car.setup.get_mut(REAR_POWER).unwrap().min = Some(0.50);
        assert!(adjusted(&car, 0.60, 0.45).is_none());
        let mut car = example();
        car.setups.get_mut("default-gravel").unwrap().patch.insert(REAR_POWER.into(), 0.55.into());
        assert!(adjusted(&car, 0.60, 0.45).is_none());
    }
}

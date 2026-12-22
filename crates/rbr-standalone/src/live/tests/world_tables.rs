//! The generated world tables (`rbr_formats::world`) against the stage boot's own words: every material entry (all
//! 256, every word the table carries), every scenery solid definition, gravity and the time step. The physical car's
//! world reads the tables; these tests say they are what the booted material manager and registry hold. Skipped when
//! the data env is unset.

use std::path::PathBuf;

use rbr_formats::data::Data;
use rbr_formats::world;
use rbr_gameplay::weather::Preset;
use rbr_physics::physics_core::layout::material;
use rbr_physics::step::runner::Runner;

use super::ground_drive;
use crate::physics::on_big_stack;

/// What the runner's stage holds, against the tables: returns how many words were compared.
fn compare(runner: &Runner, label: &str) -> usize {
    runner.with_held(|held| {
        let t = held.expect("a booted run holds its typed state");
        let mem = runner.unheld_image();
        let word = |at: u32| t.stage_blocks.get(at).unwrap_or_else(|| mem.u32(at));
        let manager = material::manager(mem);
        let mut compared = 0;
        for tag in 0..world::TAGS {
            let entry = material::entry(manager, tag);
            let m = &world::MATERIALS[tag as usize];
            for (k, real) in m.reals.iter().enumerate() {
                let at = entry + 0x18 + 16 * k as u32;
                assert_eq!(word(at), real.to_bits(), "{label}: material {tag} real {k} ({:?})", world::REAL_KEYS[k]);
            }
            assert_eq!(word(entry + material::CLASS_AT), m.class, "{label}: material {tag} class");
            assert_eq!(word(entry + 0x158), m.flags, "{label}: material {tag} flags");
            compared += m.reals.len() + 2;
        }
        // The reads the world takes: the entry a tag selects.
        for tag in 0..world::TAGS + 4 {
            let byte = |at: u32| (word(at & !3) >> (8 * (at & 3))) as u8;
            let entry = material::tag_entry_with(manager, tag, byte);
            let m = world::material(tag);
            assert_eq!(word(entry + material::STATIC_AT), m.friction_static().to_bits(), "{label}: tag {tag} static");
            assert_eq!(
                word(entry + material::KINETIC_AT),
                m.friction_kinetic().to_bits(),
                "{label}: tag {tag} kinetic"
            );
            assert_eq!(word(entry + material::SOIL_AT), m.soil_thickness().to_bits(), "{label}: tag {tag} soil");
            assert_eq!(word(entry + material::WATER_FACTOR_AT), m.water_factor().to_bits(), "{label}: tag {tag} water");
            assert_eq!(word(entry + material::CLASS_AT), m.class, "{label}: tag {tag} class");
        }
        // The scenery solids: the held solid definitions are the registry's `Solid` entries in order, `GROUND` (the
        // `Ground` factory's) apart.
        let solids = world::solids();
        let scenery = t.defs.world.solids.iter().take(solids.len() - 1).enumerate();
        for (position, held) in scenery {
            let want = &solids[1 + position];
            let d = &held.def;
            let i = d.local_inverse_inertia;
            assert_eq!(d.inverse_mass.to_bits(), want.inverse_mass.to_bits(), "{label}: {} inverse mass", want.name);
            for (got, want_i) in [i.x, i.y, i.z].into_iter().zip(want.inverse_inertia) {
                assert_eq!(got.to_bits(), want_i.to_bits(), "{label}: {} inertia", want.name);
            }
            assert_eq!(d.sleepable, want.sleepable, "{label}: {} sleepable", want.name);
            for (got, want_s) in
                [d.sleep_delay, d.linear_sleep_velocity, d.angular_sleep_velocity].into_iter().zip(want.sleep)
            {
                assert_eq!(got.to_bits(), want_s.to_bits(), "{label}: {} sleep", want.name);
            }
            assert_eq!(d.very_soft, want.very_soft, "{label}: {} very soft", want.name);
            compared += 8;
        }
        let def = t.defs.physics_def().expect("the physics definition's tail is held");
        assert_eq!(def.max_time_step.to_bits(), world::MAX_TIME_STEP.to_bits(), "{label}: the time step");
        for k in 0..3 {
            assert_eq!(def.gravity[k].to_bits(), world::GRAVITY[k].to_bits(), "{label}: gravity {k}");
        }
        compared + 4
    })
}

/// NGP 7.4.778's `physics.rbz` and RSF's (7.5.779, `RBR_RSF`), a tarmac stage in good weather and a gravel one in
/// bad: the tables hold the same words everywhere.
#[test]
fn the_generated_world_tables_equal_the_booted_stage() {
    let (Some(install), Some(patch), Some(ngp)) = (
        std::env::var_os("RBR_DATA").map(PathBuf::from),
        std::env::var_os("RBR_PATCH").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        eprintln!("RBR_DATA, RBR_PATCH or RBR_NGP_PHYSICS unset; skipped");
        return;
    };
    let rsf = std::env::var_os("RBR_RSF").map(|root| PathBuf::from(root).join("physics.rbz")).filter(|p| p.is_file());
    on_big_stack(move || {
        let data = Data::new(install, Some(patch));
        let mut physics = vec![("NGP 778", ngp)];
        match rsf {
            Some(path) => physics.push(("RSF 779", path)),
            None => eprintln!("RBR_RSF has no physics.rbz: 779's not checked"),
        }
        for (name, path) in &physics {
            for (map, preset) in [(11u32, Preset::Good), (54u32, Preset::Bad)] {
                let (playback, _) = ground_drive(&data, path, map, preset);
                let compared = compare(&playback.runner, &format!("{name} track-{map}"));
                eprintln!("{name} track-{map}: {compared} words equal");
                assert!(compared > 5000);
            }
        }
    })
    .unwrap();
}

//! The physical car's damage (`notes/physical-damage.md`, phase 1) on crashes: the rules on our contacts' impulses, the
//! damage level, the carried damage, a repeat; and the table of a crash's zone and part levels (`--ignored`, for the
//! notes' comparison with NGP's).

use glam::Vec3;
use rbr_gameplay::car_damage::CarriedDamage;
use rbr_gameplay::control::CarControl;
use rbr_physics::stage::typed::DriveLine;
use rbr_physics::step::read::SceneryObject;
use rbr_world::StageWorld;
use rerbr_car_contract::CarPhysics;
use rerbr_car_damage::{DamageState, ZoneMap};

use super::crash_runs::{hits, on_stage, run_hit, Hit, Outcome};
use super::physical::{Damage, Physical, Zones};

const FIESTA: (u32, &str) = (504, "Ford_Fiesta_Rally2_ngp7");
/// The damage level words.
const OFF: u32 = 0;
const REALISTIC: u32 = 3;

/// The crash named `kind` (the sweep's names: "tree", "wall", "heavy-prop", ...) at `kmh` head-on, on the stage's first
/// site that lets the run start clear, with the damage at `level`: the outcome (its `damage` the state after the rest).
fn crash_into(
    p: &mut Physical,
    world: &mut StageWorld<'_>,
    objects: &[SceneryObject],
    line: &DriveLine,
    kind: &str,
    kmh: f32,
    level: u32,
) -> Option<Outcome> {
    let at = p.damage().expect("the car has damage rules").at_level(level);
    p.set_damage(at);
    let all = hits(world, objects, line, &[kmh / 3.6], &[0.0], 4);
    for hit in all.iter().filter(|h| h.name.starts_with(kind)) {
        if let Some(o) = run_hit(p, world, hit, &format!("damage-{kind}-{kmh:.0}"), false) {
            return Some(o);
        }
    }
    None
}

/// The dent levels of the 64 zones.
fn dents(state: &DamageState) -> Vec<f32> {
    (0..64).map(|z| state.dent(z)).collect()
}

/// The mean position (model frame) of the collision body's faces whose zone has a dent, area-weighted: where on the
/// body the damage is. `None` without a dent.
fn dented_at(map: &ZoneMap, state: &DamageState) -> Option<Vec3> {
    let (mut sum, mut weight) = (Vec3::ZERO, 0.0);
    for f in map.faces.iter().filter(|f| f[3] != 0xFF) {
        let v: Vec<Vec3> = (0..3).map(|k| Vec3::from_array(map.vertices[usize::from(f[k])])).collect();
        let m = (v[0] + v[1] + v[2]) / 3.0;
        let (_, zone) = map.probe(m.to_array());
        if zone != 0 && state.dent(usize::from(zone)) > 0.0 {
            let area = (v[1] - v[0]).cross(v[2] - v[0]).length();
            (sum, weight) = (sum + m * area, weight + area);
        }
    }
    (weight > 0.0).then(|| sum / weight)
}

/// The mean position of all the body's faces (area-weighted).
fn body_centre(map: &ZoneMap) -> Vec3 {
    let (mut sum, mut weight) = (Vec3::ZERO, 0.0);
    for f in map.faces.iter().filter(|f| f[3] != 0xFF) {
        let v: Vec<Vec3> = (0..3).map(|k| Vec3::from_array(map.vertices[usize::from(f[k])])).collect();
        let area = (v[1] - v[0]).cross(v[2] - v[0]).length();
        (sum, weight) = (sum + (v[0] + v[1] + v[2]) / 3.0 * area, weight + area);
    }
    sum / weight
}

/// A head-on hit into a tree at 100 km/h dents the nose: the dented faces' centre is ahead of the body's (the car
/// drives along body -y), and at the level Off the zones are dented and no part wears, the same hit.
#[test]
fn a_physical_crash_damages_the_struck_side_and_off_only_dents() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, objects, line| {
        let Zones::Model { map, .. } = p.damage().unwrap().zones().clone() else { panic!("the Fiesta has zone maps") };
        let hit = crash_into(p, world, objects, line, "tree", 100.0, REALISTIC).expect("a tree to hit");
        let realistic = hit.damage.expect("the damage after the rest");
        let state = realistic.clone();
        let d = dents(&state);
        assert!(d.iter().any(|&x| x > 0.0), "a 100 km/h tree hit dents no zone: {d:?}");
        let (at, centre) = (dented_at(&map, &state).expect("dented faces"), body_centre(&map));
        eprintln!("dented at {at:.2?}, body centre {centre:.2?}, hit at {:?} m/s", hit.hit_speed);
        assert!(at.y < centre.y - 0.2, "the damage is not on the nose: {at:.2?} against {centre:.2?}");

        let off = crash_into(p, world, objects, line, "tree", 100.0, OFF).expect("a tree to hit");
        let state = off.damage.expect("the damage after the rest");
        // The original's level Off (NGP at each level): the zones are raised, no functor runs (no part wears).
        assert!(dents(&state).iter().any(|&x| x > 0.0), "level off does not dent: {:?}", dents(&state));
        assert!(state.drivable());
        let changed = |s: &rerbr_car_damage::DamageState| {
            let fresh = Damage::new(OFF, None, p.car.body().mass, p.damage().unwrap().zones().clone()).carried();
            s.to_carried().words().zip(fresh.words()).filter(|((_, a), (_, b))| a != b).count()
        };
        assert!(
            changed(&state) < changed(&realistic),
            "off {} words, realistic {}",
            changed(&state),
            changed(&realistic)
        );
    });
}

/// The same hit twice gives the same damage (the draws come from the state's seed), and the damage a stage carries out
/// is the damage the next stage starts with.
#[test]
fn a_repeated_crash_repeats_its_damage_and_the_carried_damage_round_trips() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, objects, line| {
        let a = crash_into(p, world, objects, line, "tree", 80.0, REALISTIC).expect("a tree");
        let b = crash_into(p, world, objects, line, "tree", 80.0, REALISTIC).expect("a tree");
        let (a, b) = (a.damage.unwrap(), b.damage.unwrap());
        assert_eq!(a, b, "a repeat of the drive differs");
        assert!(dents(&a).iter().any(|&x| x > 0.0));
        // Through the file's bytes and into a new stage's car at the same level.
        let carried = CarriedDamage::from_bytes(&a.to_carried().to_bytes()).expect("the file reads");
        let zones = p.damage().unwrap().zones().clone();
        let next = Damage::new(REALISTIC, Some(carried), p.car.body().mass, zones);
        let (x, y) = (a.to_carried(), next.carried());
        // The stage's level setting is counted (the boot sets it once more): the only word that may differ.
        let differ: Vec<u32> =
            x.words().zip(y.words()).filter(|((_, u), (_, v))| u != v).map(|((at, _), _)| at).collect();
        assert_eq!(differ, [0x3A14], "words differing after the round trip");
        assert_eq!(next.drivable(), a.drivable());
    });
}

/// A car dropped wheels first onto the road (`notes/physical-damage.md`, phase 4): from a kerb's height the tyres hold, from
/// 2.5 m the wheels' own energy at the rim cuts one at the top level, never at the level Off; the same drop cuts the same
/// tyre; the puncture is the tyre's part words, carried out of the stage, and the next stage starts that tyre flat.
#[test]
fn a_hard_landing_cuts_a_tyre_a_kerb_does_not_and_the_carried_puncture_starts_the_next_stage_low() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, objects, line| {
        let site = hits(world, objects, line, &[0.0], &[0.0], 1)
            .into_iter()
            .find(|h| h.drop.is_some())
            .expect("a site to drop on");
        let mut drop_from = |level: u32, height: f32| {
            let at = p.damage().expect("the car has damage rules").at_level(level);
            p.set_damage(at);
            let hit = Hit {
                name: String::new(),
                from: site.from,
                forward: site.forward,
                speed: site.speed,
                drop: Some((0.0, 0.0, height)),
                hint: site.hint,
            };
            let out =
                run_hit(p, world, &hit, &format!("landing-{level}-{height}"), false).expect("a drop that starts clear");
            let state = out.damage.expect("the damage after the rest");
            let tyres: Vec<f32> = (0..4).map(|w| state.tyre_deflation(w)).collect();
            eprintln!("level {level}, dropped from {height} m: tyres lost {tyres:?}");
            (state, tyres)
        };
        let (_, kerb) = drop_from(REALISTIC, 0.15);
        assert!(kerb.iter().all(|d| *d == 0.0), "a kerb's drop cut a tyre: {kerb:?}");
        let (state, hard) = drop_from(REALISTIC, 2.5);
        assert!(hard.iter().any(|d| *d > 0.0), "a 2.5 m drop cut no tyre: {hard:?}");
        let (again, repeat) = drop_from(REALISTIC, 2.5);
        assert_eq!((hard, state.to_carried()), (repeat.clone(), again.to_carried()), "a repeat of the drop differs");
        let (_, off) = drop_from(OFF, 2.5);
        assert!(off.iter().all(|d| *d == 0.0), "the level Off cut a tyre: {off:?}");

        // The puncture carried into the next stage: that tyre starts low, and leaks on.
        let carried = again.to_carried();
        let zones = p.damage().unwrap().zones().clone();
        let next = Damage::new(REALISTIC, Some(carried), p.car.body().mass, zones);
        let start = next.tyres_at_start();
        assert!(start.iter().zip(&repeat).all(|(a, b)| (a - b).abs() < 1e-6), "{start:?} against {repeat:?}");
        p.set_damage(next);
        p.place(None);
        assert!(p.car.tyre_leaking().iter().zip(&repeat).all(|(l, d)| *l == (*d > 0.0)));
        // A restart gives the stage's start back: its own state, the carried puncture and not the drive's.
        p.place(None);
        assert!(p.car.tyre_deflation().iter().zip(&repeat).all(|(a, b)| (a - b).abs() < 0.02));
    });
}

/// Which cars' models carry zone maps (`--ignored`: every installed pack; a spec car (`--car-spec`) takes the model it is
/// given with `--car-model`): the count with and without, for `notes/physical-damage.md`.
#[test]
#[ignore]
fn the_zone_maps_of_every_installed_car() {
    use std::path::PathBuf;
    let (Some(_), Some(root), Some(ngp)) = (
        rbr_formats::data::Data::from_env().filter(|d| d.patch().is_some()),
        std::env::var_os("RBR_RSF").map(PathBuf::from),
        std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from),
    ) else {
        return eprintln!("RBR_DATA, RBR_PATCH, RBR_RSF or RBR_NGP_PHYSICS unset; skipped");
    };
    let mut names: Vec<String> = std::fs::read_dir(root.join("rsfdata/cars"))
        .unwrap()
        .filter_map(|e| e.ok()?.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    let choices: Vec<(String, String)> = names.iter().map(|n| (n.clone(), format!("--rsf-car {n}"))).collect();
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    let (mut with, mut without) = (0, Vec::new());
    for (name, car_args) in choices {
        let argv = format!(
            "--autopilot /tmp/x --boot --rsf-stage 504 {car_args} --physics physical --ngp-physics {}",
            ngp.display()
        );
        let mut args =
            crate::args::parse(argv.split(' ').map(str::to_owned), env("RBR_DATA"), Some(root.clone())).unwrap();
        let result = super::on_big_stack(move || {
            let data = rbr_formats::data::Data::new(args.data.clone(), env("RBR_PATCH"));
            let rsf = args.rsf.clone().unwrap();
            let (_, weather) = crate::race::race_weather(&args, rsf.id).unwrap();
            args.stage = rsf.stage(weather.letter_char());
            let stage = crate::stage::stage_data(&data, &args.stage, rbr_formats::car_pack::SLOT).unwrap();
            let (data, race) = crate::race::race(&args, data, &stage, rbr_formats::car_pack::SLOT).ok()?;
            let body = crate::boot::car_model_body(&data, &race).ok()?;
            Some((body.zones.has_maps(), body.zones.faces.len()))
        });
        match result.ok().flatten() {
            Some((true, faces)) => {
                with += 1;
                eprintln!("{name}: zone maps, {faces} faces");
            }
            other => {
                eprintln!("{name}: none ({other:?})");
                without.push(name);
            }
        }
    }
    eprintln!("{with} cars with zone maps, {} without: {without:?}", without.len());
}

/// The repair parts with a severity above 0 as `id:severity` (the HUD's and the service park's reading, NGP's rules).
fn parts_hit(d: &CarriedDamage) -> String {
    use rbr_gameplay::car_damage::{level, Rules};
    (10..=171u32)
        .map(|id| (id, level(d, id, Rules::Ngp)))
        .filter(|&(_, s)| s > 0)
        .map(|(id, s)| format!("{id}:{s}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `--ignored`: head-on hits into a tree at 30 to 140 km/h with the damage rules at the top level: the strongest impact
/// the rules saw (N s), the car's momentum at the hit (kg m/s), the zones above 0.5 and the parts hit.
#[test]
#[ignore]
fn the_impacts_of_head_on_hits_by_speed() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, objects, line| {
        let mass = p.car.body().mass;
        for kmh in [30.0, 60.0, 100.0, 140.0] {
            let Some(o) = crash_into(p, world, objects, line, "tree", kmh, REALISTIC) else { continue };
            let state = o.damage.expect("damage");
            let peak = p.damage().map_or(0.0, |d| d.peak());
            let zones: Vec<String> =
                (0..64).filter(|&z| state.zone(z) > 0.0).map(|z| format!("{z}:{:.2}", state.zone(z))).collect();
            let hit = o.hit_speed.unwrap_or(0.0);
            eprintln!(
                "{kmh:.0} km/h: hit at {hit:.1} m/s (momentum {:.0}), strongest impact {peak:.0}, zones [{}]",
                mass * hit,
                zones.join(" ")
            );
            eprintln!("    parts {}", parts_hit(&state.to_carried()));
        }
    });
}

/// The engine's coolant (K) after `seconds` of the engine revving in neutral at part throttle on the brakes (a stage's
/// hairpin, stood still: the fan's air only), and what ended it.
fn rev_in_neutral(
    p: &mut Physical,
    world: &mut StageWorld<'_>,
    seconds: f32,
) -> (f32, Option<rerbr_car_physics::driveline::heat::Failure>) {
    let control = CarControl { throttle: 0.6, brake: 1.0, flags: 0x04, gear: Some(1), ..CarControl::default() };
    for _ in 0..(seconds / DT) as usize {
        p.step(DT, control, world);
    }
    (p.car.engine_heat().coolant(), p.car.engine_heat().failure())
}

/// A radiator the damage rules hit leaks its coolant and the engine overheats: the same drive that holds the warm start
/// with a whole radiator ends with the coolant hotter, then the engine dead through the damage's engine word (the HUD, the
/// drivable gate and `--damage-out` read it).
#[test]
fn a_hit_radiator_overheats_the_engine_over_a_drive() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, _, _| {
        let (whole, failed) = rev_in_neutral(p, world, 40.0);
        assert!(failed.is_none() && p.damage().unwrap().drivable());
        p.place(Some((world, DT)));
        p.damage_mut().unwrap().state_mut().set_f32(rerbr_car_damage::state::at::RADIATOR, 0.9);
        let (hit, _) = rev_in_neutral(p, world, 40.0);
        assert!(hit > whole + 5.0, "coolant {hit} K after the hit, {whole} K whole");
        let (_, failed) = rev_in_neutral(p, world, 240.0);
        assert!(failed.is_some(), "the engine survived");
        assert!(!p.damage().unwrap().drivable(), "the damage state does not show the dead engine");
    });
}

/// The speed (m/s) after `seconds` of a driver's pull-away in first (clutch in for the gear, then out with part throttle),
/// the ignition held through the first second as a driver does, and whether the starter turned the engine.
fn pull_away(p: &mut Physical, world: &mut StageWorld<'_>, seconds: f32) -> (f32, bool) {
    let mut cranked = false;
    for k in 0..(seconds / DT) as usize {
        let t = k as f32 * DT;
        let (clutch, throttle) = match t {
            t if t < 0.3 => (1.0, 0.0),
            t if t < 1.0 => (1.0 - (t - 0.3) / 0.7, 0.6),
            _ => (0.0, 0.8),
        };
        let control = CarControl {
            clutch,
            throttle,
            flags: 0x04,
            gear: Some(2),
            aux: u32::from(t < 1.0),
            ..CarControl::default()
        };
        p.step(DT, control, world);
        cranked |= p.car.drive().cranking;
    }
    (p.pose().speed(), cranked)
}

/// The damage rules' engine kill (the gate word cleared at the top level) stops the engine for good, the same path as an
/// overheat: it fails with the impact's reason, the car does not pull away and the starter turns nothing.
#[test]
fn a_killed_engine_does_not_run_or_start() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, _, _| {
        let (healthy, _) = pull_away(p, world, 6.0);
        assert!(healthy > 3.0 && p.car.engine_heat().failure().is_none(), "the healthy car pulls away: {healthy} m/s");
        p.place(Some((world, DT)));
        p.damage_mut().unwrap().state_mut().kill_engine();
        let (killed, cranked) = pull_away(p, world, 6.0);
        assert_eq!(p.car.engine_heat().failure(), Some(rerbr_car_physics::driveline::heat::Failure::Impact));
        assert!(killed < 0.5 && !cranked, "the killed engine moves the car {killed} m/s, cranked {cranked}");
        assert!(!p.damage().unwrap().drivable());
        // A restart gives the engine back.
        p.place(Some((world, DT)));
        assert!(p.damage().unwrap().engine_alive());
        let (again, _) = pull_away(p, world, 6.0);
        assert!(again > 3.0, "the restarted car pulls away: {again} m/s");
    });
}

/// Ours on NGP's drive (`live::tests::ngp_s_radiator_overheat`): the radiator's word at 0, 0.3 and 0.9, revving in neutral
/// at 60 % throttle on the brakes, the oil's and the coolant's temperatures (K) every 20 s for 300 s, and when the engine
/// failed; for the comparison of `notes/physical-damage.md`.
#[test]
#[ignore]
fn physical_s_radiator_overheat() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, _, _| {
        for word in [0.0f32, 0.3, 0.9] {
            p.place(Some((world, DT)));
            p.damage_mut().unwrap().state_mut().set_f32(rerbr_car_damage::state::at::RADIATOR, word);
            let mut line = format!("ours radiator {word}:");
            let mut failed = None;
            for k in 0..15 {
                let (_, f) = rev_in_neutral(p, world, 20.0);
                let heat = p.car.engine_heat();
                if failed.is_none() && f.is_some() {
                    failed = Some(20 * (k + 1));
                }
                line += &format!(
                    " {}s: {:.0}/{:.0} ({:.2} left)",
                    20 * (k + 1),
                    heat.oil(),
                    heat.coolant(),
                    heat.levels().0
                );
            }
            eprintln!("{line}; failed by {failed:?} s");
        }
    });
}

/// A hard hit on the front left: 1.9 m of crush (a pole hit of 40000 N s on the Fiesta Rally2) at a point 0.3 m inside the left front wheel and ahead of it (the zone of
/// its top mount, table 20 zone 26), as one impact of the rules. Hits the damage at `level` of `p` (as the test sets it).
fn front_left_hit(p: &mut Physical) {
    let pose = p.pose();
    let wheel = p.car.wheels()[0].pose.centre();
    let at = pose.to_world([wheel[0] + 0.3, wheel[1] - 0.3, wheel[2] + 0.1]);
    p.strike(&[rerbr_contacts::Crush { point: at.into(), depth: 1.9, met: true }]);
}

/// The car coasting 2 s from 15 m/s in neutral, steering centred, from the stage's start: its heading change (rad,
/// positive to the left), how far it drifted across its first heading (m, positive left) and the left front wheel's axle
/// (body frame) at the end.
fn coast(p: &mut Physical, world: &mut StageWorld<'_>) -> (f32, f32, [f32; 3], rerbr_car_contract::CarPose) {
    let mut pose = p.pose();
    let forward = pose.rotate([0.0, -1.0, 0.0]);
    pose.velocity = forward.map(|v| 15.0 * v);
    p.place_at(pose, 0.0, None);
    let heading = |q: &rerbr_car_contract::CarPose| {
        let f = q.rotate([0.0, -1.0, 0.0]);
        f[1].atan2(f[0])
    };
    let (h0, p0) = (heading(&p.pose()), p.pose().position);
    for _ in 0..(2.0 / DT) as usize {
        p.step(DT, rbr_gameplay::control::CarControl::default(), world);
    }
    let end = p.pose();
    let d = [end.position[0] - p0[0], end.position[1] - p0[1]];
    let across = -d[0] * h0.sin() + d[1] * h0.cos();
    let turn = (heading(&end) - h0 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    (turn, across, p.car.wheels()[0].pose.axle, end)
}

const DT: f32 = 1.0 / 720.0;

/// A hard hit on the front left wheel at the top level leaves the car with that wheel's top mount moved (its camber changed
/// at the wheel) and the car coasting straight off its line; the same drive repeats exactly, and the damage carried out of the
/// stage gives the same car at the next start (`notes/physical-damage.md`, phase 2).
#[test]
fn a_hard_front_left_hit_changes_the_wheels_camber_and_pulls_the_car_and_a_repeat_and_the_carried_damage_agree() {
    let (rsf, car) = FIESTA;
    on_stage(rsf, car, |p, world, _objects, _line| {
        let top = p.damage().unwrap().at_level(REALISTIC);
        p.set_damage(top);
        p.place(None);
        let clean = coast(p, world);
        assert!(!p.damaged_parts());

        p.place(None);
        front_left_hit(p);
        assert!(p.damaged_parts(), "the hit wore no part that acts");
        let fx = *p.car.damage_effects();
        eprintln!("the hit's effects: {fx:?}");
        assert!(fx.top_mount[0][1] > 0.1, "the left front's top mount is not bent: {fx:?}");
        let hit = coast(p, world);
        eprintln!(
            "coasting 2 s from 15 m/s: whole: turn {:.3} rad, across {:.2} m, axle {:?}; hit: turn {:.3} rad, across {:.2} m, axle {:?}",
            clean.0, clean.1, clean.2, hit.0, hit.1, hit.2
        );
        // The axle's lean at the wheel changed (a 5 cm top mount move is several degrees of camber).
        assert!((hit.2[2] - clean.2[2]).abs() > 0.03, "camber unchanged: {:?} against {:?}", hit.2, clean.2);
        // The car drifts off the line the whole car held: a wheel with that much camber and toe pulls.
        assert!(
            (hit.1 - clean.1).abs() > 0.3 || (hit.0 - clean.0).abs() > 0.01,
            "no pull: across {} against {}, turn {} against {}",
            hit.1,
            clean.1,
            hit.0,
            clean.0
        );

        // The same drive again: the restart clears the damage and its effects, the same hit makes the same car.
        p.place(None);
        assert!(!p.damaged_parts(), "a restart leaves the effects");
        let whole_again = coast(p, world);
        assert_eq!(whole_again.3, clean.3, "the restarted car is not the undamaged one");
        p.place(None);
        front_left_hit(p);
        let again = coast(p, world);
        assert_eq!(again.3, hit.3, "a repeat of the hit and the drive differs");

        // The damage carried out of the stage is what the next stage starts with: the same effects, the same drive.
        let carried = p.damage().unwrap().carried();
        let zones = p.damage().unwrap().zones().clone();
        let next = Damage::new(REALISTIC, Some(carried), p.car.body().mass, zones);
        p.set_damage(next);
        assert_eq!(*p.car.damage_effects(), fx, "the carried damage gives other effects");
        p.place(None);
        assert_eq!(*p.car.damage_effects(), fx, "the start of the next stage lost them");
        let carried_run = coast(p, world);
        assert_eq!(carried_run.3, hit.3, "the next stage's car with the carried damage drives otherwise");
    });
}

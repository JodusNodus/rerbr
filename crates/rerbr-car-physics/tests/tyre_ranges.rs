//! Every catalogue tyre on every kind of ground against the friction published for tyres like it
//! (`data/tyre-ranges.csv`, `notes/tyre-realism.md`): each stays inside its range. The table:
//! `cargo test -p rerbr-car-physics --test all tyre_ranges -- --nocapture`.
use crate::common;

use common::rig::rig;
use rerbr_tyre_model::catalogue::{of, Set};
use rerbr_tyre_model::grip::Ground;

struct Peaks {
    side: f32,
    brake: f32,
    locked: f32,
}

/// The steady friction of a warm new tyre of type `name` at its reference size on material `tag`, 4 kN at 60 km/h.
fn peaks(name: &str, tag: u32) -> Peaks {
    let r = rig(name, tag);
    Peaks { side: r.side(), brake: r.brake(), locked: r.locked() }
}

#[test]
fn every_tyre_on_every_ground_is_inside_its_published_range() {
    let table = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/tyre-ranges.csv")).unwrap();
    let rows: Vec<Vec<&str>> = table.lines().skip(1).map(|l| l.split(',').collect()).collect();
    let mut pairs: Vec<(&str, u32)> = rows.iter().map(|r| (r[0], r[1].parse().unwrap())).collect();
    pairs.dedup();
    let measured: Vec<Peaks> = std::thread::scope(|s| {
        let runs: Vec<_> = pairs.iter().map(|&(name, tag)| s.spawn(move || peaks(name, tag))).collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut out = Vec::new();
    for r in &rows {
        let (name, tag, metric) = (r[0], r[1].parse::<u32>().unwrap(), r[2]);
        let p = &measured[pairs.iter().position(|q| *q == (name, tag)).unwrap()];
        let v = match metric {
            "side" => p.side,
            "brake" => p.brake,
            "locked" => p.locked,
            _ => panic!("{metric}"),
        };
        let [low, likely, high] = [3, 4, 5].map(|i| r[i].parse::<f32>().unwrap());
        let ground = rbr_formats::world::material(tag).name;
        let place = if v < likely { (v - likely) / (likely - low) } else { (v - likely) / (high - likely) };
        println!("{name:18} {ground:28} {metric:6} {v:.3}  {low:.2} / {likely:.2} / {high:.2}  {place:+.2}");
        if !(low..=high).contains(&v) {
            out.push(format!("{name} on {ground}: {metric} {v:.3} outside {low:.2}-{high:.2}"));
        }
    }
    assert!(out.is_empty(), "{}", out.join("\n"));
}

/// With no standing water, a full wet should not corner worse as saturated tarmac drains.
/// The low-speed comparison is a proxy from road tyres (notes/tyre-realism.md).
#[test]
fn full_wets_keep_the_saturated_side_peak_as_tarmac_drains() {
    for set in [Set::Pro, Set::Classic] {
        let name = &of(set, 2).name;
        for (speed, load) in [(50, 4000), (69, 2000), (69, 6000)] {
            let mut r = rig(name, 37).kmh(speed as f32).load(load as f32);
            r.x.surface = common::rig::tarmac(1.0, 0.0);
            let wet = r.side();
            let mut previous = wet;
            for step in (0..20).rev() {
                let w = step as f32 / 20.0;
                r.x.surface = common::rig::tarmac(w, 0.0);
                let peak = r.side();
                let case = || format!("{name} at {speed} km/h, {load} N, wetness {w}");
                assert!(peak >= wet, "{} fell below saturated grip ({peak} < {wet})", case());
                if load == 4000 {
                    assert!(peak >= previous, "{} lost grip as it dried ({peak} < {previous})", case());
                    if step == 5 {
                        assert!(peak / wet <= 1.06, "{} gained too much over saturated grip", case());
                    }
                }
                previous = peak;
            }
        }
    }
}

#[test]
fn full_wets_brake_near_their_wet_peak_on_damp_tarmac_without_raising_locked_grip() {
    for set in [Set::Pro, Set::Classic] {
        let ty = of(set, 2);
        let mut baseline = ty.clone();
        baseline.grip.tarmac_damp_adhesion_gain = 0.0;
        // Fresh road treads brake about as well on damp as wet at 50.
        // At 120 some patterns lose grip on damp (notes/tyre-realism.md).
        for (speed, low, high) in [(50, 0.97, 1.06), (120, 0.90, 1.02)] {
            let damp = rig(&ty.name, 38).kmh(speed as f32);
            let wet = rig(&ty.name, 39).kmh(speed as f32);
            let ratio = damp.brake() / wet.brake();
            assert!((low..=high).contains(&ratio), "{} at {speed} km/h, damp/wet {ratio}", ty.name);
            let original = common::rig::fitted(&baseline, 38, None, None).kmh(speed as f32);
            // A small adhesion contribution remains even at full slip.
            assert!((damp.locked() / original.locked() - 1.0).abs() < 0.0001, "{} at {speed} km/h", ty.name);
        }
    }
}

/// The Classic set's grip over the Pro tyre's of the same kind (`notes/tyre-catalogue.md` "The Classic set"): on its own
/// ground, side and brake.
#[test]
fn the_classic_tyres_hold_their_share_of_the_pro_ones() {
    for (kind, tag, share) in common::rig::CLASSIC {
        let [pro, classic] = [Set::Pro, Set::Classic].map(|set| peaks(&of(set, kind).name, tag));
        let name = rbr_formats::world::material(tag).name;
        let ratio = [classic.side / pro.side, classic.brake / pro.brake, classic.locked / pro.locked];
        println!("{kind} {name:28} side {:.3} -> {:.3}  side/brake/locked {ratio:.3?}", pro.side, classic.side);
        assert!(
            ratio[..2].iter().all(|r| (r - share).abs() < common::rig::SHARE_TOLERANCE),
            "{name}: {ratio:?}, not {share}"
        );
    }
}

/// The tyres' tables are stated on the world's own materials.
#[test]
fn the_grip_tables_reference_materials_are_the_world_s() {
    use Ground::*;
    for ground in [Tarmac, Gravel, Dirt, Grass, Rough, OtherHard, Snow, Ice] {
        for r in ground.reference() {
            let m = rbr_formats::world::material(r.id);
            assert_eq!(Ground::of(m.class, m.soil_thickness() > 0.0), ground, "{}", r.id);
            assert_eq!((m.friction_static(), m.soil_thickness()), (r.friction as f32, r.depth as f32), "{}", r.id);
        }
    }
}

//! Every catalogue tyre on every kind of ground against the friction published for tyres like it
//! (`data/tyre-ranges.csv`, `notes/tyre-realism.md`): each stays inside its range. The table:
//! `cargo test -p rerbr-car-physics --test tyre_ranges -- --nocapture`.
use rerbr_tyre_model::catalogue::{by_name, of, Set};
use rerbr_tyre_model::grip::Ground;
use rerbr_tyre_model::wheel::{Brush, Input, Surface, Tyre};

const LOAD: f32 = 4000.0;
const SPEED: f32 = 60.0 / 3.6;

struct Peaks {
    side: f32,
    brake: f32,
    locked: f32,
}

/// The steady friction of a warm new tyre of type `name` at its reference size on material `tag`.
fn peaks(name: &str, tag: u32) -> Peaks {
    let ty = by_name(name).expect("a catalogue tyre");
    let size = ty.reference_size();
    let built = ty.build(&size);
    let tyre = Brush::with_loose(built.compound, built.loose.expect("every type has a loose tyre"));
    let m = rbr_formats::world::material(tag);
    let surface = Surface {
        class: [m.class; 2],
        friction: [m.friction_static(); 2],
        wetness: [m.water_factor(); 2],
        soil_depth: [m.soil_thickness(); 2],
        ..Surface::default()
    };
    let force = |deg: f32, kappa: f32| {
        let mut w = tyre.clone();
        let (sin, cos) = deg.to_radians().sin_cos();
        let radius = size.radius as f32;
        let x = Input {
            dt: 1.0 / 720.0,
            load: LOAD,
            v_forward: SPEED * cos,
            v_left: SPEED * sin,
            spin: (1.0 + kappa) * SPEED * cos / tyre.rolling_radius(radius),
            radius,
            width: size.tread_width.unwrap() as f32,
            camber_sin: 0.0,
            turn: 0.0,
            surface,
        };
        for _ in 0..719 {
            w.contact(&x);
        }
        let f = w.contact(&x);
        (f.left.abs() / LOAD, f.forward.abs() / LOAD)
    };
    // The braking peak short of 0.8 slip, where a locked wheel's own level begins.
    Peaks {
        side: (1..=60).map(|i| force(i as f32 * 0.5, 0.0).0).fold(0.0, f32::max),
        brake: (1..=40).map(|i| force(0.0, i as f32 * -0.02).1).fold(0.0, f32::max),
        locked: force(0.0, -1.0).1,
    }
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

/// The Classic set's grip over the Pro tyre's of the same kind (`notes/tyre-catalogue.md` "The Classic set"): on its own
/// ground, side and brake.
#[test]
fn the_classic_tyres_hold_their_share_of_the_pro_ones() {
    // (kind, material, share): dry tarmac, wet tarmac, gravel from thin to deep and wet, packed snow, bare ice.
    let grounds = [
        (0, 37, 0.85),
        (0, 39, 0.85),
        (2, 39, 0.90),
        (3, 21, 0.90),
        (3, 33, 0.90),
        (3, 23, 0.90),
        (6, 101, 0.95),
        (6, 103, 0.95),
        (6, 116, 0.95),
    ];
    for (kind, tag, share) in grounds {
        let [pro, classic] = [Set::Pro, Set::Classic].map(|set| peaks(&of(set, kind).name, tag));
        let name = rbr_formats::world::material(tag).name;
        let ratio = [classic.side / pro.side, classic.brake / pro.brake, classic.locked / pro.locked];
        println!("{kind} {name:28} side {:.3} -> {:.3}  side/brake/locked {ratio:.3?}", pro.side, classic.side);
        assert!(ratio[..2].iter().all(|r| (r - share).abs() < 0.015), "{name}: {ratio:?}, not {share}");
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

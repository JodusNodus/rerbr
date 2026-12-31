//! How the tyres' force is shaped where a real tyre of their kind was measured, at that test's load and speed. Their
//! peaks on every ground are `data/tyre-ranges.csv`'s.
use crate::common::rig::{fitted, highest, rig, Rig};
use rerbr_car_tests::outcomes::{row, Row};
use rerbr_tyre_model::catalogue::by_name;

const TARMAC: &str = "rally-tarmac-dry";
/// The world's materials: fine clean tarmac dry, damp and wet, thin dry gravel, packed snow and bare ice.
const DRY: u32 = 37;
const DAMP: u32 = 38;
const WET: u32 = 39;
const GRAVEL: u32 = 49;
const SNOW: u32 = 101;
const ICE: u32 = 116;

/// The power of the load `of` grows with from 2 to 6 kN, as a force.
fn power(tyre: &Rig, of: impl Fn(&Rig) -> f32) -> f32 {
    let [light, heavy] = [2000.0, 6000.0].map(|n| n * of(&tyre.clone().load(n)));
    (heavy / light).ln() / 3f32.ln()
}

/// The first slip angle that gives 90 % of the side peak, deg.
fn ninety(tyre: &Rig) -> f32 {
    let peak = tyre.side();
    (1..=180).map(|i| i as f32 * 0.25).find(|deg| tyre.at(*deg, 0.0)[0] >= 0.9 * peak).unwrap_or(f32::NAN)
}

/// The side force at a slip angle, deg, over the free rolling tyre's, where the braking force first reaches `brake`.
fn side_left(tyre: &Rig, deg: f32, brake: f32) -> f32 {
    let curve: Vec<_> = (0..=100).map(|i| tyre.at(deg, i as f32 * -0.005)).collect();
    let crossing = curve.windows(2).find(|w| w[1][1] >= brake);
    crossing.map_or(f32::NAN, |w| {
        let part = (brake - w[0][1]) / (w[1][1] - w[0][1]);
        (w[0][0] + (w[1][0] - w[0][0]) * part) / curve[0][0]
    })
}

fn tarmac() -> Vec<Row> {
    let t = rig(TARMAC, DRY);
    let braked = t.clone().load(4800.0);
    let straight = braked.brake();
    let most = (0..=60).map(|i| braked.at(8.0, i as f32 * -0.005)[1]).fold(0.0, f32::max);
    let locked = |tag| [32.0, 64.0, 100.0].map(|v| rig(TARMAC, tag).kmh(v)).map(|r| r.locked() / r.brake());
    let [dry, damp, wet] = [DRY, DAMP, WET].map(|tag| rig(TARMAC, tag).kmh(50.0).brake());
    let stiffer = |load: f32| {
        let at = |kpa| fitted(by_name(TARMAC).unwrap(), DRY, Some(kpa), None).load(load).cornering_stiffness();
        100.0 * (at(250.0) / at(200.0) - 1.0)
    };
    let aligning = highest((1..=90).map(|i| i as f32 * 0.1).map(|deg| [t.at(deg, 0.0)[2].abs(), deg]))[1];
    vec![
        row(
            "a dry tarmac tyre from 2 to 6 kN: power of the load in its side peak; in its cornering stiffness",
            [power(&t, Rig::side), power(&t, Rig::cornering_stiffness)],
        ),
        row("a dry tarmac tyre: deg at its side peak; slip at its braking peak", [t.side_peak()[1], t.brake_peak()[1]]),
        row("a dry tarmac tyre: deg at its greatest aligning moment over deg at its side peak", [aligning / t.side_peak()[1]]),
        row("a dry tarmac tyre: braking stiffness over the load", [t.at(0.0, -0.01)[1] / 0.01]),
        row(
            "a dry tarmac tyre at 4.8 kN: side left at 5 deg braking at 3/4 of its peak; at 8 deg at half; most braking at 8 deg",
            [
                side_left(&braked, 5.0, 0.75 * straight),
                side_left(&braked, 8.0, 0.5 * straight),
                most / straight,
            ],
        ),
        row("a dry tarmac tyre locked over its braking peak at 32; 64; 100 km/h", locked(DRY)),
        row("a dry tarmac tyre locked over its braking peak on wet tarmac at 32; 64; 100 km/h", locked(WET)),
        row("a dry tarmac tyre's braking peak at 50 km/h: damp over dry; damp over wet", [damp / dry, damp / wet]),
        row("a dry tarmac tyre: m rolled to 63 % of its side force at 1 deg", [t.relaxation()]),
        row(
            "a dry tarmac tyre: % more cornering stiffness for 50 kPa more at 4; 6.3 kN",
            [stiffer(4000.0), stiffer(6300.0)],
        ),
    ]
}

fn loose() -> Vec<Row> {
    let g = rig("rally-gravel-hard", GRAVEL);
    // Coutermarsh & Shoop give no depth for their stones: 25 mm is the guess the loose tyre was fitted to them at.
    let mut slow = g.clone().load(6700.0).kmh(5.4);
    slow.x.surface.soil_depth = [0.025; 2];
    let peak = slow.side();
    let (free, [sin, cos]) = (g.at(6.0, 0.0)[0], [6f32.to_radians().sin(), 6f32.to_radians().cos()]);
    let turning = (side_left(&g, 6.0, 0.57 * free) * cos - 0.57 * sin) / cos;
    let s = rig("rally-snow", SNOW);
    let ice = rig(TARMAC, ICE);
    let slide = ice.side_peak();
    vec![
        row(
            "a gravel tyre at walking pace on 25 mm of stones: side at 5; 10; 20 deg over its peak",
            [5.0, 10.0, 20.0].map(|deg| slow.at(deg, 0.0)[0] / peak),
        ),
        row("a gravel tyre at walking pace on 25 mm of stones: deg at 90 % of its side peak", [ninety(&slow)]),
        row(
            "a gravel tyre at walking pace on 25 mm of stones: locked over its side peak; over its driving peak",
            [slow.locked() / peak, slow.locked() / slow.drive()],
        ),
        row(
            "a gravel tyre from 2 to 6 kN: power of the load in its cornering stiffness",
            [power(&g, Rig::cornering_stiffness)],
        ),
        row("a gravel tyre at 6 deg: turning force left braking at 57 % of its side force", [turning]),
        row(
            "a studded tyre on packed snow: deg at 90 % of its side peak; slip at its braking peak",
            [ninety(&s.clone().load(6700.0)), s.brake_peak()[1]],
        ),
        row(
            "a studded tyre on packed snow: braking stiffness over the load; braking at slip 0.4 over slip 0.1",
            [s.at(0.0, -0.01)[1] / 0.01, s.at(0.0, -0.4)[1] / s.at(0.0, -0.1)[1]],
        ),
        row(
            "a dry tarmac tyre on ice: deg at its side peak; side at 20 deg over it; locked over its braking peak",
            [slide[1], ice.at(20.0, 0.0)[0] / slide[0], ice.locked() / ice.brake()],
        ),
    ]
}

pub fn measure() -> Vec<Row> {
    let mut rows = tarmac();
    rows.extend(loose());
    rows
}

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
const WET_GRAVEL: u32 = 51;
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
    let most = |deg| (0..=60).map(|i| braked.at(deg, i as f32 * -0.005)[1]).fold(0.0, f32::max) / straight;
    let locked = |tag| [32.0, 64.0, 100.0].map(|v| rig(TARMAC, tag).kmh(v)).map(|r| r.locked() / r.brake());
    let [dry, damp, wet] = [DRY, DAMP, WET].map(|tag| rig(TARMAC, tag).kmh(50.0).brake());
    let stiffer = |load: f32| {
        let at = |kpa| fitted(by_name(TARMAC).unwrap(), DRY, Some(kpa), None).load(load).cornering_stiffness();
        100.0 * (at(250.0) / at(200.0) - 1.0)
    };
    let aligning = |t: &Rig| highest((1..=90).map(|i| i as f32 * 0.1).map(|deg| [t.at(deg, 0.0)[2].abs(), deg]));
    let (deg, side_deg) = (aligning(&t)[1], t.side_peak()[1]);
    // The middle load of the slicks that Avon put on its drum.
    let laden = t.clone().load(4415.0);
    let most_side = laden.at(8.0, 0.0)[0];
    let arm = |[side, _, moment]: [f32; 3]| 1000.0 * moment.abs() / (side * laden.x.load);
    // The rig slips to the left, so its force points right, and a top leaned right (`camber_sin` under 0) leans into it.
    let leaned = |into: f32| {
        let mut lean = laden.clone();
        lean.x.camber_sin = -into * 3f32.to_radians().sin();
        lean.at(7.0, 0.0)[0]
    };
    let [light, heavy] = [2000.0, 6000.0].map(|n| aligning(&t.clone().load(n))[0]);
    vec![
        row(
            "a dry tarmac tyre from 2 to 6 kN: power of the load in its side peak; in its cornering stiffness",
            [power(&t, Rig::side), power(&t, Rig::cornering_stiffness)],
        ),
        row("a dry tarmac tyre: deg at its side peak; slip at its braking peak", [t.side_peak()[1], t.brake_peak()[1]]),
        row("a dry tarmac tyre: deg at its greatest aligning moment over deg at its side peak", [deg / side_deg]),
        row(
            "a dry tarmac tyre at 4.4 kN: side at 1; 3; 5 deg over 8 deg's",
            [1.0, 3.0, 5.0].map(|deg| laden.at(deg, 0.0)[0] / most_side),
        ),
        row(
            "a dry tarmac tyre at 4.4 kN: mm of aligning arm at 0.5 deg; of greatest moment over side at 8 deg",
            [arm(laden.at(0.5, 0.0)), 1000.0 * aligning(&laden)[0] / (most_side * laden.x.load)],
        ),
        row(
            "a dry tarmac tyre at 4.4 kN leaned 3 deg: side at 7 deg into the lean; away from it over upright",
            [1.0, -1.0].map(|into| leaned(into) / laden.at(7.0, 0.0)[0]),
        ),
        row(
            "a dry tarmac tyre from 2 to 6 kN: power of the load in its greatest aligning moment",
            [(heavy / light).ln() / 3f32.ln()],
        ),
        row("a dry tarmac tyre: braking stiffness over the load", [t.at(0.0, -0.01)[1] / 0.01]),
        row(
            "a dry tarmac tyre at 4.8 kN: side left at 5 deg braking at 3/4 of its peak; at 8 deg at half; most braking at 8 deg",
            [side_left(&braked, 5.0, 0.75 * straight), side_left(&braked, 8.0, 0.5 * straight), most(8.0)],
        ),
        row(
            "a dry tarmac tyre at 4.8 kN: side left at 5 deg braking at half its peak; most braking at 5 deg",
            [side_left(&braked, 5.0, 0.5 * straight), most(5.0)],
        ),
        row("a dry tarmac tyre: braking at slip 0.5 over its peak", [t.at(0.0, -0.5)[1] / t.brake()]),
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
    // Coutermarsh & Shoop give no depth for their stones, only ruts of 25-44 mm with their rims: 25 mm is our guess.
    let mut slow = g.clone().load(6700.0).kmh(5.4);
    slow.x.surface.soil_depth = [0.025; 2];
    let peak = slow.side();
    let thin = g.clone().load(2638.0).kmh(5.4);
    // Sato & Tajiri's slip (eqs. 1-2) is the rim's speed against the whole travel speed, not its part along the wheel: at
    // 20 deg a wheel at their zero is driven by 0.06.
    let at_theirs = |deg: f32, slip: f32| {
        let rim = if slip < 0.0 { 1.0 + slip } else { 1.0 / (1.0 - slip) };
        thin.at(deg, rim / libm::cosf(deg.to_radians()) - 1.0)[0]
    };
    let left = |slip| [5.0, 10.0, 20.0].map(|deg| at_theirs(deg, slip) / at_theirs(deg, 0.0));
    let (free, [sin, cos]) = (g.at(6.0, 0.0)[0], [6f32.to_radians().sin(), 6f32.to_radians().cos()]);
    let turning = (side_left(&g, 6.0, 0.57 * free) * cos - 0.57 * sin) / cos;
    let s = rig("rally-snow", SNOW);
    let mut deep = s.clone();
    deep.x.surface.soil_depth = [0.03; 2];
    let studs = rig("rally-snow", ICE);
    // An ABS works between slips of 0.1 and 0.2.
    let over_abs = |r: &Rig| r.clone().kmh(50.0).locked() / r.clone().kmh(50.0).at(0.0, -0.15)[1];
    let ice = rig(TARMAC, ICE);
    let slide = ice.side_peak();
    vec![
        row(
            "a gravel tyre at walking pace on 25 mm of stones: side at 5; 10; 20 deg over its peak",
            [5.0, 10.0, 20.0].map(|deg| slow.at(deg, 0.0)[0] / peak),
        ),
        row("a gravel tyre at walking pace on 25 mm of stones: deg at 90 % of its side peak", [ninety(&slow)]),
        row(
            "a gravel tyre at walking pace on 25 mm of stones: cornering stiffness over the load",
            [slow.cornering_stiffness()],
        ),
        row(
            "a gravel tyre at walking pace on 25 mm of stones: a locked wheel's side at 20; 30 deg over a rolling one's",
            [20.0, 30.0].map(|deg| slow.at(deg, -1.0)[0] / slow.at(deg, 0.0)[0]),
        ),
        row(
            "a gravel tyre at walking pace on thin gravel: side at 5; 10 deg over 20 deg's",
            [5.0, 10.0].map(|deg| thin.at(deg, 0.0)[0] / thin.at(20.0, 0.0)[0]),
        ),
        row(
            "a gravel tyre at walking pace on thin gravel: side left braking with the rim 0.2 under the travel speed at 5; 10; 20 deg",
            left(-0.2),
        ),
        row(
            "a gravel tyre at walking pace on thin gravel: side left driving with the travel speed 0.2 under the rim at 5; 10; 20 deg",
            left(0.2),
        ),
        row(
            "a gravel tyre on wet gravel at 72 km/h: deg at 90 % of its side peak",
            [ninety(&rig("rally-gravel-hard", WET_GRAVEL).kmh(72.0))],
        ),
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
            "a studded tyre on packed snow: cornering stiffness over the load; side at 17; 30 deg over its peak",
            [s.cornering_stiffness(), s.at(17.0, 0.0)[0] / s.side(), s.at(30.0, 0.0)[0] / s.side()],
        ),
        row(
            "a studded tyre on packed snow: braking peak at 6 kN over 2 kN",
            [s.clone().load(6000.0).brake() / s.clone().load(2000.0).brake()],
        ),
        row(
            "a studded tyre on 30 mm of loose snow over packed snow: side; braking",
            [deep.side() / s.side(), deep.brake() / s.brake()],
        ),
        row(
            "locked at 50 km/h over braking at slip 0.15: a gravel tyre on thin gravel; a studded tyre on packed snow",
            [over_abs(&g), over_abs(&s)],
        ),
        row(
            "a studded tyre on ice: deg at 90 % of its side peak; side at 20 deg over it; locked over its braking peak",
            [ninety(&studs), studs.at(20.0, 0.0)[0] / studs.side(), studs.locked() / studs.brake()],
        ),
        row(
            "a dry tarmac tyre on ice: cornering; braking stiffness over the load",
            [ice.cornering_stiffness(), ice.at(0.0, -0.01)[1] / 0.01],
        ),
        row(
            "a dry tarmac tyre on ice: slip at its braking peak; braking at slip 0.45 over it",
            [ice.brake_peak()[1], ice.at(0.0, -0.45)[1] / ice.brake()],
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

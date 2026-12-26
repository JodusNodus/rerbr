//! Rules that derive spec values a source does not give from values it does, each with its formula and its source.
//! They are plain functions of SI values, so any converter can use them. The constants are engineering rules of
//! thumb, not measurements of one car; the notes (`notes/ngp-fill.md` "Derived groups") give the evidence they were checked
//! against.

// ---- Frontal area ----------------------------------------------------------------------------------------------

/// The projection of a car's outline on the plane across it, as a grid of cells covered by at least one triangle.
///
/// The frontal area `A` of drag (`F = ½ ρ v² Cd A`) is the area of the body's silhouette seen from the front, the
/// tyres included (the usual definition of the reference area of a road vehicle). This measures it directly from
/// the model's triangles, so there is no width x height x fill factor to guess: a cell counts when its centre is
/// inside a triangle's projection, so features thinner than a cell are missed and the area is under-estimated by
/// the silhouette's perimeter x half a cell at most (0.5 cm over about 7 m: 0.04 m²).
pub struct Outline {
    cell: f64,
    origin: [f64; 2],
    width: usize,
    height: usize,
    covered: Vec<bool>,
}

impl Outline {
    /// A grid of `cell`-sized squares over `[min, max]` (the plane's two axes, m); what lies outside is not counted.
    pub fn new(min: [f64; 2], max: [f64; 2], cell: f64) -> Outline {
        let (width, height) = (((max[0] - min[0]) / cell).ceil() as usize, ((max[1] - min[1]) / cell).ceil() as usize);
        Outline { cell, origin: min, width, height, covered: vec![false; width * height] }
    }

    /// Marks the cells whose centres lie inside the triangle `t` (m, the plane's two axes).
    pub fn add(&mut self, t: [[f64; 2]; 3]) {
        let edge =
            |a: [f64; 2], b: [f64; 2], p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let area = edge(t[0], t[1], t[2]);
        if area == 0.0 {
            return;
        }
        let range = |axis: usize, n: usize| {
            let lo = t.iter().map(|p| p[axis]).fold(f64::MAX, f64::min);
            let hi = t.iter().map(|p| p[axis]).fold(f64::MIN, f64::max);
            let first = ((lo - self.origin[axis]) / self.cell - 0.5).ceil().max(0.0) as usize;
            let last = ((hi - self.origin[axis]) / self.cell - 0.5).floor();
            (first, if last < 0.0 { 0 } else { (last as usize + 1).min(n) })
        };
        let ((x0, x1), (y0, y1)) = (range(0, self.width), range(1, self.height));
        for y in y0..y1 {
            for x in x0..x1 {
                let p = [self.origin[0] + (x as f64 + 0.5) * self.cell, self.origin[1] + (y as f64 + 0.5) * self.cell];
                let w = [edge(t[1], t[2], p), edge(t[2], t[0], p), edge(t[0], t[1], p)];
                if w.iter().all(|v| *v * area >= 0.0) {
                    self.covered[y * self.width + x] = true;
                }
            }
        }
    }

    /// The covered area, m².
    pub fn area(&self) -> f64 {
        self.covered.iter().filter(|c| **c).count() as f64 * self.cell * self.cell
    }
}

// ---- Brake discs -----------------------------------------------------------------------------------------------

/// Outer diameter of a brake disc over the rim's diameter. Passenger-car pairings run 280 to 300 mm discs in 15 to 16
/// inch rims (0.72 to 0.74), 320 to 330 mm in 17 (0.74 to 0.76) and 345 to 355 in 18 (0.75 to 0.77), from the
/// manufacturers' brake-and-wheel fitment tables; 0.74 is their middle.
pub const DISC_TO_RIM: f64 = 0.75;
/// Inner radius of the friction ring over the outer radius (the disc's hat takes the rest): typical vented discs have
/// a 0.58 to 0.65 ring ratio (recalled, not checked against a source here).
pub const DISC_RING: f64 = 0.62;
/// The stop a disc is sized to absorb: from 200 km/h (m/s) to rest, as one stop with no cooling.
pub const DESIGN_SPEED: f64 = 200.0 / 3.6;
/// The temperature rise the design stop may cause in the disc, K (cast iron discs run to about 600 °C from ambient; a
/// choice, chosen so a 1.1 t car's front disc comes out at 5 to 7 kg).
pub const DESIGN_RISE: f64 = 200.0;
/// Specific heat of grey cast iron, J/(kg K) (textbook value, about 450 to 500).
pub const IRON_SPECIFIC_HEAT: f64 = 450.0;
/// Density of grey cast iron, kg/m³.
pub const IRON_DENSITY: f64 = 7200.0;
/// The friction ring's equivalent solid thickness bounds, m: a thin solid disc (8 mm) to a vented disc's material at
/// 32 mm overall (about 22 mm of iron).
pub const DISC_THICKNESS: [f64; 2] = [0.008, 0.032];

/// One brake disc's outer radius and mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    /// Outer radius of the friction ring, m.
    pub outer_radius: f64,
    /// Mass of one disc (the ring and its hat), kg.
    pub mass: f64,
}

/// The disc of an axle that takes `share` (0 to 1) of the braking, for a car of `car_mass` kg on rims of `rim_radius` m.
///
/// Radius: `DISC_TO_RIM x rim radius`. Mass: the heat the disc must absorb. A stop from `DESIGN_SPEED` dissipates
/// `½ M v²`; the axle takes `share` of it and each of its two discs half; the disc's temperature rise is `E / (m c)`,
/// so `m = share x M v² / (4 c ΔT)` for the allowed rise `DESIGN_RISE`. The mass is held between a thin solid ring
/// and a thick vented one of that radius (`DISC_THICKNESS`). The brake's torque enters through `share`: the car's
/// `max_torque` splits front and rear by `front_share`, and the energy follows the torque.
pub fn brake_disc(rim_radius: f64, car_mass: f64, share: f64) -> Disc {
    let outer_radius = DISC_TO_RIM * rim_radius;
    let ring = std::f64::consts::PI * outer_radius.powi(2) * (1.0 - DISC_RING.powi(2));
    let thermal = share * car_mass * DESIGN_SPEED.powi(2) / (4.0 * IRON_SPECIFIC_HEAT * DESIGN_RISE);
    let mass = thermal.clamp(IRON_DENSITY * ring * DISC_THICKNESS[0], IRON_DENSITY * ring * DISC_THICKNESS[1]);
    Disc { outer_radius, mass }
}

/// The front and rear discs of a car: `rim_radius` and the front share of the braking as the spec holds them.
pub fn brake_discs(rim_radius: [f64; 2], car_mass: f64, front_share: f64) -> [Disc; 2] {
    [brake_disc(rim_radius[0], car_mass, front_share), brake_disc(rim_radius[1], car_mass, 1.0 - front_share)]
}

// ---- Engine ----------------------------------------------------------------------------------------------------

/// Brake mean effective pressure at peak power for a naturally aspirated engine, Pa (12.6 bar: 100 N·m per litre). Road
/// engines make 10 to 13 bar and race engines 13 to 16; the 11 naturally aspirated cars of the AC install that state
/// their displacement come out at 89 N·m per litre at the median (`examples/displacement_check`), the project's engine
/// calibration falls back on 125 (`crates/rbr-engine` `calibrate.rs`), 100 is between.
pub const BMEP_NA: f64 = 100.0 * 4.0 * std::f64::consts::PI * 1000.0;
/// The same for a turbocharged engine, Pa (25.1 bar: 200 N·m per litre, the engine calibration's figure, which the 19
/// turbo cars that state a displacement confirm: the rule's median is 0.99 of the stated volume); the torque curve
/// already includes the boost.
pub const BMEP_TURBO: f64 = 200.0 * 4.0 * std::f64::consts::PI * 1000.0;

/// Displacement (m³) from the engine's peak power `power` (W) at `rpm`: a four-stroke makes `P = bmep V n / 2` with `n`
/// in revolutions per second, so `V = 2 P / (bmep n)`. The rev limit comes in through the rpm of peak power: an
/// engine that revs high makes the same power from less volume.
pub fn displacement_from_power(power: f64, rpm: f64, turbo: bool) -> f64 {
    let bmep = if turbo { BMEP_TURBO } else { BMEP_NA };
    2.0 * power / (bmep * rpm / 60.0)
}

/// Engine mass per litre of displacement, kg/L: a complete engine (block, head, internals, ancillaries, no fluids) is
/// about 70 kg per litre across 1.0 to 3.0 L passenger-car engines (a 1.0 L three-cylinder about 95 kg, a 2.0 L four
/// about 140, a 3.0 L six about 190, from memory of published engine weights, not checked here).
pub const ENGINE_KG_PER_LITRE: f64 = 70.0;

/// Engine mass (kg) from its displacement (m³).
pub fn engine_mass(displacement: f64) -> f64 {
    ENGINE_KG_PER_LITRE * displacement * 1000.0
}

// ---- Steering axis ---------------------------------------------------------------------------------------------

/// A front wheel's steering axis at rest: caster and kingpin inclination, rad, and scrub radius, m (the fields of
/// `parts::AxleGeometry`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteeringAxis {
    pub caster: f64,
    pub kingpin_inclination: f64,
    pub scrub_radius: f64,
}

/// The left wheel's steering axis from its hardpoints at rest (the core's frame: x forward, y left, z up): the line
/// from the lower ball joint to the upper ball joint (double wishbone) or the strut's top mount (strut), against the
/// contact patch's centre `contact` (its `z` the ground). Caster is the axis's lean back in side view, the kingpin
/// inclination its lean inboard (toward -y) in front view, the scrub radius the patch's centre outboard of where the
/// axis meets the ground. `None` without an upper point or with an axis lying flat.
pub fn steering_axis(h: &crate::Hardpoints, contact: crate::Point) -> Option<SteeringAxis> {
    let top = h.upper.map(|u| u.ball_joint).or(h.strut.map(|s| s.top))?;
    let bottom = h.lower_ball_joint;
    let d = [top[0] - bottom[0], top[1] - bottom[1], top[2] - bottom[2]];
    if d[2] <= 1e-6 {
        return None;
    }
    let ground_y = bottom[1] + d[1] * (contact[2] - bottom[2]) / d[2];
    Some(SteeringAxis {
        caster: libm::atan2(-d[0], d[2]),
        kingpin_inclination: libm::atan2(-d[1], d[2]),
        scrub_radius: contact[1] - ground_y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_outline_counts_its_cells() {
        let mut o = Outline::new([0.0, 0.0], [2.0, 2.0], 0.01);
        // 1.0 x 0.5 m as two triangles (either winding).
        o.add([[0.0, 0.0], [1.0, 0.0], [1.0, 0.5]]);
        o.add([[0.0, 0.0], [1.0, 0.5], [0.0, 0.5]]);
        assert!((o.area() - 0.5).abs() < 0.02, "{}", o.area());
        // The same area again changes nothing; a triangle outside the grid is ignored.
        o.add([[1.0, 0.5], [1.0, 0.0], [0.0, 0.0]]);
        o.add([[5.0, 5.0], [6.0, 5.0], [6.0, 6.0]]);
        assert!((o.area() - 0.5).abs() < 0.02);
    }

    #[test]
    fn a_disc_follows_the_rim_and_the_stop_energy() {
        // 17 inch rim (radius 0.2159 m), 1100 kg car, 60 % of the braking on the front: 324 mm disc, a few kg.
        let d = brake_disc(0.2159, 1100.0, 0.6);
        assert!((d.outer_radius * 2.0 - 0.3239).abs() < 0.001, "{d:?}");
        let thermal = 0.6 * 1100.0 * DESIGN_SPEED.powi(2) / (4.0 * 450.0 * 200.0);
        assert!((d.mass - thermal).abs() < 1e-9 && (4.0..9.0).contains(&d.mass), "{d:?}");
        // The rear takes less: a lighter disc; a tiny share is held at a thin ring.
        let [f, r] = brake_discs([0.2159; 2], 1100.0, 0.6);
        assert!(r.mass < f.mass);
        assert!(brake_disc(0.2159, 1100.0, 0.0).mass > 0.5);
    }

    #[test]
    fn displacement_and_mass_follow_the_rules() {
        // 2.0 L NA: 100 N·m per litre is 200 N·m at 4500 rpm, 94.2 kW; the same power from a turbo is 1.0 L.
        let p = 200.0 * 4500.0 * std::f64::consts::TAU / 60.0;
        assert!((displacement_from_power(p, 4500.0, false) - 0.002).abs() < 1e-6);
        assert!((displacement_from_power(p, 4500.0, true) - 0.001).abs() < 1e-6);
        assert!((engine_mass(0.002) - 140.0).abs() < 1e-9);
    }

    #[test]
    fn a_strut_s_axis_gives_caster_kingpin_and_scrub() {
        use crate::{Hardpoints, Strut, TrackRod};
        // Left wheel, contact at y 0.75 on the ground: ball joint 0.04 m inboard of it and 0.12 m up, top mount
        // 0.65 m over the joint, 0.15 m further in and 0.04 m back.
        let h = Hardpoints {
            lower_pivots: [[0.1, 0.4, 0.1], [-0.2, 0.4, 0.1]],
            lower_ball_joint: [0.0, 0.71, 0.12],
            upper: None,
            strut: Some(Strut { top: [-0.04, 0.56, 0.77], bottom: [0.0, 0.66, 0.35] }),
            track_rod: TrackRod { inner: [-0.1, 0.3, 0.2], outer: [-0.12, 0.68, 0.2] },
        };
        let a = steering_axis(&h, [0.0, 0.75, 0.0]).unwrap();
        assert!((a.caster - (0.04f64).atan2(0.65)).abs() < 1e-12, "{a:?}");
        assert!((a.kingpin_inclination - (0.15f64).atan2(0.65)).abs() < 1e-12, "{a:?}");
        // The axis meets the ground at y 0.71 + 0.15 x 0.12 / 0.65 = 0.7377: 12.3 mm inboard of the patch.
        assert!((a.scrub_radius - (0.75 - (0.71 + 0.15 * 0.12 / 0.65))).abs() < 1e-12, "{a:?}");
        assert!(steering_axis(&Hardpoints { strut: None, ..h }, [0.0, 0.75, 0.0]).is_none());
    }
}

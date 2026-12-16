//! Brake discs' heat and the pad's fade (`notes/ac-physics-powertrain-review.md` item 1): each disc a lumped
//! temperature, heated by the brake torque times the wheel's speed, cooled by convection growing with the car's
//! speed and a radiation term, and the pad's friction a published curve of that temperature. Pure functions and
//! one small state; the evidence per constant is in `notes/vehicle-dynamics-evidence.md` "Brakes".

/// The air's temperature, °C: the contract carries none (a guess: a mild stage day; ISA's sea level is 15).
pub const AMBIENT_C: f32 = 20.0;
/// The discs' temperature at the start, °C: the middle of Brembo's best range for its WRC discs, 450-550 °C, where the pad's friction
/// is the spec's. A guess; a car arriving cold (a liaison with no braking) would start at `AMBIENT_C` and its first
/// stops would be weaker by the curve's cold side (a product decision).
pub const START_C: f32 = 500.0;

/// Grey cast iron's density, kg/m³ (FC250 brake iron, 7220 in published thermal studies).
const IRON_DENSITY: f32 = 7220.0;
/// The ring's inner radius over its outer: AP Racing's CP4542 355 mm disc has a 244 mm eye (`msmotorsport-ap-cp4542-355x32-disc`).
const INNER_OVER_OUTER: f32 = 0.65;
/// A vented disc's mean metal thickness, m, where the spec has no mass: the thickness less the vanes' air gap (that
/// same disc: 32 mm with a 17.5 mm gap, 7.3 kg with its hat, which this ring and thickness give within 20 %).
const MEAN_THICKNESS: f32 = 0.0145;
/// Air at 20-60 °C: conductivity W/m/K and kinematic viscosity m²/s (textbook values).
const AIR_K: f32 = 0.0263;
const AIR_NU: f32 = 1.6e-5;
/// Natural convection's floor, W/m²K (standing air on a hot plate: 5-25).
const H_NATURAL: f32 = 10.0;
/// A cast iron disc's emissivity: measured between 0.15 and 0.9 with the surface (`mdpi-2020-disc-brakes-aero-thermal`).
const EMISSIVITY: f32 = 0.5;
const STEFAN_BOLTZMANN: f32 = 5.670_374e-8;

/// The pad's friction against disc temperature, as a share of the spec's `pad_friction`, taken as the maker's
/// figure: Ferodo states one average mu over a compound's working window (DS3000 0.48 over 200-650 °C, DS2500 and
/// DSUNO over 200-750). `(°C, share)`. Inside the window the curve is flat (the charts' rise inside it, DS3000 0.39 at
/// 150 °C to 0.51 at 500-600, is the average's spread). Below it the pad is cold: 0.81 at 150 °C (DS3000's 0.39 over
/// its 0.48 average), 0.65 at 20 °C (a road pad is at half its peak at room temperature,
/// `mdpi-2023-brake-pad-temperature-friction`; the rally pads' chart does not go there). The window ends at 700 °C, the
/// middle of the rally compounds' published ends (DS3000 650, DS2500, DS1.11 and DSUNO 750; DS3000 reads 1.03 and DS2500
/// 0.90 of their averages at 700); past it the fade is a guess (no chart goes further; Brembo calls discs past
/// 600-700 °C critical). Grades: window C, cold at 150 °C C, 20 °C and past 700 °C G.
const PAD_CURVE: [(f32, f32); 7] =
    [(20.0, 0.65), (150.0, 0.81), (200.0, 1.0), (700.0, 1.0), (800.0, 0.85), (900.0, 0.65), (1000.0, 0.45)];

/// The pad's friction share at a disc temperature (the curve, held flat past its ends).
pub fn pad_mu_scale(temp_c: f32) -> f32 {
    let first = PAD_CURVE[0];
    let last = PAD_CURVE[PAD_CURVE.len() - 1];
    if temp_c <= first.0 {
        return first.1;
    }
    for w in PAD_CURVE.windows(2) {
        if temp_c <= w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * (temp_c - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    last.1
}

/// Grey cast iron's specific heat, J/kg/K: 438.7 at 20 °C and 471.8 at 250 °C (measured, linear between, and the
/// same slope beyond: about 520 at 600 °C, in line with the 500-600 the handbooks give).
pub fn iron_specific_heat(temp_c: f32) -> f32 {
    438.7 + (471.8 - 438.7) / 230.0 * (temp_c - 20.0)
}

/// A disc of the car: its geometry and temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    /// Temperature, °C.
    pub temp: f32,
    mass: f32,
    radius: f32,
    /// The cooling surface, m²: both faces of the ring and its edge.
    area: f32,
}

impl Disc {
    /// A disc of outer radius `radius` (m) and `mass` kg (`None`: the ring's iron at `MEAN_THICKNESS`; the vanes' own surface is not counted in the cooling, a low guess) at `temp`.
    pub fn new(radius: f32, mass: Option<f32>, temp: f32) -> Disc {
        let ring = std::f32::consts::PI * radius * radius * (1.0 - INNER_OVER_OUTER * INNER_OVER_OUTER);
        let mass = mass.filter(|m| m.is_finite() && *m > 0.5).unwrap_or(ring * MEAN_THICKNESS * IRON_DENSITY);
        let edge = std::f32::consts::TAU * radius * MEAN_THICKNESS;
        Disc { temp, mass, radius, area: 2.0 * ring + edge }
    }

    /// The pad's friction share at this temperature.
    pub fn mu_scale(&self) -> f32 {
        pad_mu_scale(self.temp)
    }

    /// Convection's coefficient at the car's speed `speed` (m/s), W/m²K: Limpert's `h = 0.04 k/D Re^0.8` for an
    /// unvented disc in the flow of the car's speed over its diameter, not under natural convection's floor.
    pub fn convection(&self, speed: f32) -> f32 {
        let d = 2.0 * self.radius;
        let re = speed.abs() * d / AIR_NU;
        (0.04 * AIR_K / d * re.powf(0.8)).max(H_NATURAL)
    }

    /// One step of `dt`: the disc takes the brake's work `torque · |omega|` and gives its heat to the air at
    /// `ambient` by convection at `speed` and by radiation.
    pub fn step(&mut self, dt: f32, torque: f32, omega: f32, speed: f32, ambient: f32) {
        let heat = torque.abs() * omega.abs();
        let kelvin = |c: f32| c + 273.15;
        let radiation = EMISSIVITY * STEFAN_BOLTZMANN * (kelvin(self.temp).powi(4) - kelvin(ambient).powi(4));
        let convection = self.convection(speed) * (self.temp - ambient);
        let cooling = self.area * (convection + radiation);
        self.temp += (heat - cooling) * dt / (self.mass * iron_specific_heat(self.temp));
    }

    /// Mass, kg.
    pub fn mass(&self) -> f32 {
        self.mass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_stop_heats_by_the_energy_balance() {
        // 1000 N·m at 100 rad/s for 2 s into a 5 kg disc standing still: 200 kJ less the little it loses.
        let mut d = Disc::new(0.15, Some(5.0), 20.0);
        let (dt, n) = (0.001, 2000);
        for _ in 0..n {
            d.step(dt, 1000.0, 100.0, 0.0, 20.0);
        }
        // The same without cooling, by the specific heat's integral.
        let mut e = 0.0;
        let mut t = 20.0f32;
        while e < 200_000.0 {
            let de = 5.0 * iron_specific_heat(t) * 0.01;
            e += de;
            t += 0.01;
        }
        assert!((d.temp - t).abs() < 0.04 * (t - 20.0), "got {} want about {t}", d.temp);
        assert!(d.temp < t, "the disc loses heat to the air meanwhile");
    }

    #[test]
    fn a_hot_disc_cools_toward_ambient_faster_at_speed() {
        let run = |speed: f32| {
            let mut d = Disc::new(0.15, Some(5.0), 500.0);
            for _ in 0..60_000 {
                d.step(0.005, 0.0, 0.0, speed, 20.0);
            }
            d.temp
        };
        let (still, fast) = (run(0.0), run(30.0));
        assert!(fast < still && still < 500.0, "still {still} fast {fast}");
        assert!(fast > 20.0, "never below the air: {fast}");
    }

    #[test]
    fn pad_friction_follows_the_curve() {
        assert_eq!(pad_mu_scale(-40.0), 0.65);
        assert_eq!(pad_mu_scale(150.0), 0.81);
        assert!((pad_mu_scale(175.0) - 0.905).abs() < 1e-6);
        assert_eq!(pad_mu_scale(450.0), 1.0);
        assert_eq!(pad_mu_scale(700.0), 1.0);
        assert!((pad_mu_scale(750.0) - 0.925).abs() < 1e-6);
        assert!((pad_mu_scale(900.0) - 0.65).abs() < 1e-6);
        assert_eq!(pad_mu_scale(2000.0), 0.45);
    }

    #[test]
    fn convection_is_the_published_size() {
        // Published: about 58-60 W/m²K at 60 km/h (a combined analytical model and a CFD run of a 0.044 m² disc).
        let d = Disc::new(0.15, None, 20.0);
        let h = d.convection(60.0 / 3.6);
        assert!((50.0..110.0).contains(&h), "h = {h}");
    }

    #[test]
    fn a_missing_mass_comes_from_the_ring() {
        let m = Disc::new(0.185, None, 20.0).mass();
        assert!((5.0..8.0).contains(&m), "{m}");
    }
}

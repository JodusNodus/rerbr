//! The International Roughness Index of a longitudinal profile: the golden car (a quarter car, Sayers 1995: sprung mass
//! 1, tyre spring `K1` 653 s^-2, suspension spring `K2` 63.3 s^-2, damper `C` 6 s^-1, unsprung mass ratio `MU` 0.15) driven
//! over the profile at 80 km/h, the suspension stroke's speed summed over the distance. The profile is first averaged
//! over a 250 mm base, the tyre's envelope. Metres of stroke per kilometre.

/// Golden car constants (per unit sprung mass).
const K1: f64 = 653.;
const K2: f64 = 63.3;
const C: f64 = 6.;
const MU: f64 = 0.15;
/// Speed of the simulation, m/s.
pub const SPEED: f64 = 80. / 3.6;
/// The profile is averaged over this base, metres.
const BASE: f64 = 0.25;
/// The initial speeds are the slope over this far, metres.
const WARM: f64 = 11.;

fn derivative(x: [f64; 4], y: f64) -> [f64; 4] {
    let stroke = x[0] - x[2];
    let rate = x[1] - x[3];
    [x[1], -C * rate - K2 * stroke, x[3], (C * rate + K2 * stroke - K1 * (x[2] - y)) / MU]
}

/// IRI in m/km of `profile` (heights in metres every `step` metres, at most 0.1 m): 0 for a profile shorter than
/// the 11 m the car needs to settle plus a little.
pub fn iri(profile: &[f64], step: f64) -> f64 {
    let window = ((BASE / step).round() as usize).max(1);
    if profile.len() < window + (WARM / step) as usize + 10 {
        return 0.;
    }
    // Moving average over the base (a running sum).
    let mut sum = 0.;
    let smooth: Vec<f64> = (0..profile.len())
        .map(|i| {
            sum += profile[i];
            if i >= window {
                sum -= profile[i - window];
            }
            sum / window.min(i + 1) as f64
        })
        .collect();
    let warm = (WARM / step) as usize;
    let slope = (smooth[warm] - smooth[0]) / (warm as f64 * step) * SPEED;
    let mut x = [smooth[0], slope, smooth[0], slope];
    let dt = step / SPEED;
    let (mut total, mut count) = (0., 0usize);
    for (n, pair) in smooth.windows(2).enumerate() {
        // RK4 over one sample, the road height interpolated.
        let (y0, y1) = (pair[0], pair[1]);
        let add = |a: [f64; 4], b: [f64; 4], h: f64| [0, 1, 2, 3].map(|k| a[k] + b[k] * h);
        let k1 = derivative(x, y0);
        let k2 = derivative(add(x, k1, dt / 2.), (y0 + y1) / 2.);
        let k3 = derivative(add(x, k2, dt / 2.), (y0 + y1) / 2.);
        let k4 = derivative(add(x, k3, dt), y1);
        for k in 0..4 {
            x[k] += dt / 6. * (k1[k] + 2. * k2[k] + 2. * k3[k] + k4[k]);
        }
        if n >= warm {
            total += (x[1] - x[3]).abs();
            count += 1;
        }
    }
    // Mean stroke speed per unit speed is the stroke per metre; the profile's first 11 m only settle the car.
    if count == 0 {
        return 0.;
    }
    total / count as f64 / SPEED * 1000.
}

/// IRI of a sine of amplitude `amplitude` and wavelength `wavelength` metres, from the car's transfer function
/// (the mean of a rectified sine is 2/pi of its peak), after the 250 mm average's loss.
pub fn sine(amplitude: f64, wavelength: f64) -> f64 {
    use std::f64::consts::PI;
    let w = 2. * PI * SPEED / wavelength;
    // D/Y = -K1 / (MU (s^2 + C s + K2) + (C s + K2) + K1 ((C s + K2) / s^2 + 1)), s = jw.
    let c = |re: f64, im: f64| (re, im);
    let mul = |a: (f64, f64), b: (f64, f64)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
    let div = |a: (f64, f64), b: (f64, f64)| {
        let d = b.0 * b.0 + b.1 * b.1;
        ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
    };
    let s = c(0., w);
    let s2 = mul(s, s);
    let cs_k2 = (C * s.0 + K2, C * s.1);
    let poly = (s2.0 + cs_k2.0, s2.1 + cs_k2.1);
    let ratio = div(cs_k2, s2);
    let den = (MU * poly.0 + cs_k2.0 + K1 * (ratio.0 + 1.), MU * poly.1 + cs_k2.1 + K1 * ratio.1);
    let gain = div(c(-K1, 0.), den);
    let rate = w * amplitude * gain.0.hypot(gain.1);
    let loss = {
        let x = PI * BASE / wavelength;
        x.sin() / x
    };
    2. / PI * rate * loss / SPEED * 1000.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_road_and_a_constant_grade_have_no_roughness() {
        let flat = vec![3.; 4000];
        assert!(iri(&flat, 0.05) < 1e-6);
        let ramp: Vec<f64> = (0..4000).map(|i| i as f64 * 0.05 * 0.08).collect();
        assert!(iri(&ramp, 0.05) < 0.05, "{}", iri(&ramp, 0.05));
    }

    #[test]
    fn a_sine_reads_what_the_transfer_function_says() {
        for wavelength in [2.5, 6., 12., 20.] {
            let amplitude = 0.004;
            let profile: Vec<f64> = (0..20000)
                .map(|i| amplitude * (2. * std::f64::consts::PI * i as f64 * 0.05 / wavelength).sin())
                .collect();
            let (run, theory) = (iri(&profile, 0.05), sine(amplitude, wavelength));
            assert!((run / theory - 1.).abs() < 0.04, "{wavelength} m: {run} against {theory}");
        }
    }

    #[test]
    fn the_index_scales_with_the_amplitude() {
        let make = |a: f64| -> Vec<f64> { (0..8000).map(|i| a * (i as f64 * 0.05 / 1.7).sin()).collect() };
        let (one, two) = (iri(&make(0.002), 0.05), iri(&make(0.004), 0.05));
        assert!((two / one - 2.).abs() < 1e-6);
    }
}

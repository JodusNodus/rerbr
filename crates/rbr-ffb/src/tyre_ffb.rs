//! Force feedback from the front tyres (ours; `notes/ngp.md` "Force feedback"): the mechanical trail traces and
//! our physical car take, and the physical car's torque in the curve's units. NGP's car's version, which reads its
//! tyres after the step, is `rbr-standalone`'s `ngp_ffb`.

/// The mechanical trail, m, set to match AC EVO's torque by front slip angle on the r40 circle (`notes/ngp.md`):
/// shorter than its fit's 36-45 mm, as our tyres' pneumatic trail is shorter. `--trace-wheels` takes it.
pub const SUGGESTED_TRAIL: f32 = 0.025;

/// Our physical car's steering torque from its front tyres (`--physics physical`, the only force feedback that car
/// has; `notes/physical-car.md` decision 9): the car's own read, `SteerRead`'s column torque,
/// each front tyre's force and aligning moment about that wheel's steering line (its trail, scrub radius and the
/// caster/KPI lever of its load come from the car's geometry; the tyre's parts fade below 1 m/s of contact speed),
/// times the `scale` that puts it in the curve's units. Positive turns the wheel right, so a left turn's torque is
/// positive (centring).
pub fn physical_torque(steering_torque: f32, scale: f32) -> f32 {
    steering_torque * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_physical_torque_is_the_cars_column_torque_scaled() {
        assert_eq!(physical_torque(2.5, 2.0), 5.0);
        assert_eq!(physical_torque(-2.5, 1.0), -2.5);
    }
}

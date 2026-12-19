//! The physical car's force feedback: the wheel's torque from the front tyres and the road's texture, in NGP's
//! units, and the steering axis's levers it takes them from.

use rerbr_car_contract::{CarPhysics, WheelRead, WorldQuery};

use super::car::Physical;

/// The force feedback's scale on the column torque ([`rbr_ffb::tyre_ffb::physical_torque`]'s `scale` over the car's
/// `SteerRead`, N m): puts our car's torque in the units NGP's curve and the car's sensitivity take. Matched on tarmac
/// against NGP's own geometry levers (Fiesta Rally2, S 105, headless autopilot over 10 m/s, 2026-12-16, torque per g of
/// lateral acceleration at 0.2-0.5 g, `notes/physical-car.md` "Force feedback"): RSF 107 322 against 324, RSF 117 299
/// against 354. The torque is now the car's geometry's (its caster, scrub and KPI), so a car with little caster, the
/// Golf's 1.5 degrees, is lighter by its own geometry, not by this scale. Gravel is lighter (RSF 101: 227 against 306):
/// our loose tyre's own physics, left as it is; the per-surface sensitivity is the knob for a heavier gravel wheel.
const FFB_SCALE: f32 = 1.0;

/// The force feedback's level (S), a presentation scale on the tyres' column torque, the same for every car and
/// surface, on top of [`FFB_SCALE`] and the car's own sensitivity: the wheel a driver feels is `S` times the car's own
/// torque before NGP's curve. Chosen to match the strength of the reference (NGP and the experimental physics with
/// `--ffb-tyres`, wheel linearity 100, the user's strength 1), over the Golf, the Fiesta Rally2 and the Porsche 911 SC RS
/// on the pads' ramps and the autopilot's stage drives (2026-12-19): the stage drives want 1.08 (force rms and corner
/// force), the pads' peaks 1.25, so 1.15 sits between them with no more saturation than the reference.
/// `notes/physical-car.md` "Force feedback against the reference" has the candidates and the table. Not physics: it
/// moves no motion and does not touch NGP's or the experimental force, and the road's texture (already in NGP's
/// units) is not scaled by it.
const FFB_LEVEL: f32 = 1.15;

/// The force feedback from our car's tyres (decision 9: the only one it has): the texture's gain on the column
/// torque (the steering factor) and NGP's curve's sensitivity for the car (the boot's
/// setup word after `--ffb-sensitivity`, read once).
#[derive(Clone, Copy, Debug)]
pub struct Ffb {
    pub gain: f32,
    pub sensitivity: f32,
    /// The front axle's steering axis for the road's texture ([`Axis`]).
    pub axis: Axis,
}

/// The front axle's steering axis as the road's texture needs it: the lever (m) of a front tyre's vertical force about
/// it, for the left wheel (the right's is the mirror), and the tyre's vertical stiffness (N/m). The car's own forces
/// through the levers are the steering read's ([`rerbr_car_contract::SteerRead`]); the texture only adds the sub-mesh
/// road profile's load change through the vertical one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// The moment about the axis (up) per newton of the vertical force at the patch: the lean's jacking arm, `-(caster * scrub + kingpin * caster trail)`
    /// for small angles.
    pub vertical: f32,
    pub stiffness: f32,
}

/// The tyre's vertical stiffness the road's texture takes where the spec states none, N/m (a road tyre's 190-260 kN/m,
/// `notes/vehicle-dynamics-evidence.md`).
const VERTICAL_STIFFNESS: f32 = 200_000.0;
/// The tyre's loaded radius the axis's caster trail takes where the spec states none, m.
const LOADED_RADIUS: f64 = 0.30;

impl Axis {
    /// The axis of `spec`'s left front wheel: the line from the strut's lower ball joint to its top mount against the
    /// patch under the hub at the init pose (the levers are the unit forces' moments about it), else the stated
    /// caster, kingpin inclination and scrub radius (small angles; the figures it leaves out are zero).
    pub fn of(spec: &rbr_car_spec::car::Car) -> Axis {
        let stiffness = spec.tyres[0].vertical_stiffness.map_or(VERTICAL_STIFFNESS, |k| k as f32);
        let strut = &spec.suspension[0];
        let choice = strut.top_mount_choice.map_or(0, |c| c.max(0.0) as usize);
        let points = strut.at_init.as_ref().zip(strut.top_mounts.get(choice));
        if let Some((init, top)) = points.filter(|(init, _)| init.lower_ball_joint.is_some()) {
            let ball = init.lower_ball_joint.unwrap_or_default();
            let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let cross = |a: [f64; 3], b: [f64; 3]| {
                [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
            };
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let up = sub(*top, ball);
            let length = dot(up, up).sqrt();
            if up[2] > 0.0 && length > 0.0 {
                let k = up.map(|x| x / length);
                let r = sub([init.hub[0], init.hub[1], init.contact[2]], ball);
                let lever = |force: [f64; 3]| dot(k, cross(r, force)) as f32;
                return Axis { vertical: lever([0.0, 0.0, 1.0]), stiffness };
            }
        }
        let g = &spec.axle_geometry[0];
        let (caster, kingpin, scrub) =
            (g.caster.unwrap_or(0.0), g.kingpin_inclination.unwrap_or(0.0), g.scrub_radius.unwrap_or(0.0));
        let radius = spec.tyres[0].radius.unwrap_or(LOADED_RADIUS);
        Axis { vertical: -(caster.tan() * scrub + kingpin.tan() * radius * caster.tan()) as f32, stiffness }
    }
}

impl Ffb {
    /// The force feedback for the car built from `spec`: the texture's steering factor (`rack_travel_per_turn` over the steering arm), and the car's sensitivity (the curve's `S` after the player's percentage for the surface, [`Rest`]).
    pub fn of(spec: &rbr_car_spec::car::Car, rest: &super::Rest) -> Ffb {
        let per_turn = spec.steering.rack_travel_per_turn.unwrap_or(0.0).abs() as f32;
        if per_turn == 0.0 {
            eprintln!("rbr-standalone: {}: no rack travel per turn in the spec, so no wheel force", spec.name);
        }
        Ffb {
            gain: per_turn / rerbr_car_physics::defaults::STEERING_ARM,
            sensitivity: rest.sensitivity,
            axis: Axis::of(spec),
        }
    }
}

impl Physical {
    /// The force feedback from the tyres from here on.
    pub fn set_ffb(&mut self, ffb: Ffb) {
        self.ffb = Some(ffb);
    }

    /// The road's texture at `weight` (`--ffb-surface`; the pause menu's FORCE) from here on, or none.
    pub fn set_texture(&mut self, weight: Option<f32>) {
        self.texture = weight.map(rbr_ffb::surface_ffb::Texture::new);
    }

    /// Folds the step just taken into the road's texture: the synthetic sub-mesh profile's vertical force change at the
    /// surface's class about the steering axes, through [`rbr_ffb::surface_ffb`]'s filters, in NGP's torque units. The
    /// mesh term (the tyres' own forces through the levers, which NGP's texture adds because its torque filter drops
    /// them) is not added: the car's steering read already carries them unfiltered.
    pub(super) fn fold_texture(&self, dt: f32, world: &dyn WorldQuery) {
        use rbr_ffb::surface_ffb::{self, CarInputs, Step};
        let (Some(texture), Some(ffb)) = (&self.texture, self.ffb) else { return };
        // The car's ground already carries the road's roughness (`Car::set_road_roughness`): its loads and forces reach
        // the steering through the car, so the synthetic profile would count it twice.
        if self.car.road_roughness() > 0.0 {
            return;
        }
        let pose = self.car.pose();
        let wheels = self.car.wheels();
        // Each grounded front wheel with its side (+1 left): the moment about body up of a unit force along its
        // vertical force, and its surface class.
        let fronts: Vec<(usize, f32, u32, &WheelRead)> = wheels[..2]
            .iter()
            .enumerate()
            .filter(|(_, w)| w.on_ground)
            .map(|(k, w)| (k, if k == 0 { 1.0 } else { -1.0 }, w.surface.map_or(0, |tag| world.surface(tag).class), w))
            .collect();
        let synthetic = |s: f64| -> f32 {
            fronts
                .iter()
                .map(|(k, side, class, w)| {
                    let g0 = surface_ffb::roughness([*class; 2], 0.0, 0.0);
                    let change =
                        surface_ffb::force_change(ffb.axis.stiffness, surface_ffb::elevation(g0, s, *k), w.load);
                    side * ffb.axis.vertical * change
                })
                .sum()
        };
        let forward: f32 = pose.velocity.iter().zip(pose.forward()).map(|(v, f)| v * f).sum();
        let car = CarInputs { max_torque: ffb.sensitivity, forward_speed: forward };
        // The column torque's sign, with NGP's units' scale (the road profile's calibration: `FFB_SCALE` is the tyres').
        texture.step(Step { mesh: 0.0, synthetic: &|s| -ffb.gain * synthetic(s) }, car, dt);
    }

    /// The force the wheel gets, in [-1, 1] before the player's settings: the front tyres' torque
    /// ([`rbr_ffb::tyre_ffb::physical_torque`]) and the road's texture through NGP's curve at the car's sensitivity; 0 without
    /// [`Physical::set_ffb`].
    pub fn wheel_force(&self) -> f32 {
        let Some(ffb) = self.ffb else { return 0.0 };
        rbr_physics::car_body::ffb_curve::curve(self.wheel_torque(), false, ffb.sensitivity)
    }

    /// The road's texture torque before the curve (0 without it).
    pub fn texture_torque(&self) -> f32 {
        self.texture.as_ref().map_or(0.0, rbr_ffb::surface_ffb::Texture::torque)
    }

    /// The front tyres' torque and the road's texture before the curve, in its units (0 without
    /// [`Physical::set_ffb`]).
    pub fn wheel_torque(&self) -> f32 {
        let texture = self.texture_torque();
        self.ffb.map_or(0.0, |_| column_torque(self.car.steering().steering_torque, texture))
    }
}

/// The wheel's torque before NGP's curve: the car's column torque in NGP's units at the force feedback's level
/// ([`FFB_LEVEL`]), plus the road's texture as it is.
fn column_torque(steering_torque: f32, texture: f32) -> f32 {
    rbr_ffb::tyre_ffb::physical_torque(steering_torque, FFB_SCALE * FFB_LEVEL) + texture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_scales_the_tyres_torque_and_not_the_texture() {
        for t in [-80.0_f32, -3.0, 0.0, 12.5, 250.0] {
            assert_eq!(column_torque(t, 0.0), t * FFB_SCALE * FFB_LEVEL);
            assert_eq!(column_torque(t, 7.0), t * FFB_SCALE * FFB_LEVEL + 7.0);
        }
    }
}

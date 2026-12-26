//! `--steer-breakdown FILE` (ours, research tooling; `notes/ngp.md` "Force feedback"): what NGP's steering torque is
//! made of over a recorded drive, a CSV row per physics step. Each steered wheel's add to the car's torque sum
//! (`rbr_physics::wheel::layout::SteerTorque`, kept by the runner at the wheel step's `AddADC`) is split by the force or
//! moment that makes it ([`parts`]). Reads the physics memory, never writes it.
//!
//! The first line, `#`, holds the car's `SteeringRackRatio` and force-feedback sensitivity `S`. Columns: `pre` (the
//! frame's), `sub` (the step in the frame), `speed` (m/s, after the frame), `throttle`, `brake`, `handbrake`,
//! `steering` (the step's control; empty from the autopilot), `sum` (the car's torque sum after the frame, on the
//! frame's last step only), `tyres` (`tyre_ffb::torque` at its suggested trail, after the frame, last step only),
//! `levers` (`tyre_ffb::geometry_torque`, the same with each wheel's own trail, last step only), `yaw`
//! (the car's angular velocity about the world vertical, rad/s), `forward` (its forward speed, m/s) and `texture`
//! (`surface_ffb::Texture` at weight 1, in the sum's units times the rack ratio), then for each of the four tyres `tK_`
//! (`K` the wheel's place in the car, the front pair first): `alpha` (the slip angle, degrees, `atan2` of the contact's
//! lateral and longitudinal velocity, in its own, mirrored, frame), `fy`, `fz` (N, the tyre's lateral and normal
//! force), `slide` (the sliding model's weight), `fx` (N, the tyre's longitudinal force), `kappa` (the slip ratio: the
//! slip velocity along the rolling axis over the contact's longitudinal speed, at least 1 m/s; ±1 locked), `phase` (the
//! slip phase: 1 at the friction peak, 2 sliding), `trail` (the pneumatic trail, m), `class` (the surface class the
//! wheel's blend weighs most, `wheel::layout::surface_classes`), `mu` (the surface's static friction) and `soil` (its
//! loose soil's thickness), empty off the ground (all last step only), then for each steered wheel `wN_`: `fx`, `fy`,
//! `fz` (N, the hub's force along the contact's axes), `lateral`, `longitudinal`, `vertical`, `aligning` (the parts,
//! which add up to `added`), `added` and `gain` (`inv_arm * inv_rack`). A wheel off the ground has `added` and `gain`
//! only. The parts are in the sum's units: times the rack ratio they are the torque NGP's filter takes.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use rbr_gameplay::control::CarControl;
use rbr_physics::wheel::layout::SteerTorque;

use crate::ngp_ffb::steer_parts::{parts, steps};
use rbr_ffb::surface_ffb::Texture;

/// An open breakdown.
pub struct SteerLog {
    file: BufWriter<File>,
    path: String,
    /// The steered wheels the header named, once a frame has stepped.
    wheels: Option<Vec<u32>>,
    /// The road's texture at weight 1, fed every frame.
    texture: Texture,
    /// The step's length, s.
    dt: f32,
}

impl SteerLog {
    pub fn create(path: &Path, dt: f32) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(SteerLog {
            file: BufWriter::new(file),
            path: path.display().to_string(),
            wheels: None,
            texture: Texture::new(1.0),
            dt,
        })
    }

    /// The rows of the frame `pre` whose steps kept `torques`, with each step's control `controls` (by step).
    pub fn frame(
        &mut self,
        runner: &rbr_physics::step::runner::Runner,
        pre: u32,
        torques: &[SteerTorque],
        controls: &[Option<CarControl>],
    ) -> Result<(), String> {
        let state = rbr_physics::step::read::steer_state(runner);
        self.rows(runner, &state, pre, torques, controls).map_err(|e| format!("{}: {e}", self.path))
    }

    fn rows(
        &mut self,
        runner: &rbr_physics::step::runner::Runner,
        state: &rbr_physics::step::read::SteerState,
        pre: u32,
        torques: &[SteerTorque],
        controls: &[Option<CarControl>],
    ) -> std::io::Result<()> {
        let steps = steps(torques);
        let Some(first) = steps.first() else { return Ok(()) };
        let out = &mut self.file;
        if self.wheels.is_none() {
            writeln!(out, "# rack_ratio={} sensitivity={}", state.rack_ratio, state.sensitivity)?;
            write!(out, "pre,sub,speed,throttle,brake,handbrake,steering,sum,tyres,levers,yaw,forward,texture")?;
            for k in 0..4 {
                write!(out, ",t{k}_alpha,t{k}_fy,t{k}_fz,t{k}_slide,t{k}_fx,t{k}_kappa,t{k}_phase,t{k}_trail")?;
                write!(out, ",t{k}_class,t{k}_mu,t{k}_soil")?;
            }
            for t in first.iter() {
                for name in ["fx", "fy", "fz", "lateral", "longitudinal", "vertical", "aligning", "added", "gain"] {
                    write!(out, ",w{}_{name}", t.wheel)?;
                }
            }
            writeln!(out)?;
        }
        let wheels = self.wheels.get_or_insert_with(|| first.iter().map(|t| t.wheel).collect());
        crate::ngp_ffb::fold_texture(&self.texture, runner, torques, self.dt);
        let speed = state.speed;
        for (sub, step) in steps.iter().enumerate() {
            write!(out, "{pre},{sub},{speed}")?;
            match controls.get(sub).copied().flatten() {
                Some(c) => write!(out, ",{},{},{},{}", c.throttle, c.brake, c.handbrake, c.steering)?,
                None => write!(out, ",,,,")?,
            }
            if sub + 1 == steps.len() {
                let tyres = crate::ngp_ffb::torque(runner, rbr_ffb::tyre_ffb::SUGGESTED_TRAIL);
                let levers = crate::ngp_ffb::geometry_torque(runner, step);
                let yaw = state.yaw;
                let (sum, forward) = (state.sum, state.forward);
                write!(out, ",{sum},{tyres},{levers},{yaw},{forward},{}", self.texture.torque())?;
                for k in 0..4 {
                    let Some(wheel) = state.wheels[k].as_ref() else {
                        write!(out, "{}", ",".repeat(11))?;
                        continue;
                    };
                    let s = &wheel.scratch;
                    let [lat, long, _] = s.contact_velocity;
                    let alpha = libm::atan2f(lat, long.abs()).to_degrees();
                    write!(out, ",{alpha:.3},{:.1},{:.1},{:.3}", s.lateral_force, s.normal_force, s.sliding_weight)?;
                    let kappa = s.long_slip_velocity / long.abs().max(1.0);
                    let trail = s.pneumatic_trail;
                    write!(out, ",{:.1},{kappa:.4},{:.3},{trail:.5}", s.longitudinal_force, s.slip_phase)?;
                    let class = wheel.classes[usize::from(wheel.blend > 0.5)];
                    write!(out, ",{class},{:.3},{:.4}", s.static_friction, s.soil_thickness)?;
                }
            } else {
                write!(out, ",,,,,,{}", ",".repeat(44))?;
            }
            for wheel in wheels.iter() {
                match step.iter().find(|t| t.wheel == *wheel) {
                    Some(t) => {
                        match parts(t) {
                            Some(p) => {
                                let [fx, fy, fz] = p.force;
                                write!(out, ",{fx:.1},{fy:.1},{fz:.1}")?;
                                let (l, g, v, a) = (p.lateral, p.longitudinal, p.vertical, p.aligning);
                                write!(out, ",{l:.4},{g:.4},{v:.4},{a:.4}")?
                            }
                            None => write!(out, ",,,,,,,")?,
                        }
                        write!(out, ",{},{}", t.added, t.gain)?
                    }
                    None => write!(out, ",,,,,,,,,")?,
                }
            }
            writeln!(out)?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.file.flush().map_err(|e| format!("{}: {e}", self.path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frames_adds_split_into_steps() {
        let t = |wheel| SteerTorque {
            wheel,
            on_ground: false,
            force: [0.0; 3],
            torque: [0.0; 3],
            arm: [0.0; 3],
            strut_dir: [0.0; 3],
            axle: [[0.0; 3]; 2],
            travel: [[0.0; 3]; 2],
            normal: [0.0; 3],
            gain: 0.0,
            added: 0.0,
        };
        let adds = [t(0), t(1), t(0), t(1), t(0)];
        let lens: Vec<usize> = steps(&adds).iter().map(|s| s.len()).collect();
        assert_eq!(lens, [2, 2, 1]);
        assert!(steps(&[]).is_empty());
    }
}

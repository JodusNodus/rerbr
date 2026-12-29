//! `--replay-trace FILE` (with `--replay`): one text line per frame of a replayed drive that stepped, the car's
//! state and each wheel's tyre after it, for research on a player's drive (ours, read-only: physics memory is read
//! after the step, never written). Columns are [`HEADER`]'s; the wheels FL FR RL RR, each with [`WHEEL_HEADER`]'s.

use std::io::Write;
use std::path::Path;

use rbr_recording::CONTROL_BYTES;
use rerbr_car_contract::CarPhysics;

use crate::live::Live;

/// The frame's columns: step, the time since the first traced step (s), whether the time card started (0/1), the
/// substeps of the frame, the car's control
/// the last step took (CTL1: throttle, brake, handbrake, clutch 0-1, steering -1 left to 1 right), the gear (HUD),
/// the car's position (m), orientation (quaternion x y z w) and velocity (m/s, world, z up), its driveline
/// parameter (`CCar` +0x17c) and the time card's distance (m).
pub const HEADER: &str =
    "# step time started substeps thr brk hb clutch steer gear x y z qx qy qz qw vx vy vz param dist";
/// A wheel's columns: its axle in the car frame (x y, a unit vector out of the car: the steering angle), the tyre's
/// normal force (N), the contact point's lateral and longitudinal velocity (m/s, forward motion negative), the slip
/// velocity along the rolling axis (`R·ω + v`, m/s), the spin (rad/s), the lateral and longitudinal force (N, NGP's
/// signs), the slip phase (0-1 to the peak, 1-2 past it, 2 sliding) and the sliding model's weight.
pub const WHEEL_HEADER: &str = "ax ay fz vlat vlong vslip spin flat flong phase wslide";
/// A wheel's columns of our physical car: [`WHEEL_HEADER`]'s up to the forces in the same signs (`vlat` a magnitude),
/// then the patch's combined slip (1 where it slides whole) and the strut's travel (m). After the wheels a column more,
/// `torque`: the steering wheel's before the curve (`Physical::wheel_torque`).
const PHYSICAL_WHEEL_HEADER: &str = "ax ay fz vlat vlong vslip spin flat flong slide travel";

/// An open trace.
pub struct ReplayTrace {
    file: std::io::BufWriter<std::fs::File>,
    path: String,
    /// The first traced frame's step.
    first: Option<u32>,
    /// `--tyre-probe`: the wheels' tyre frames at its interval.
    probe: Option<crate::tyre_probe::TyreProbe>,
}

impl ReplayTrace {
    pub fn create(path: &Path, probe: Option<crate::tyre_probe::TyreProbe>) -> Result<Self, String> {
        let file =
            std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?);
        Ok(ReplayTrace { file, path: path.display().to_string(), first: None, probe })
    }

    fn header(&mut self, wheel: &str) -> Result<(), String> {
        let wheels = ["fl", "fr", "rl", "rr"]
            .map(|w| wheel.split(' ').map(|c| format!(" {w}_{c}")).collect::<String>())
            .concat();
        let torque = if wheel == PHYSICAL_WHEEL_HEADER { " torque" } else { "" };
        writeln!(self.file, "{HEADER}{wheels}{torque}").map_err(|e| self.failed(e))
    }

    fn failed(&self, e: std::io::Error) -> String {
        format!("{}: {e}", self.path)
    }

    /// The line of the frame `live` just ran in `substeps` steps.
    pub fn frame(&mut self, live: &Live, substeps: u32, control: &[u8; CONTROL_BYTES]) -> Result<(), String> {
        let runner = live.runner();
        let word = |i: usize| f32::from_le_bytes(control[4 * i..4 * i + 4].try_into().unwrap());
        let physical = live.physical();
        if self.first.is_none() {
            self.header(if physical.is_some() { PHYSICAL_WHEEL_HEADER } else { WHEEL_HEADER })?;
        }
        // Our car's card is the game's: its boot has no image time keeper to follow it.
        let card = match physical {
            Some(_) => live.game().time_card(),
            None => rbr_physics::step::read::time_keeper(runner).card,
        };
        // Typed reads (contract item 1), bit-identical to the frame-bytes parse they replace.
        let (pose, gear, parameter, wheels) = match physical {
            Some(car) => {
                // The HUD's gear words: 0 reverse, 1 neutral, 2 first.
                let gear = (car.car.drive().gear + 1).max(0) as u32;
                let (reads, sounds) = (car.wheels(), car.car.wheel_sounds());
                let wheels: String = reads.iter().zip(&sounds).map(|(w, s)| physical_wheel(w, s)).collect();
                (car.pose(), gear, car.parameter(), wheels + &format!(" {:.3}", car.wheel_torque()))
            }
            None => {
                let scratches = rbr_physics::step::read::replay_scratches(runner);
                let wheel_poses = rbr_physics::step::read::wheel_poses(runner);
                let wheels: String = scratches.iter().zip(&wheel_poses).map(|(s, w)| wheel(s, w.axle)).collect();
                let parameter = rbr_physics::step::read::car_state(runner).driveline_parameter;
                (
                    rbr_physics::step::read::car_pose(runner),
                    rbr_physics::step::read::hud_gear(runner),
                    parameter,
                    wheels,
                )
            }
        };
        let step = live.next_step() - 1;
        let first = *self.first.get_or_insert(step);
        let time = f64::from(step - first) * f64::from(live.step_clock().step);
        let [x, y, z] = pose.position;
        let [qx, qy, qz, qw] = pose.orientation;
        let [vx, vy, vz] = pose.velocity;
        let line = format!(
            "{step} {time:.4} {} {substeps} {:.4} {:.4} {:.4} {:.4} {:.4} {gear} {x:.3} {y:.3} {z:.3} {qx:.6} {qy:.6} \
             {qz:.6} {qw:.6} {vx:.4} {vy:.4} {vz:.4} {parameter:.3} {:.3}{wheels}",
            u8::from(card.started),
            word(0),
            word(1),
            word(2),
            word(3),
            word(4),
            card.last,
        );
        writeln!(self.file, "{line}").map_err(|e| self.failed(e))?;
        self.probe.as_mut().map_or(Ok(()), |probe| probe.frame(runner, step, substeps))
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.file.flush().map_err(|e| self.failed(e))
    }
}

/// The front wheels' columns (FL FR, each [`WHEEL_HEADER`]'s) after the step: `--trace-wheels` on the autopilot's
/// trace, from [`rbr_physics::step::read::replay_scratches`], the torque through [`read`].
pub fn front_wheels(runner: &rbr_physics::step::runner::Runner) -> String {
    let scratches = rbr_physics::step::read::replay_scratches(runner);
    let wheel_poses = rbr_physics::step::read::wheel_poses(runner);
    (0..2)
        .map(|k| wheel(&scratches[k], wheel_poses[k].axle))
        .chain(
            [rbr_ffb::tyre_ffb::SUGGESTED_TRAIL, 0.0]
                .map(|trail| format!(" {:.2}", rbr_physics::step::read::tyre_torque(runner, trail))),
        )
        .collect()
}

/// The `--trace-wheels` header columns ([`front_wheels`]): the front wheels', then the steering torque rebuilt from
/// them (`tyre_ffb::torque`): `tyres` at `tyre_ffb::SUGGESTED_TRAIL`, `aligning` with no mechanical trail (the
/// tyres' aligning moments alone).
pub fn front_wheels_header() -> String {
    ["fl", "fr"].map(|w| WHEEL_HEADER.split(' ').map(|c| format!(" {w}_{c}")).collect::<String>()).concat()
        + " tyres aligning"
}

/// The `--trace-hubs` header columns: per wheel (FL FR RL RR) the hub point (m, the car's frame), the axle (a unit
/// vector out of the car) and the strut travel (m).
pub fn hubs_header() -> &'static str {
    " fl_hx fl_hy fl_hz fl_ax fl_ay fl_az fl_t fr_hx fr_hy fr_hz fr_ax fr_ay fr_az fr_t \
     rl_hx rl_hy rl_hz rl_ax rl_ay rl_az rl_t rr_hx rr_hy rr_hz rr_ax rr_ay rr_az rr_t"
}

/// The `--trace-hubs` columns after the step (read-only), [`hubs_header`]'s.
pub fn hubs(runner: &rbr_physics::step::runner::Runner) -> String {
    rbr_physics::step::read::wheel_poses(runner)
        .iter()
        .map(|w| {
            let [hx, hy, hz] = w.anchor;
            let [ax, ay, az] = w.axle;
            format!(" {hx:.5} {hy:.5} {hz:.5} {ax:.5} {ay:.5} {az:.5} {:.5}", w.strut_travel)
        })
        .collect()
}

/// A wheel's columns ([`WHEEL_HEADER`]) from its tyre scratch.
fn wheel(s: &rbr_physics::tyre::layout::Scratch, axle: [f32; 3]) -> String {
    format!(
        " {:.5} {:.5} {:.1} {:.4} {:.4} {:.4} {:.3} {:.1} {:.1} {:.4} {:.3}",
        axle[0],
        axle[1],
        s.normal_force,
        s.contact_velocity[0],
        s.contact_velocity[1],
        s.long_slip_velocity,
        s.spin,
        s.lateral_force,
        s.longitudinal_force,
        s.slip_phase,
        s.sliding_weight,
    )
}

/// A wheel's columns ([`PHYSICAL_WHEEL_HEADER`]) of our physical car.
fn physical_wheel(w: &rerbr_car_contract::WheelRead, s: &rerbr_car_physics::WheelSound) -> String {
    format!(
        " {:.5} {:.5} {:.1} {:.4} {:.4} {:.4} {:.3} {:.1} {:.1} {:.4} {:.5}",
        w.pose.axle[0],
        w.pose.axle[1],
        w.load,
        s.lateral_speed,
        -w.contact_forward_speed,
        w.rim_speed - w.contact_forward_speed,
        w.spin,
        w.lateral_force,
        w.longitudinal_force,
        s.slide,
        w.pose.strut_travel,
    )
}

//! `--replay-trace FILE` (with `--replay`): one text line per frame of a replayed drive that stepped, the car's
//! state and each wheel's tyre after it, for research on a player's drive (ours, read-only: physics memory is read
//! after the step, never written). Columns are [`HEADER`]'s; the wheels FL FR RL RR, each with [`WHEEL_HEADER`]'s.

use std::io::Write;
use std::path::Path;

use rbr_recording::pose;
use rbr_recording::{CONTROL_BYTES, WHEEL_BYTES};
use rbr_step::runner::{self, CAR_BYTES};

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
        let mut trace = ReplayTrace { file, path: path.display().to_string(), first: None, probe };
        let wheels = ["fl", "fr", "rl", "rr"]
            .map(|w| WHEEL_HEADER.split(' ').map(|c| format!(" {w}_{c}")).collect::<String>())
            .concat();
        writeln!(trace.file, "{HEADER}{wheels}").map_err(|e| trace.failed(e))?;
        Ok(trace)
    }

    fn failed(&self, e: std::io::Error) -> String {
        format!("{}: {e}", self.path)
    }

    /// The line of the frame `live` just ran in `substeps` steps.
    pub fn frame(&mut self, live: &Live, substeps: u32, control: &[u8; CONTROL_BYTES]) -> Result<(), String> {
        let mem = live.mem();
        let word = |i: usize| f32::from_le_bytes(control[4 * i..4 * i + 4].try_into().unwrap());
        let bytes = runner::frame_bytes(mem);
        let car = &bytes[..CAR_BYTES];
        let pose = pose::car_pose(car).ok_or("the car block is short")?;
        let card = runner::time_keeper(mem).card;
        let step = live.next_step() - 1;
        let first = *self.first.get_or_insert(step);
        let time = f64::from(step - first) * f64::from(live.step_clock().step);
        let [x, y, z] = pose.position;
        let [qx, qy, qz, qw] = pose.orientation;
        let [vx, vy, vz] = pose.velocity;
        let mut line = format!(
            "{step} {time:.4} {} {substeps} {:.4} {:.4} {:.4} {:.4} {:.4} {} {x:.3} {y:.3} {z:.3} {qx:.6} {qy:.6} {qz:.6} \
             {qw:.6} {vx:.4} {vy:.4} {vz:.4} {:.3} {:.3}",
            u8::from(card.started),
            word(0),
            word(1),
            word(2),
            word(3),
            word(4),
            crate::live::hud_gear(live.runner()),
            rbr_step::read::car_state(live.runner()).driveline_parameter,
            card.last,
        );
        let scratches = rbr_step::read::replay_scratches(live.runner());
        for k in 0..4 {
            let block = &bytes[CAR_BYTES + k * WHEEL_BYTES..CAR_BYTES + (k + 1) * WHEEL_BYTES];
            let axle = pose::wheel_pose(block).map_or([f32::NAN; 3], |w| w.axle);
            line += &wheel(scratches[k].as_ref(), axle);
        }
        writeln!(self.file, "{line}").map_err(|e| self.failed(e))?;
        self.probe.as_mut().map_or(Ok(()), |probe| probe.frame(mem, step, substeps))
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.file.flush().map_err(|e| self.failed(e))
    }
}

/// The front wheels' columns (FL FR, each [`WHEEL_HEADER`]'s) after the step: `--trace-wheels` on the autopilot's
/// trace, from [`rbr_step::read::replay_scratches`], the torque through [`read`].
pub fn front_wheels(runner: &rbr_step::runner::Runner) -> String {
    let bytes = runner::frame_bytes(runner.image());
    let scratches = rbr_step::read::replay_scratches(runner);
    (0..2)
        .map(|k| {
            let block = &bytes[CAR_BYTES + k * WHEEL_BYTES..CAR_BYTES + (k + 1) * WHEEL_BYTES];
            let axle = pose::wheel_pose(block).map_or([f32::NAN; 3], |w| w.axle);
            wheel(scratches[k].as_ref(), axle)
        })
        .chain(
            [crate::tyre_ffb::SUGGESTED_TRAIL, 0.0]
                .map(|trail| format!(" {:.2}", rbr_step::read::tyre_torque(runner, trail))),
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

/// A wheel's columns ([`WHEEL_HEADER`]) from [`rbr_step::read::replay_scratches`].
fn wheel(scratch: Option<&rbr_physics::tyre::layout::Scratch>, axle: [f32; 3]) -> String {
    let Some(s) = scratch else {
        return format!(
            " {:.5} {:.5} {:.1} {:.4} {:.4} {:.4} {:.3} {:.1} {:.1} {:.4} {:.3}",
            axle[0],
            axle[1],
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN,
            f32::NAN
        );
    };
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

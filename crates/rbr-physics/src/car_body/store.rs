//! The car's store (`crate::store`): the typed reads and writes of the car, its parts, wheels and body points, and the
//! world's timer words, in physical terms. It is implemented in `layout/car.rs`, which knows where each value lives,
//! over the car's typed fields (`layout::CarFields`: `Mem` per call on the image, `layout::CarView` on a step's held
//! state). The words of the car's solids (its own, its wheels', its hinged and mounted bodies') at their addresses are
//! the solids' store's (`SolidWords`): held where the view holds them, else the image's.

use super::layout::{Real, TimeKeeperDiff};
use crate::math::quat::Quat;
use crate::math::vec::{Vec3, Vec4};
use crate::rigid_body::layout::SolidWords;

/// The car's value cells (a dirty flag and a value; `notes/ngp.md` "Force feedback" for the steering's): the steering
/// slew, its target (the rack position) and the target's rate, the steered wheels' torque sum, the filtered steering
/// torque, the speed sum, and cell `(i, j)` of the anti-roll bars' matrix (columns 0 and 1 the travels of bar `i`'s two
/// sides, column 2 its force).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    SteerSlew,
    SteerTarget,
    SteerTargetRate,
    SteerTorqueSum,
    FfbTorque,
    SpeedSum,
    RollBar(u32, u32),
}

pub trait CarStore: SolidWords {
    /// The physics definition keeper's word at `off` from the held def blocks, where the store
    /// captured the keeper block; `None` reads the image's.
    fn keeper_word(&self, off: u32) -> Option<u32>;
    /// The physics definition keeper's address (the world's +0x24 word).
    fn physics_keeper(&self) -> u32;
    /// The time keeper's address (the physics object's held +0x40 word).
    fn timer_keeper(&self) -> u32;
    /// The value cell `cell` of the car.
    fn cell(&self, car: u32, cell: Cell) -> Real;
    /// Stores the value cell `cell` (its dirty flag and value).
    fn store_cell(&mut self, car: u32, cell: Cell, v: Real);
    /// Stores the value of the cell `cell` only.
    fn set_cell_value(&mut self, car: u32, cell: Cell, v: f32);
    /// The control update's step counter.
    fn step_count(&self, car: u32) -> u32;
    fn set_step_count(&mut self, car: u32, n: u32);
    /// Records the timing mark `mark` (0 to 3): the timer word and the payload's steering word.
    fn set_step_mark(&mut self, car: u32, mark: u32, timer_word: u32, steering: u32);
    /// Keeps the control payload's steering (the steering input), throttle and brake words.
    fn keep_controls(&mut self, car: u32, steering: u32, throttle: u32, brake: u32);
    /// The partial-contact flag: 1 while the car has been in partial contact for over a second (the respawn turns the
    /// car over then).
    fn partial_contact_flag(&self, car: u32) -> u32;
    fn set_partial_contact_flag(&mut self, car: u32, v: u32);
    /// The respawn countdown, s: the countdown worker respawns the car when it is 0.
    fn respawn_countdown(&self, car: u32) -> f32;
    fn set_respawn_countdown(&mut self, car: u32, v: f32);
    /// Clears the four words the outside assistance clears (named by use).
    fn clear_assistance_block(&mut self, car: u32);
    /// Zeroes the two vectors the respawn clears (+0xaa0 and +0xac0, named by use).
    fn clear_respawn_vectors(&mut self, car: u32);
    /// The car entity's sort key, which the car's signals send to identify it.
    fn sort_key(&self, car: u32) -> u32;
    /// The car's speed along its own forward direction, m/s: the speed the slip query reads, and the signal payload's
    /// speed (clamped at 0).
    fn forward_speed(&self, car: u32) -> f32;
    /// The flow object's damage selection: the host object's word when the host is the tagged kind, else the global
    /// selection. The motion probe asks it before its probe.
    fn damage_select(&self, flow: u32) -> u32;
    /// 1 when the flow holds, else 0. The state word is the host's when the host is the tagged kind, else the flow's
    /// own. The flow holds unless that word is 3 and the mode word (the host's, else the global's) is 2 or more.
    fn flow_holds(&self, flow: u32) -> u32;
    /// The force of anti-roll bar `i`: the value of its force cell (the wheel's strut step takes it, negated for the
    /// bar's second side).
    fn roll_bar_force(&self, car: u32, i: u32) -> f32;
    /// The cell of the steered wheels' torque sum (`notes/ngp.md` "Force feedback").
    fn steer_torque_sum(&self, car: u32) -> Real;
    /// The steering target: the rack position (`notes/ngp.md` "Force feedback").
    fn steer_target(&self, car: u32) -> f32;
    /// The rate of `steer_target`, per second.
    fn steer_target_rate(&self, car: u32) -> f32;
    /// The steering input the slew moves toward.
    fn steer_input(&self, car: u32) -> f32;
    /// The setup's `MaxSteeringLock`.
    fn max_steering_lock(&self, car: u32) -> f32;
    /// The setup's `SteeringRackRatio`.
    fn steering_rack_ratio(&self, car: u32) -> f32;
    /// The snapshot flag: the controls step emits the replay snapshot while it is set.
    fn snapshot_on(&self, car: u32) -> bool;
    /// The override timer, s: while above 0 the car's controls are replaced by a neutral block and the filtered steering
    /// torque is held at 0.
    fn override_timer(&self, car: u32) -> f32;
    fn set_override_timer(&mut self, car: u32, v: f32);
    /// The car's speed, m/s.
    fn speed(&self, car: u32) -> f32;
    /// The filtered steering torque, which force feedback reads.
    fn ffb_torque(&self, car: u32) -> Real;
    /// Whether the force-feedback output is muted: the entity's output gate.
    fn ffb_muted(&self, car: u32) -> bool;
    /// The car's setup definition address.
    fn def_address(&self, car: u32) -> u32;
    /// The drag coefficient `Cd` (`DragCoefficient`).
    fn drag_coefficient(&self, car: u32) -> f32;
    /// The frontal area `A`, m^2 (`FrontArea`).
    fn frontal_area(&self, car: u32) -> f32;
    /// The car's velocity, m/s.
    fn velocity(&self, car: u32) -> Vec3;
    /// The car's angular velocity, rad/s.
    fn angular_velocity(&self, car: u32) -> Vec3;
    /// The travels of the two sides of anti-roll bar `i`: their difference acts on the bar.
    fn roll_bar_travels(&self, car: u32, i: u32) -> (f32, f32);
    /// The stiffness of anti-roll bar `i` (`AntiRollBarStiffness0` and `1`).
    fn roll_bar_stiffness(&self, car: u32, i: u32) -> f32;
    /// The car's local inverse inertia diagonal.
    fn local_inverse_inertia(&self, car: u32) -> Vec3;
    /// The low-pass filtered vector the force step keeps (`0.7` old, `0.3` new). All four lanes are modelled: the blend
    /// runs over four lanes, and lane 3 comes from the walk's copy of its input's lane 3.
    fn smoothed_vector(&self, car: u32) -> Vec4;
    fn set_smoothed_vector(&mut self, car: u32, v: Vec4);
    /// The debug graph the smoothed vector is pushed to: zero when there is none.
    fn graph_2d(&self, car: u32) -> u32;
    /// The world settings' flag word: debug and option bits (the graphs, the keeper branch of the publish step, the
    /// damage handler's material name).
    fn settings_flags(&self) -> u32;
    /// The world manager's flag word (`+0x160cc`, the physics definition's, held while the step holds the definitions).
    fn manager_flags(&self) -> u32;
    /// The mounted body in slot `i` of the car's four, or 0.
    fn mounted_body(&self, car: u32, i: u32) -> u32;
    /// The brake-wall penetration, m: the wall drag acts only while it is above 0.
    fn wall_penetration(&self, car: u32) -> f32;
    fn set_wall_penetration(&mut self, car: u32, v: f32);
    /// The car's force accumulator (the wall drag moves it to the world frame; the force adds into it).
    fn force_accumulator(&self, car: u32) -> Vec3;
    /// The inverse mass, 1/kg (`InverseMass`).
    fn inverse_mass(&self, car: u32) -> f32;
    /// The gravity (the wall drag's gust): the world settings' vector.
    fn gravity(&self) -> Vec3;
    /// The gate of the drag's pre-step: a bit of the world settings' flags or of the world's own.
    fn drag_pre_step_gate(&self) -> bool;
    /// The gate of the body scatters' pre-step, from the same words.
    fn body_pre_step_gate(&self) -> bool;
    /// The body entity the car's transforms read. The original checks it for null first (its assert).
    fn body(&self, car: u32) -> u32;
    /// Makes `wheel` the body.
    fn set_body(&mut self, car: u32, wheel: u32);
    /// 1 when the replay object's state word is 2, else 0.
    fn replay_is_state2(&self, replay: u32) -> u32;
    /// The world's timer card, the timers' owner.
    fn timer_card(&self) -> u32;
    /// The timer's double, which the timekeeper records and the drive line's thunk reads.
    fn timer_double(&self) -> f64;
    /// The timer card's word the position payload ends with.
    fn timer_word(&self) -> u32;
    /// The car's position lanes (four words), the start of the position payload.
    fn position_words(&self, car: u32) -> [u32; 4];
    /// The timer gap's arguments: the keeper (the object the call is on) and the address of the timer's double.
    fn timer_gap_args(&self) -> (u32, u32);
    fn time_keeper_diff(&self, keeper: u32, current: u32) -> TimeKeeperDiff;
    /// Word `k` of the hinged body's damage triple (the hinged bodies are the car's doors: the damage handler clears
    /// the triple's words as they fail).
    fn hinged_state_word(&self, hinged: u32, k: u32) -> u32;
    /// The wheel in slot `i` of the car's four, or None when the slot is empty.
    fn wheel(&self, car: u32, i: u32) -> Option<u32>;
    /// The wheel's attach flags: the bits the attach tests.
    fn attach_flags(&self, wheel: u32) -> u32;
    /// The wheel's setup; its slot indices say where the wheel enters the car's lists.
    fn wheel_def(&self, wheel: u32) -> u32;
    /// The index in the car's hinged list that the wheel's setup gives.
    fn hinged_index(&self, wheel: u32) -> u32;
    /// The index in the car's mounted list that the wheel's setup gives.
    fn mounted_index(&self, wheel: u32) -> u32;
    /// Stores the wheel's index in the car's wheel list.
    fn set_wheel_index(&mut self, wheel: u32, i: u32);
    /// The grid object the car pushes its edge to; zero when there is none.
    fn grid_object(&self, car: u32) -> u32;
    /// The grid flag: set once the car's edge is in the grid.
    fn grid_pushed(&self, car: u32) -> bool;
    fn set_grid_pushed(&mut self, car: u32, pushed: bool);
    /// Whether wheel `i` is in contact with the ground (nonzero), as the step counts the wheels that are on.
    fn wheel_contact(&self, car: u32, i: u32) -> u32;
    /// The angle of the wheel at `wheel` (its typed state's while held), read by the car's snapshot.
    fn wheel_angle(&self, wheel: u32) -> f32;
    /// The strut travel of the wheel at `wheel` (its typed state's while held), read by the car's snapshot.
    fn wheel_travel(&self, wheel: u32) -> f32;
    /// The time the car has been in contact with the wall, s.
    fn wall_contact(&self, car: u32) -> f32;
    fn set_wall_contact(&mut self, car: u32, v: f32);
    /// The time fewer than three wheels have been in contact, s.
    fn partial_contact(&self, car: u32) -> f32;
    fn set_partial_contact(&mut self, car: u32, v: f32);
    /// Whether the flag that the car's acceleration passed the dangerous limit is set.
    fn overload_flag(&self, car: u32) -> bool;
    /// Sets that flag.
    fn set_overload_flag(&mut self, car: u32);
    /// The car's damage handler: the damage object the car is wired to.
    fn damage_handler(&self, car: u32) -> u32;
    /// The vtable word at `at` (an entity object's `+0x0`): the held entity's where the table holds it.
    fn vtable_word(&self, at: u32) -> u32;
    /// Stores the speed before the update.
    fn set_speed_pre(&mut self, car: u32, v: f32);
    fn set_speed(&mut self, car: u32, v: f32);
    fn set_forward_speed(&mut self, car: u32, v: f32);
    /// Stores the direction opposite the velocity, four lanes.
    fn set_dir_back(&mut self, car: u32, v: Vec4);
    /// The velocity with its fourth lane (`velocity` is the first three).
    fn velocity4(&self, car: u32) -> Vec4;
    /// The car's acceleration, m/s^2: its squared length is tested against the dangerous acceleration.
    fn acceleration(&self, car: u32) -> Vec3;
    /// The dangerous acceleration, m/s^2 (`DangerousAcceleration`).
    fn dangerous_acceleration(&self, car: u32) -> f32;
    /// The setup's `MaxFFTorque`, which the force-feedback curve divides by.
    fn max_ff_torque(&self, car: u32) -> f32;
    /// The setup's `EffWheelRadius`, m.
    fn eff_wheel_radius(&self, car: u32) -> f32;
    /// The running sum, per step, of the drive speed times `eff_wheel_radius` (named by use: the sensor payload scales it
    /// by 0.001).
    fn speed_sum(&self, car: u32) -> f32;
    /// Stores the running sum and marks its value cell dirty.
    fn set_speed_sum(&mut self, car: u32, v: f32);
    /// The hinged body in slot `i` of the car's four, or 0.
    fn hinged_body(&self, car: u32, i: u32) -> u32;
    /// Clears the hinged body's slot.
    fn clear_hinged_body(&mut self, car: u32, i: u32);
    /// Clears the mounted body's slot.
    fn clear_mounted_body(&mut self, car: u32, i: u32);
    /// The car's four wheel pointers: the held slots while held, else the image's.
    fn wheel_pointers(&self, car: u32) -> [u32; 4];
    /// The wheels' rim speeds (|ωR|, m/s): each wheel's speed scale times its spin rate (the FMOD block's
    /// `wheel_speeds`); 0 for an empty slot.
    fn wheel_speeds(&self, car: u32) -> [f32; 4];
    /// The object the setup's words land in: the car's setup.
    fn setup_target(&self, car: u32) -> u32;
    /// The base the body scatters add or subtract: the body's centre of gravity. None when the
    /// body's owner has none.
    fn body_base(&self, body: u32) -> Option<Vec3>;
    /// The `n` points at `out` (four lanes each).
    fn load_points(&self, out: u32, n: u32) -> Vec<Vec4>;
    /// Stores lanes 0 to 2 of each point at `out` (lane 3 is not written, as the original).
    fn store_points(&mut self, out: u32, points: &[Vec4]);
    /// The car's drive line position: an index with a fraction, which the drive line's lookup takes.
    fn drive_line_word(&self, car: u32) -> u32;
    /// The dominant surface of the blend stored at `at`: two surface ids and a weight.
    fn dominant_surface(&self, at: u32) -> i32;
    fn load_quat(&self, at: u32) -> Quat;
    fn store_quat(&mut self, at: u32, q: Quat);
    fn zero_vec4(&mut self, at: u32);
}

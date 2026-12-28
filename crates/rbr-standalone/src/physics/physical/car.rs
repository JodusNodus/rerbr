//! [`Physical`]: our car with what the game reads of it beside the contract: its step against the world and its
//! contacts, the brake walls, the outside assistance and the placement, the progress on the drive line.

use rbr_formats::trk::DriveLineRecord;
use rbr_gameplay::control::CarControl;
use rbr_recording::particles::CarDamage;
use rbr_world::line_search::{hermite_point_f32, tangent_lerp_f32};
use rbr_world::stage::typed::DriveLine;
use rbr_world::WorldHandle;
use rerbr_car_contract::{CarPhysics, CarPose, WheelRead, WorldQuery};
use rerbr_car_physics::aids::{Aids, Settings};

use super::damage::Damage;
use super::doors::Doors;
use super::payload::{car_damage, Gearing};
use super::place::{drive_line, lane_test, on_ground, start_pose};
use super::rest::Rest;
use super::seat::Seat;
use crate::physics::contacts::{Contacts, StageObjects, StepContacts};
use crate::physics::rescue::Rescue;
use crate::physics::walls::Walls;

/// The physical car's own step (its `support::STEP`, 1.02's 7 ms): the headless autopilot's and the pad tests'.
/// The live game steps it at the game's step (1/720 s under NGP), one car step per game step.
pub const STEP: f32 = rerbr_car_physics::support::STEP;
/// Seconds of settling at the placement, handbrake and brake on, before the first frame (and at a restart): the
/// suspension takes the load, so the drive starts from rest rather than from the drop onto the springs.
pub(super) const SETTLE_SECONDS: f32 = 2.0;

/// The game's control as the physical car's: NGP's live handler's control ([`rbr_gameplay::control::ngp`]) selects a
/// gear in NGP's numbers (0 reverse, 1 neutral, 2 first); the driveline selects by the drive's (-1, 0, 1; -1 wraps,
/// and the driveline's cast back to `i32` recovers it).
pub fn car_control(c: CarControl) -> CarControl {
    match c.gear {
        Some(g) if c.flags & 0x04 != 0 => CarControl { gear: Some((g as i32 - 1) as u32), ..c },
        _ => c,
    }
}

/// Our physical car and what the game reads of it beside the contract.
pub struct Physical {
    pub car: rerbr_car_physics::Car,
    line: DriveLine,
    /// The drive-line parameter after the last step (the progress search's hint).
    pub(super) hint: f32,
    /// The start: the placement pose and its progress.
    start: CarPose,
    start_hint: f32,
    pub gearing: Gearing,
    pub(super) ffb_sensitivity: Option<f32>,
    /// The frame words the race and the car fix ([`Rest`]).
    pub(super) rest: Rest,
    /// The control the last step took (the brake lamps, the FMOD block's brake).
    pub(super) control: CarControl,
    /// The body's contacts with the stage (contract item 5), once [`Physical::with_contacts`] gave the scenery.
    contacts: Option<Contacts>,
    /// The `CSigCarDamage` emits of the steps since the last picture ([`Physical::take_impacts`]).
    impacts: Vec<CarDamage>,
    /// The damage the body's impacts do ([`Damage`]), once [`Physical::with_damage`] gave the car its rules, and what
    /// the damaged parts do to the car's physics ([`Damage::effects`], [`Physical::apply_damage_effects`]).
    damage: Option<Damage>,
    /// The side doors, loose once the damage broke their latch.
    doors: Doors,
    /// Seconds the starter's word stays up after the starter last turned the engine ([`STARTER_WORD_HOLD`]).
    pub(super) starter_word: f32,
    /// Seconds the gear-change word stays up after a gear went in or out ([`GEAR_WORD_HOLD`]).
    pub(super) gear_word: f32,
    /// The driver in the seat, for the picture.
    pub(super) seat: Seat,
    /// The outside assistance (the call for help, the fall rescue) the game's step runs ([`super::game::PhysicalStep`]).
    pub(super) rescue: Rescue,
    /// A script character's box was reached since the game's step took it ([`Physical::take_character_hit`]).
    character_hit: bool,
    /// The stage's brake walls on the car ([`Walls`]).
    walls: Walls,
    /// The player's driver aids in front of the car ([`rerbr_car_physics::aids`]); none by default (the headless
    /// drives and the closeness tests step the bare car).
    pub(super) aids: Aids,
}

impl Physical {
    /// `car` (built from `spec`) placed at the start of `world`'s stage, whose `.trk` records are `track`.
    pub fn at_start(
        car: rerbr_car_physics::Car,
        spec: &rbr_car_spec::car::Car,
        world: &WorldHandle,
        track: &[DriveLineRecord],
    ) -> Physical {
        let start = start_pose(&car, world);
        Physical::new(car, spec, drive_line(world, track), start)
    }

    /// `car` (built from `spec`) on `line`, placed at `start`.
    pub fn new(
        car: rerbr_car_physics::Car,
        spec: &rbr_car_spec::car::Car,
        line: DriveLine,
        start: CarPose,
    ) -> Physical {
        let body = car.body();
        let start_hint = line.progress(start.at_point(body.cg, [0.0; 3]).position, 0.0);
        let radii = std::array::from_fn(|i| car.rolling_radius(i));
        let mut physical = Physical {
            car,
            line,
            hint: start_hint,
            start,
            start_hint,
            gearing: Gearing::of(spec, radii),
            ffb_sensitivity: None,
            rest: Rest::default(),
            control: CarControl::default(),
            contacts: None,
            impacts: Vec::new(),
            damage: None,
            doors: Doors::default(),
            starter_word: 0.0,
            gear_word: 0.0,
            seat: Seat::default(),
            rescue: Rescue::default(),
            character_hit: false,
            walls: Walls::default(),
            aids: Aids::new(Settings::default()),
        };
        physical.place(None);
        physical
    }

    /// The frame words of this race ([`Rest`]).
    pub fn set_rest(&mut self, rest: Rest) {
        self.rest = rest;
    }

    /// The player's driver aids (the race's clutch help and automatic gears) work in front of the car from here on.
    pub fn with_aids(mut self, settings: Settings) -> Physical {
        self.set_aids(settings);
        self
    }

    /// [`Physical::with_aids`] on a car already made.
    pub fn set_aids(&mut self, settings: Settings) {
        self.aids = Aids::new(settings);
    }

    /// The body collides with the stage from here on: `world`'s ground mesh, the fixed scenery and the props
    /// (`objects`, `scenery`); placed and settled again with them when `settle` is given.
    pub fn with_contacts(mut self, objects: StageObjects, settle: Option<(&mut dyn WorldQuery, f32)>) -> Physical {
        self.contacts = Some(Contacts::new(objects));
        if settle.is_some() {
            self.place(settle);
        }
        self
    }

    /// The body's impacts damage the car from here on ([`Damage`]).
    pub fn with_damage(mut self, damage: Damage) -> Physical {
        self.set_damage(damage);
        self
    }

    /// [`Physical::with_damage`] on a car already made.
    pub fn set_damage(&mut self, damage: Damage) {
        self.damage = Some(damage);
        self.apply_damage_effects();
        self.apply_tyre_state();
    }

    /// The tyres as the stage starts them: a carried puncture is a tyre low and leaking on ([`Damage::tyres_at_start`]).
    fn apply_tyre_state(&mut self) {
        let start = self.damage.as_ref().map_or([0.0; 4], Damage::tyres_at_start);
        self.car.set_tyre_deflation(start);
    }

    /// The damaged parts' effects on the car's physics ([`Damage::effects`]): given to the car where they changed (a part
    /// wore in the last step, a restart, a stage's carried damage).
    fn apply_damage_effects(&mut self) {
        let fx = self.damage.as_ref().map_or(rerbr_car_physics::Effects::NONE, Damage::effects);
        if fx != *self.car.damage_effects() {
            if let Err(e) = self.car.set_damage_effects(fx) {
                eprintln!("rbr-standalone: a damaged part has no effect on the physical car: {e}");
            }
        }
    }

    /// A hit the contacts did not make (as [`Contacts::crushes`]), for the tests: the damage's
    /// rules on it and the parts' effects after.
    #[cfg(test)]
    pub fn strike(&mut self, crushes: &[rerbr_contacts::Crush]) {
        let pose = self.car.pose();
        if let Some(damage) = self.damage.as_mut() {
            damage.step(&pose, crushes);
        }
        self.apply_damage_effects();
    }

    /// Whether any damaged part changes the car's physics now.
    pub fn damaged_parts(&self) -> bool {
        !self.car.damage_effects().is_none()
    }

    #[cfg(test)]
    pub fn damage_mut(&mut self) -> Option<&mut Damage> {
        self.damage.as_mut()
    }

    /// The car's damage, once it has any rules.
    pub fn damage(&self) -> Option<&Damage> {
        self.damage.as_ref()
    }

    /// The drive line's point at the car's progress (the fall rescue's road), for the tests.
    #[cfg(test)]
    pub fn road_point(&self) -> [f32; 3] {
        let (index, t) = (self.hint.max(0.0).trunc(), self.hint.max(0.0).fract());
        hermite_point_f32(&self.line, index as i32, t)
    }

    /// The stage's solids replaced, for the damage probe.
    #[cfg(test)]
    pub fn set_objects(&mut self, objects: StageObjects) {
        self.contacts = Some(Contacts::new(objects));
    }

    /// The last step's impulses on the body (world point, N s), for the damage probe.
    #[cfg(test)]
    pub fn impulses(&self) -> &[([f32; 3], [f32; 3])] {
        self.contacts.as_ref().map_or(&[], |c| &c.impulses)
    }

    /// The last step's contacts themselves, for the tests' traces.
    #[cfg(test)]
    pub fn found(&self) -> &[rerbr_contacts::Contact] {
        self.contacts.as_ref().map_or(&[], |c| &c.found)
    }

    /// The last step's contacts (none without [`Physical::with_contacts`]).
    pub fn contacts(&self) -> StepContacts {
        self.contacts.as_ref().map_or_else(StepContacts::default, |c| c.last)
    }

    /// The props moved since the boot or the last placement, at their poses now (the picture's SCN1 scenery: the
    /// viewer keeps a prop's last pose and draws the others at their placements).
    pub fn prop_poses(&self) -> Vec<rbr_recording::pose::InteractivePose> {
        self.contacts.as_ref().map_or_else(Vec::new, |c| {
            c.moved_props()
                .map(|p| rbr_recording::pose::InteractivePose {
                    handle: p.handle,
                    position: p.position,
                    orientation: p.orientation,
                })
                .collect()
        })
    }

    /// Back to the start (a restart): placed, settled with `settle`'s world at its step.
    pub fn place(&mut self, settle: Option<(&mut dyn WorldQuery, f32)>) {
        if let Some(contacts) = self.contacts.as_mut() {
            contacts.reset();
        }
        self.rescue = Rescue::default();
        self.walls = Walls::default();
        self.impacts.clear();
        // The discs at the start's heat as the build made them, whatever the last drive heated.
        self.car.restart_discs();
        // The damage as the stage started it, and the car's parts with it, before the settle.
        if let Some(damage) = self.damage.as_mut() {
            damage.restart();
        }
        self.apply_damage_effects();
        // The settle is on the start's tyres too: on the last drive's, worn, the car would come to rest elsewhere.
        self.car.renew_tyres();
        self.apply_tyre_state();
        self.car.restart_engine_heat();
        self.place_at(self.start, self.start_hint, settle);
        // A start (the first or a restart) is on new tyres: the settle's scrub left no heat or wear on them.
        self.car.renew_tyres();
        self.apply_tyre_state();
    }

    /// Placed at `pose` (the contract's, at the body origin) near the drive-line parameter `hint`, settled with
    /// `settle`'s world at its step as at the start; the props stay where they are (an outside assistance).
    pub fn place_at(&mut self, pose: CarPose, hint: f32, settle: Option<(&mut dyn WorldQuery, f32)>) {
        self.car.place(pose);
        self.doors = Doors::default();
        if let Some(contacts) = self.contacts.as_mut() {
            contacts.car_placed();
        }
        if let Some((world, dt)) = settle {
            let hold = CarControl { brake: 1.0, handbrake: 1.0, ..CarControl::default() };
            // Dropped from the init pose, the wheels scrub across as they rise: the tyres are let go twice on the
            // way down (`relax_tyres`), as rolling to the start would, so the car stands at its springs' height.
            let steps = (SETTLE_SECONDS / dt).round() as u32;
            for k in 0..steps {
                if k == steps / 2 || k == 3 * steps / 4 {
                    self.car.relax_tyres();
                }
                self.step_car(dt, &hold, world);
                if let Some(contacts) = self.contacts.as_mut() {
                    contacts.step(dt, &mut self.car, world);
                }
            }
        }
        self.hint = self.line.progress(self.pose().position, hint);
        self.control = CarControl::default();
        self.aids.reset();
        self.gear_word = 0.0;
        self.seat = Seat::default();
    }

    /// The car's own step, with what stands against its wheels.
    fn step_car(&mut self, dt: f32, control: &CarControl, world: &mut dyn WorldQuery) {
        if let Some(contacts) = self.contacts.as_mut() {
            contacts.wheels(dt, &mut self.car, world);
        }
        let whole = self.car.resets().none();
        self.car.step(dt, control, world);
        let resets = self.car.resets();
        if whole && !resets.none() {
            eprintln!(
                "rbr-standalone: the physical car lost a hub's or a tyre's state (not a finite number) and put it back, \
                 which is a bug; the drive goes on: {resets:?}"
            );
        }
    }

    /// Steps the car under the game's `control` (NGP's gear numbers) for `dt` against `world`; the progress after.
    pub fn step(&mut self, dt: f32, control: CarControl, world: &mut dyn WorldQuery) {
        self.control = self.aids.control(dt, car_control(control), &self.car);
        if let Some(damage) = &self.damage {
            self.car.set_cooling(damage.cooling());
            if !damage.engine_alive() {
                self.car.kill_engine();
            }
        }
        let (control, gear) = (self.control, self.car.drive().gear);
        self.step_car(dt, &control, world);
        if self.car.engine_heat().failure().is_some() {
            if let Some(damage) = self.damage.as_mut() {
                damage.kill_engine();
            }
        }
        self.starter_word =
            if self.car.drive().cranking { STARTER_WORD_HOLD } else { (self.starter_word - dt).max(0.0) };
        self.gear_word = if self.car.drive().gear != gear { GEAR_WORD_HOLD } else { (self.gear_word - dt).max(0.0) };
        if let Some(contacts) = self.contacts.as_mut() {
            let hit = contacts.step(dt, &mut self.car, world);
            self.character_hit |= hit.character_hit;
            let (pose, mass) = (self.car.pose(), self.car.body().mass);
            let strike = self.damage.as_mut().and_then(|d| d.step(&pose, &contacts.crushes));
            if !contacts.crushes.is_empty() {
                self.apply_damage_effects();
            }
            // A picture takes them; a headless run never does, so the list stops at a record's worth.
            if self.impacts.len() < rbr_recording::particles::MAX_EVENTS {
                self.impacts.extend(car_damage(&hit, mass, strike.as_ref()));
            }
        }
        // The wheels' loads wear the top mounts, rods and hubs, as the game's wheel step does every step.
        if let Some(damage) = self.damage.as_mut() {
            let changed = damage.wheel_loads(&self.car.wheel_loads(), dt) | damage.arms(self.car.arm_bend());
            // The rim's pinch cuts a tyre, or not, by the level; the tyres' air is the part words.
            for (w, cut) in damage.punctures(self.car.tyre_pinch(), self.car.tyre_leaking()).into_iter().enumerate() {
                if let Some(pinch) = cut {
                    self.car.puncture_tyre(w, pinch);
                }
            }
            damage.set_tyres(self.car.tyre_deflation());
            if changed {
                self.apply_damage_effects();
            }
        }
        // After the body's step, as NGP's `step_car` raycasts into the walls after the solid's. The shape and hull
        // are local to the body origin, so the latch's spokes take the car at its origin (`car.pose()`); the wall is
        // queried and clamped at the whole car's centre of gravity (`pose`, as the game reads the car); and the
        // impulse is applied at the sprung centre of gravity (`collision_body().cg`, the point our body turns
        // about), so the clamp adds no torque.
        let (origin, pose, body) = (self.car.pose(), self.pose(), self.car.collision_body());
        self.walls.lane(&origin, &body.shape, self.car.body_hull(), world);
        if let Some(impulse) = self.walls.step(dt, &pose, body.mass, world) {
            self.car.apply_impulse(origin.to_world(body.cg), impulse);
        }
        self.hint = self.line.progress(self.pose().position, self.hint);
        let latched = self.damage.as_ref().map_or([true; 2], Damage::doors_latched);
        self.doors.step(dt, &self.pose(), latched);
        self.seat.step(dt, &self.pose());
    }

    /// The side doors' hinge angles, for the picture.
    pub fn doors(&self) -> [rbr_recording::detach::DoorAngle; 2] {
        self.doors.angles()
    }

    /// The game's `control` before a step through the outside assistance: a call for help asks to stop first or
    /// starts the assistance ([`Rescue::control`]); the control the car takes.
    pub fn assisted(&mut self, control: CarControl) -> CarControl {
        let (pose, line, hint) = (self.pose(), &self.line, self.hint);
        self.rescue.control(control, pose.speed(), || lane_test(line, hint, &pose))
    }

    /// The assistance without the stop check (the fall rescue).
    pub fn assist(&mut self) {
        let (pose, line, hint) = (self.pose(), &self.line, self.hint);
        self.rescue.assist(|| lane_test(line, hint, &pose));
    }

    /// The assistance a script character's box gives when the assistance gate is shut ([`Rescue::assist_held`]).
    pub fn assist_held(&mut self) {
        self.rescue.assist_held();
    }

    /// Whether the last steps reached a script character's box (once for each time), cleared by the call.
    pub fn take_character_hit(&mut self) -> bool {
        std::mem::take(&mut self.character_hit)
    }

    /// After a step of `dt`: the assistance's countdown, and the placement when it runs out ([`Physical::rescue`]).
    pub fn after_assisted_step(&mut self, dt: f32, world: &mut dyn WorldQuery) {
        let on_ground = self.car.wheels().iter().filter(|w| w.on_ground).count();
        if self.rescue.after_step(dt, on_ground) {
            self.rescue(world, dt);
        }
    }

    /// The engine fires and damage speech codes the impacts raised since the last picture (SND1's words).
    pub fn take_damage_emits(&mut self) -> (u32, u32) {
        self.damage.as_mut().map_or((0, 0), Damage::take_emits)
    }

    /// The body's hits since the last picture, as the damage handler would have emitted them (PEV1's kind 1).
    pub fn take_impacts(&mut self) -> Vec<CarDamage> {
        std::mem::take(&mut self.impacts)
    }

    /// The brake walls' state: the wall contact time the game's stuck check reads, and the last step's emit.
    pub fn walls(&self) -> &Walls {
        &self.walls
    }

    /// The wall contact time cleared (the stuck check's assistance, [`rbr_gameplay::stuck`]).
    pub fn clear_wall_contact(&mut self) {
        self.walls.clear();
    }

    /// The outside assistance's code the last steps emitted, for the step's sample.
    pub fn take_outside_assistance(&mut self) -> Option<u32> {
        self.rescue.take_code()
    }

    /// The HUD's signals since the last picture: no stand-still count (NGP's stuck check is not ported), the car
    /// problem a call for help raised.
    pub fn take_hud_signals(&mut self) -> (Option<[u32; 2]>, Option<u32>) {
        (None, self.rescue.take_problem())
    }

    /// The assistance's placement: on the drive line at the car's progress (NGP's `run_countdown`: the line's
    /// point and tangent there), facing along the line, on the ground under it and settled at rest as at the start
    /// (`place_at`; the props it moved onto the road there go back to their places, the others stay). No placement
    /// where the line has no ground under it.
    pub fn rescue(&mut self, world: &mut dyn WorldQuery, dt: f32) {
        let (index, t) = (self.hint.max(0.0).trunc(), self.hint.max(0.0).fract());
        let point = hermite_point_f32(&self.line, index as i32, t);
        let tangent = tangent_lerp_f32(&self.line, index as i32, t);
        match on_ground(&self.car, world, point, tangent) {
            Some(pose) => {
                // The road cleared of the props the car moved there, which would hold it up off its wheels.
                if let Some(contacts) = self.contacts.as_mut() {
                    contacts.clear_props(&self.car, &pose);
                }
                self.place_at(pose, self.hint, Some((world, dt)));
            }
            None => {
                eprintln!("rbr-standalone: no ground under the drive line at {:.2}: the car is not placed", self.hint)
            }
        }
    }

    /// The car's pose as the game reads it: at its centre of gravity, as NGP's car's position is (the frame, the
    /// HUD, the timing and the progress read it, and the autopilot drives by it).
    pub fn pose(&self) -> CarPose {
        let body = self.car.body();
        self.car.pose().at_point(body.cg, body.angular_velocity)
    }

    /// The wheels' reads with their anchors from the centre of gravity (the frame's car frame, [`Physical::pose`]).
    pub fn wheels(&self) -> [WheelRead; 4] {
        let cg = self.car.body().cg;
        self.car.wheels().map(|mut w| {
            w.pose.anchor = std::array::from_fn(|i| w.pose.anchor[i] - cg[i]);
            w
        })
    }

    /// The drive-line parameter after the last step.
    pub fn parameter(&self) -> f32 {
        self.hint
    }

    /// The rev limit, rpm.
    pub fn rev_limit_rpm(&self) -> f32 {
        self.car.drive().rev_limit * 30.0 / std::f32::consts::PI
    }

    /// How many forward gears the box has.
    pub fn top_gear(&self) -> i32 {
        self.car.top_gear()
    }
}

/// Ours (G, presentation): how long the sound's starter word stays up after the starter last turned the engine, s. The
/// starter spins the dead engine to cranking speed in about 25 ms, shorter than a live frame can be (a picture reads
/// the word once), so the word would be missed.
const STARTER_WORD_HOLD: f32 = 0.1;

/// Ours (G, presentation): how long the sound's gear-change word stays up after the gear changed, s: long enough for the
/// next picture to read it (a step is shorter than a picture), gone before the next shift, whose click is its rise.
const GEAR_WORD_HOLD: f32 = 0.03;

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_car_spec::car::Car as SpecCar;
    use rbr_car_spec::fixture::checks_spec;
    use rbr_world::drive_line::DriveLinePoint;
    use rbr_world::stage::typed::LineEntry;
    use rerbr_car_contract::{BrakeWallHit, CarPhysics, GroundHit, SurfaceRead, WorldQuery};
    use rerbr_car_physics::catalogue;
    use std::cell::Cell;

    /// The flat plane with (or without) a brake wall, recording the wall query and the spokes' centre.
    struct WallPlane {
        wall: Option<BrakeWallHit>,
        queried: Cell<Option<[f32; 2]>>,
        spokes_from: Cell<Option<[f32; 3]>>,
    }

    impl WallPlane {
        fn new(wall: Option<BrakeWallHit>) -> WallPlane {
            WallPlane { wall, queried: Cell::new(None), spokes_from: Cell::new(None) }
        }
    }

    impl WorldQuery for WallPlane {
        fn ground(&self, from: [f32; 3], dir: [f32; 3], len: f32) -> Option<GroundHit> {
            rerbr_car_physics::support::FlatPlane.ground(from, dir, len)
        }
        fn surface(&self, tag: u32) -> SurfaceRead {
            rerbr_car_physics::support::FlatPlane.surface(tag)
        }
        fn brake_wall(&self, at: [f32; 2]) -> Option<BrakeWallHit> {
            self.queried.set(Some(at));
            self.wall
        }
        fn brake_wall_crossed(&self, from: [f32; 3], _ends: &[[f32; 3]]) -> bool {
            self.spokes_from.set(Some(from));
            false
        }
    }

    /// A straight three-point drive line along world x, enough for the progress search.
    fn drive_line() -> DriveLine {
        let point = |x: f32| DriveLinePoint {
            position: rbr_world::math::vec::Vec4 { x, y: 0.0, z: 0.0, w: 0.0 },
            tangent: rbr_world::math::vec::Vec4 { x: 1.0, y: 0.0, z: 0.0, w: 0.0 },
            distance: x,
            tag: 0,
        };
        DriveLine {
            entries: [0.0, 10.0, 20.0].into_iter().map(|x| LineEntry { point: point(x), spare: [0; 2] }).collect(),
            count: 3,
        }
    }

    fn physical(spec: &SpecCar, start: CarPose) -> Physical {
        let car = rerbr_car_physics::build(spec).expect("the Golf builds");
        Physical::new(car, spec, drive_line(), start)
    }

    /// A restart after a drive that wore and heated the tyres stands the car as its first start did, to the bit: the
    /// settle is on the start's tyres.
    #[test]
    fn a_restart_on_worn_tyres_stands_as_the_first_start_did() {
        let Some(spec) = checks_spec() else { return };
        let tyres = crate::car_tests::catalogue_tyres(&spec, 0, "tarmac", None).unwrap();
        let car = super::super::build::build_physical_car(&spec, &tyres, "curve", "tarmac", None).unwrap();
        let start = CarPose {
            position: [0.0, 0.0, car.origin_height_at_init()],
            orientation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
        };
        let mut world = WallPlane::new(None);
        let mut car = Physical::new(car, &spec, drive_line(), start);
        car.place(Some((&mut world, STEP)));
        let first = car.digest();
        // Thrown sideways and braked, the tyres scrub.
        car.place_at(CarPose { velocity: [20.0, 0.0, 0.0], ..start }, 0.0, None);
        for _ in 0..1440 {
            car.step(STEP, CarControl { brake: 1.0, ..CarControl::default() }, &mut world);
        }
        assert!(car.tyres().iter().all(|t| t.wear > 0.0), "{:?}", car.tyres());
        car.place(Some((&mut world, STEP)));
        assert_eq!(car.digest(), first);
    }

    /// The sound hears each wheel where the car has it: on its own side of the centre of gravity, on the ground.
    #[test]
    fn the_sound_has_the_wheels_where_they_stand() {
        let Some(spec) = checks_spec() else { return };
        let height = rerbr_car_physics::build(&spec).expect("the Golf builds").origin_height_at_init();
        let start = CarPose { position: [30.0, 40.0, height], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] };
        let mut car = physical(&spec, start);
        car.place(Some((&mut WallPlane::new(None), STEP)));
        let (sound, at) = (car.sound(), car.pose().position);
        for (k, block) in sound.tyres.iter().enumerate() {
            let [x, y, z] = std::array::from_fn(|i| f32::from_bits(block[0xc + i]));
            // Forward is -y, left +x.
            let (left, ahead) = (x - at[0], at[1] - y);
            assert!((0.6..0.9).contains(&(left * if k % 2 == 0 { 1.0 } else { -1.0 })), "{k}: {left}");
            assert!((0.7..1.8).contains(&(ahead * if k < 2 { 1.0 } else { -1.0 })), "{k}: {ahead}");
            assert!(z.abs() < 0.03, "{k}: {z}");
        }
    }

    /// A shift raises the sound's gear-change word for a moment, and braking moves the driver's head forward in the frame's
    /// seat words; a placement leaves neither.
    #[test]
    fn a_shift_clicks_once_and_braking_moves_the_driver() {
        let Some(spec) = checks_spec() else { return };
        let height = rerbr_car_physics::build(&spec).expect("the Golf builds").origin_height_at_init();
        let start = CarPose { position: [0.0, 0.0, height], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] };
        let mut car = physical(&spec, start);
        let mut world = WallPlane::new(None);
        let dt = 1.0 / 720.0;
        let click = |car: &Physical| f32::from_bits(car.sound().drivetrain[8]);
        let head = |car: &Physical| {
            rbr_recording::read_f32(&car.frame_bytes(), super::super::payload::CAR_SEAT_HEAD + 4).unwrap()
        };
        let mut rises = 0;
        for k in 0..720 {
            let was = click(&car);
            // Up into first, NGP's flag for one step.
            let flags = u32::from(k == 100);
            car.step(dt, CarControl { flags, clutch: 1.0, ..CarControl::default() }, &mut world);
            rises += u32::from(was == 0.0 && click(&car) > 0.0);
        }
        assert_eq!((car.car.drive().gear, rises, click(&car)), (1, 1, 0.0));
        car.place_at(CarPose { velocity: [0.0, -20.0, 0.0], ..start }, 0.0, None);
        assert_eq!((click(&car), head(&car)), (0.0, 0.0));
        for _ in 0..720 {
            car.step(dt, CarControl { brake: 1.0, clutch: 1.0, ..CarControl::default() }, &mut world);
        }
        assert!((-0.05..-0.002).contains(&head(&car)), "{}", head(&car));
    }

    /// The dash's oil and voltage are the car's own, the sound's voltage the same one.
    #[test]
    fn the_dash_reads_the_oil_and_the_voltage() {
        let Some(spec) = checks_spec() else { return };
        let height = rerbr_car_physics::build(&spec).expect("the Golf builds").origin_height_at_init();
        let start = CarPose { position: [0.0, 0.0, height], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] };
        let mut car = physical(&spec, start);
        for _ in 0..200 {
            car.step(STEP, CarControl::default(), &mut WallPlane::new(None));
        }
        let dash = car.dash_state();
        let oil = dash.oil.expect("our car has oil");
        assert!(dash.engine_runs && (80.0..100.0).contains(&oil.temperature), "{oil:?}");
        assert!((1.0..4.7).contains(&oil.pressure), "an idling engine's: {oil:?}");
        let volts = dash.battery * rbr_recording::sound::BATTERY_SCALE;
        assert!((volts - 13.8).abs() < 1e-4 && (car.sound().battery - volts).abs() < 1e-4, "{volts}");
        car.starter_word = STARTER_WORD_HOLD;
        assert!((car.volts() - 10.5).abs() < 1e-4, "the starter pulls it down");
    }

    /// A low rock in the left front's way at 60 km/h: it stands against the wheel (the body passes over it), and the arm it
    /// bends is the level's: broken at Realistic, bent at Safe, whole at Off, on the same way.
    #[test]
    fn a_rock_bends_the_arm_of_the_wheel_that_meets_it_by_the_level() {
        let Some(spec) = checks_spec() else { return };
        let height = rerbr_car_physics::build(&spec).expect("the Golf builds").origin_height_at_init();
        let start =
            CarPose { position: [0.0, 0.0, height], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0, -16.7, 0.0] };
        let run =
            |level: u32| {
                // The catalogue's tyre on its rim, as the game's cars have.
                let tyres = catalogue::boxes(&catalogue::sized(&spec, 0, "tarmac", None).expect("a tyre"));
                let options = rerbr_car_physics::BuildOptions { tyres, ..Default::default() };
                let car = rerbr_car_physics::build_with(&spec, options).expect("the Golf builds");
                let mut car = Physical::new(car, &spec, drive_line(), start);
                let [x, y, _] = car.car.wheels()[0].pose.centre();
                let rock: Vec<[f32; 3]> = (0..8)
                    .map(|k| {
                        let side = |bit: u32, low: f32, high: f32| if k >> bit & 1 == 0 { low } else { high };
                        [side(0, x - 0.2, x + 0.2), side(1, y - 2.4, y - 2.0), side(2, -0.2, 0.18)]
                    })
                    .collect();
                let rock = [rerbr_contacts::Placement {
                    key: 0,
                    vertices: &rock,
                    orientation: [0.0, 0.0, 0.0, 1.0],
                    position: [0.0; 3],
                }];
                let fixed = std::sync::Arc::new(rerbr_contacts::Scenery::of(rock));
                car = car.with_contacts(StageObjects { fixed, ..StageObjects::default() }, None).with_damage(
                    Damage::new(level, None, 1000.0, super::super::damage::Zones::Octants { centre: [0.0; 3] }),
                );
                for _ in 0..200 {
                    car.step(1.0 / 720.0, CarControl::default(), &mut WallPlane::new(None));
                }
                car.damage().unwrap().effects().control_arm
            };
        let [off, safe, real] = [0, 1, 3].map(run);
        assert_eq!(off, [0.0; 4]);
        assert!(safe[0] > 0.05 && safe[0] < 0.5, "{safe:?}");
        assert_eq!((real[0], real[1]), (1.0, 0.0), "{real:?}");
    }

    /// The wall's clamp on the physical car: queried at the whole car's centre of gravity, its spokes from the
    /// body origin, and its impulse applied at the sprung centre, so the whole centre's velocity into the wall
    /// is taken out and no torque is added (the twin without the wall steps identically otherwise). On the checks' car: its
    /// hubs stand off its centre of gravity, so its sprung and whole centres differ.
    #[test]
    fn the_wall_impulse_clamps_the_whole_centre_without_torque() {
        let Some(spec) = checks_spec() else { return };
        let probe = rerbr_car_physics::build(&spec).expect("the Golf builds");
        let (whole, sprung) = (probe.body().cg, probe.collision_body().cg);
        assert!(
            whole.iter().zip(sprung).any(|(w, s)| (w - s).abs() > 0.01),
            "precondition: sprung {sprung:?} must differ from whole {whole:?}"
        );
        let start = CarPose {
            position: [10.0, 0.0, probe.origin_height_at_init()],
            orientation: [0.0, 0.0, 0.0, 1.0],
            velocity: [-10.0, 0.0, 0.0],
        };
        drop(probe);
        let mut walled = physical(&spec, start);
        let mut plain = physical(&spec, start);
        let hit = BrakeWallHit {
            normal: [1.0, 0.0],
            perpendicular: 0.05,
            penetration: 0.8,
            counts: true,
            emits: false,
            crossed: false,
            clamp_limit: 0.05,
            clamp_scale: 0.5,
        };
        let mut wall_world = WallPlane::new(Some(hit));
        let mut flat_world = WallPlane::new(None);
        walled.step(STEP, CarControl::default(), &mut wall_world);
        plain.step(STEP, CarControl::default(), &mut flat_world);

        // The wall query uses the whole car's centre of gravity. The spokes start at the box centre
        // transformed from the body origin, which is 1.54 m from the whole centre along y.
        let (cg, origin) = (walled.pose(), walled.car.pose());
        assert!((cg.position[1] - origin.position[1]).abs() > 0.5, "precondition: the centres differ");
        let queried = wall_world.queried.get().expect("the wall was queried");
        assert!(
            (queried[0] - cg.position[0]).abs() < 1e-4 && (queried[1] - cg.position[1]).abs() < 1e-4,
            "{queried:?} against the whole centre {:?}",
            cg.position
        );
        let from = wall_world.spokes_from.get().expect("the spokes were cast");
        let spokes_at = origin.to_world(walled.car.collision_body().shape.centre);
        assert!(
            from.iter().zip(spokes_at).all(|(a, b)| (a - b).abs() < 1e-4),
            "{from:?} against the origin pose's shape centre {spokes_at:?}"
        );

        // The clamp took the whole centre's velocity into the wall out; the twin without the wall kept it.
        assert!(walled.walls().last.acted, "the wall acted");
        assert!(plain.pose().velocity[0] < -5.0, "plain vx {}", plain.pose().velocity[0]);
        assert!(walled.pose().velocity[0].abs() < 0.05, "walled vx {}", walled.pose().velocity[0]);

        // And it added no torque: the angular velocities match the twin's, where applying at the whole centre
        // (standing off the sprung one by a few centimetres) would also rotate the car.
        let (aw, ap) = (walled.car.body().angular_velocity, plain.car.body().angular_velocity);
        assert!(aw.iter().zip(ap).all(|(a, b)| (a - b).abs() < 5e-3), "{aw:?} against {ap:?}");
    }
}

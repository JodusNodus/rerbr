//! The scripted events on the stage's actors (`notes/gameplay.md` "Scripted events"): the car-flip spectators and
//! camera, and the bird strike's windscreen point. The rescue helicopter is ours ([`crate::rescue`]).

use super::load::Role;
use super::scripted::{self, Event, Flip, HostCall};
use super::{Characters, OnLine};
use glam::{Mat4, Vec3};

impl Characters {
    /// The scripted events since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// The flip spectators for one frame (the HUD tick follows the frame's steps).
    pub(super) fn scripted(&mut self, car: OnLine, dt: f32) {
        let emitted = match (self.assist, car.assist) {
            (Some(before), Some(now)) => now.emitted(before),
            _ => None,
        };
        if car.assist.is_some() {
            self.assist = car.assist;
        }
        match self.flip_timer.tick(dt, emitted) {
            Some(Flip::Start(code)) => self.flip_start(car, code),
            Some(Flip::End) => {
                // The camera's handler goes back to the mode before (ours: also while the helicopter runs, whose
                // camera comes first, `scripted_camera`).
                self.flip_camera = None;
                // flag 1: every active spectator is released.
                for actor in &mut self.actors {
                    if matches!(actor.spawn.role, Role::Flip(_)) {
                        actor.active = false;
                    }
                }
                self.events.push(Event::FlipEnd);
            }
            None => {}
        }
    }

    /// Gives the flip camera the stage's collision mesh to probe; without it the camera stands where its offset puts it.
    pub fn set_probe(&mut self, probe: Option<std::sync::Arc<crate::stage_probe::StageProbe>>) {
        self.probe = probe;
    }

    /// The car-flip camera (mode 13, `FUN_00487980`) while the spectators run, with field of view `fov` (the mode
    /// sets the game's 75).
    pub fn flipcam(&self, fov: f32) -> Option<crate::camera::Lens> {
        let (eye, look) = self.flip_camera?;
        Some(crate::camera::Lens {
            eye,
            forward: (look - eye).normalize_or(Vec3::Z),
            up: Vec3::Y,
            fov,
            near: crate::coords::NEAR,
        })
    }

    /// The flip handler's start (0x43d550): the group's spectators shown, their clip from its start. Ours: our helpers
    /// at the car's side pushing it ([`super::crowd::flip_spot`]), where the retail ones stood at the car's driveline
    /// point and ran their clip's way.
    fn flip_start(&mut self, car: OnLine, code: u32) {
        let (group, turn) = scripted::flip_group(code);
        let Some(point) = self.track_point(car.track) else { return };
        // The camera's handler of the same signal (ours: also while the helicopter runs, whose camera comes first).
        let physics = |v: Vec3| Vec3::new(v.x, v.z, v.y);
        let probe = self.probe.as_deref();
        let segment = |a, b| probe.and_then(|p| p.segment(a, b)).map(|hit| hit.point);
        self.flip_camera = scripted::flip_camera(physics(point), physics(car.direction), code, segment)
            .map(|(eye, look)| (physics(eye), physics(look)));
        let ground = |at: Vec3| {
            let p = physics(at);
            segment(p + Vec3::Z * 3.0, p - Vec3::Z * 4.0).map(|hit| hit.z)
        };
        for actor in &mut self.actors {
            let Role::Flip(n) = actor.spawn.role else { continue };
            if !group.contains(&n) {
                continue;
            }
            let (at, yaw) = super::crowd::flip_spot(car.position, point, car.direction, turn, n - group.start, ground);
            actor.placement = Mat4::from_translation(at) * Mat4::from_rotation_y(yaw);
            actor.clip = Some((super::crowd::Clip::Push as usize, self.time));
            actor.state = 0.0;
            actor.active = true;
        }
        self.events.push(Event::FlipStart(code));
    }

    /// The driveline's point at the car's driveline position `track` (`Split17C`'s `BlendB`), in stage axes.
    fn track_point(&self, track: f32) -> Option<Vec3> {
        let i = (track.max(0.0) as usize).min(self.driveline.len().checked_sub(1)?);
        let a = &self.driveline[i].vectors[0];
        let b = &self.driveline.get(i + 1).unwrap_or(&self.driveline[i]).vectors[0];
        let t = track - i as f32;
        let p = Vec3::new(a.x, a.y, a.z).lerp(Vec3::new(b.x, b.y, b.z), t.clamp(0.0, 1.0));
        Some(Vec3::new(p.x, p.z, p.y))
    }

    /// `E02AnimUpdate`'s pair loop for a character placed at the car. `c` (the bird strike's only flag) moves it to
    /// `g_e02167ea40`, which is the 2D effect system's `+0x190` (the system is the static at 0x167e8b0): the
    /// windscreen point in the world, which `SetupDx` (0x5f6820) puts through the car's matrix every frame. The
    /// character keeps its turn. Ours: `a` and `b` (no script sets them) put it at the car's position, turned to the
    /// driveline's heading; without a windscreen, `c` uses the car's position.
    pub(super) fn place_at_car(&mut self, i: usize) {
        let Some(car) = self.car else { return };
        let Some(HostCall::PlaceAtCar { translate, rotate, strike }) = self.actors[i].at_car else { return };
        let strike_point = self.strike_point();
        let heading = scripted::flip_heading([car.direction.x, car.direction.z, car.direction.y], false);
        let actor = &mut self.actors[i];
        let (scale, turn, mut at) = actor.placement.to_scale_rotation_translation();
        let mut turn = turn;
        if translate {
            at = car.position;
        }
        if rotate {
            turn = glam::Quat::from_rotation_y(heading);
        }
        if strike {
            at = strike_point.unwrap_or(car.position);
        }
        actor.placement = Mat4::from_scale_rotation_translation(scale, turn, at);
    }

    /// The car's windscreen chart and the model-to-body matrix its points go through ([`crate::glass::CarGlass`],
    /// [`crate::playback::Playback::model_to_car`]), for the bird strike's point.
    pub fn set_windscreen(&mut self, windscreen: crate::glass::Windscreen, model_to_car: Mat4) {
        self.windscreen = Some((windscreen, model_to_car));
    }

    pub(super) fn windscreen_ratio(&self) -> f32 {
        self.windscreen.as_ref().map_or(1.0, |(w, _)| w.ratio())
    }

    /// The windscreen point in stage space: `RandPair`'s point read as fractions of the chart, across from its low
    /// side and up (ours: `SetupBig` builds its frame from four corner points not traced to the car's glass).
    pub(super) fn strike_point(&self) -> Option<Vec3> {
        let car = self.car?;
        let (windscreen, model_to_car) = self.windscreen.as_ref()?;
        let (x, y) = self.strike_at;
        let model = windscreen.at_fraction(glam::Vec2::new(x / windscreen.ratio().max(1e-6), y));
        Some((car.body * *model_to_car).transform_point3(model))
    }
}

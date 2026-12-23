//! The scripted events on the stage's actors (`notes/gameplay.md` "Scripted events"): the outside assistance's recovery
//! (ours, [`crate::recovery`]) and the bird strike's windscreen point. The rescue helicopter is ours
//! ([`crate::rescue`]).

use super::load::Role;
use super::scripted::{self, Event, HostCall};
use super::{Characters, OnLine};
use crate::camera::Lens;
use crate::particles::Fall;
use crate::playback::Playback;
use crate::recovery::{self, About, Call, Recovery, Scene, Staged};
use crate::rescue::site::local_probe;
use crate::stage::Stage;
use glam::{Mat4, Vec3};

impl Characters {
    /// The scripted events since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// The outside assistance for one frame: a call starts a recovery ([`crate::recovery`]), whose crew stands where its
    /// scene has them now.
    pub(super) fn recover(&mut self, car: OnLine, dt: f32) {
        let emitted = match (self.assist, car.assist) {
            (Some(before), Some(now)) => now.emitted(before),
            _ => None,
        };
        if car.assist.is_some() {
            self.assist = car.assist;
        }
        if let Some(code) = emitted {
            // Its left side's height says which side it lies on.
            let left = car.body.x_axis.y;
            let side = (left.abs() > 0.5).then_some(-left.signum());
            self.recovery = Some(Recovery::new(Call { at: self.time, over: code == 1, side }));
            self.events.push(Event::RecoveryCalled(code));
        }
        if self.recovery.as_ref().is_some_and(|recovery| recovery.over(self.time, car.position)) {
            self.recovery = None;
            self.place_crew();
        }
        let Some(recovery) = &self.recovery else { return };
        let (t, scene) = (recovery.since(self.time), recovery.scene.as_ref());
        if let Some(scene) = scene.filter(|scene| scene.landed().is_some_and(|at| t - dt < at && at <= t)) {
            self.events.push(Event::RecoveryLanded(scene.place()));
            let wheels = scene.falls_on().into_iter();
            self.falls.extend(wheels.map(|(wheel, at)| Fall { frame: self.frames, wheel, at }));
        }
        self.place_crew();
    }

    /// Puts a recovery's crew where its scene has them now; away without one.
    fn place_crew(&mut self) {
        let shown = self.recovery.as_ref().zip(self.car);
        let shown = shown.and_then(|(r, car)| Some((r.scene.as_ref()?, r.since(self.time), car.body)));
        for actor in &mut self.actors {
            let Role::Recovery(k) = actor.spawn.role else { continue };
            actor.moment = shown.and_then(|(scene, t, body)| scene.helper(k, t, &body));
            actor.active = actor.moment.is_some();
            if let Some(moment) = actor.moment {
                actor.placement = moment.placement;
            }
        }
    }

    /// Plans the scene of a recovery whose car the physics has placed ([`Scene::plan`]), with the `playback`'s car on
    /// the `stage`.
    pub fn plan_recovery(&mut self, stage: &Stage, playback: &Playback) {
        let placed = self.assist.is_some_and(|assist| assist.countdown <= 0.0);
        let (Some(recovery), Some(car)) = (&mut self.recovery, self.car) else { return };
        if !placed || recovery.planned {
            return;
        }
        let started = std::time::Instant::now();
        // Not our people, who are looked at by where they stand; the stage's props are in the way.
        let ours = self.actors.iter().filter(|actor| actor.spawn.load.starts_with("ours:"));
        let skip: Vec<usize> = ours.flat_map(|actor| &actor.slots).copied().collect();
        let centre = Vec3::new(car.position.x, car.position.z, car.position.y);
        let probe =
            |cut_out| local_probe(&stage.meshes, &skip, self.probe.as_deref(), (centre, recovery::REACH), cut_out);
        let standing = self.actors.iter().filter(|actor| actor.active && actor.spawn.role == Role::Stage);
        let people = standing.map(|actor| actor.placement.w_axis.truncate());
        let people = people.filter(|at| at.distance(car.position) < recovery::REACH).collect();
        let road = road_near(&self.driveline, car.position);
        let about = About { ground: probe(false), blocks: probe(true), people, road };
        let probed = started.elapsed();
        recovery.scene = Scene::plan(&recovery.call, &playback.shape(stage), &car.body, &self.rigs, &about);
        recovery.planned = true;
        eprintln!(
            "recovery: {}, seen {:.2} of 1, planned in {:.0} ms ({:.0} probing)",
            if recovery.call.over { "righting" } else { "pushing" },
            recovery.scene.as_ref().map_or(0.0, Scene::score),
            started.elapsed().as_secs_f64() * 1000.0,
            probed.as_secs_f64() * 1000.0
        );
        self.place_crew();
    }

    /// The recovery's scene, once planned, and the seconds since its call.
    fn recovering(&self) -> Option<(&Scene, f32)> {
        let recovery = self.recovery.as_ref()?;
        Some((recovery.scene.as_ref()?, recovery.since(self.time)))
    }

    /// The recovery's camera while its scene runs.
    pub fn recovery_lens(&self) -> Option<Lens> {
        let (scene, t) = self.recovering()?;
        scene.lens(t)
    }

    /// The car as the recovery's scene has it.
    pub fn recovery_car(&self) -> Option<Staged> {
        let (scene, t) = self.recovering()?;
        scene.car(t, &self.car?.body)
    }

    /// Where a recovery's crew cheers, stage axes.
    pub fn cheering(&self) -> Option<Vec3> {
        let (scene, t) = self.recovering()?;
        scene.cheers(t).then(|| scene.place())
    }

    /// The wheels a recovery's car fell on since the last call.
    pub fn take_falls(&mut self) -> Vec<Fall> {
        std::mem::take(&mut self.falls)
    }

    /// How dark the recovery's cuts make the picture, 0 to 1.
    pub fn recovery_shade(&self) -> f32 {
        self.recovery.as_ref().map_or(0.0, |recovery| recovery.shade(self.time))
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
        let heading = scripted::heading([car.direction.x, car.direction.z, car.direction.y]);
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

/// The driveline within 30 m of `at`, a point about every eighth of its records' spacing (stage axes).
fn road_near(records: &[rbr_formats::trk::DriveLineRecord], at: Vec3) -> Vec<Vec3> {
    let stage = |v: rbr_formats::trk::Vec3| Vec3::new(v.x, v.z, v.y);
    let near = |v: Vec3| Vec3::new(v.x - at.x, 0.0, v.z - at.z).length() < 30.0;
    let pairs = records.windows(2).map(|w| [&w[0], &w[1]]);
    let points = pairs.flat_map(|[a, b]| {
        let (from, to) = (stage(a.vectors[0]), stage(b.vectors[0]));
        let long = from.distance(to);
        let along = [a, b].map(|r| stage(r.vectors[1]).normalize_or_zero() * long);
        (0..8).map(move |k| super::crew::hermite(from, along[0], to, along[1], k as f32 / 8.0))
    });
    points.filter(|&p| near(p)).collect()
}

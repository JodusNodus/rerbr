//! The rescue helicopter (ours, `notes/renderer.md` "Rescue helicopter"): our own model ([`model`]) and call-out on
//! every stage, retail, community or converted, with or without a game install, in place of the retail scripts'
//! (`load_rescuechopper.lua`, no retail file read). Presentation only: it reads the drive's frames and the stage,
//! and writes nothing back.
//!
//! - **The call.** The game flow's call (`rbr_gameplay::flow`: retire codes 1 and 2, a rally incident with the
//!   assistance gate shut), the viewer's `--rescue-at STEP` or its key. The flow ends the race
//!   [`HELICOPTER_TIME`] after the call, as the retail helicopter's `Tic` did.
//! - **The landing.** On the next frame the site and the way in are planned from the car's place ([`site::plan`]):
//!   clear flat ground near the car off the road, seeded by the drive's seed and the call's step.
//! - **The flight** ([`flight`]): in, slowing down, down onto the site at [`flight::LAND`] s; the rotors wind down
//!   and it stays (the retail one stayed on the ground). The helicam (mode 8) stands between the site and the car
//!   and follows it while the flow runs it; its dust is the retail emitter's ([`scripted::Burst`]).

pub mod flight;
pub mod model;
pub mod site;

use crate::camera::Lens;
use crate::characters::random::CrtRand;
use crate::characters::scripted::{self, Burst, Event, Smoke};
use crate::characters::Thrown;
use crate::playback::Sample;
use crate::renderer::{mesh_bounds, Renderer};
use crate::stage::{Stage, TextureSet};
use crate::stage_probe::StageProbe;
use glam::{Mat4, Quat, Vec2, Vec3};
use rbr_formats::trk::DriveLineRecord;
use std::sync::Arc;

/// How long the helicam runs after the call: the flow's time to the bystander retire.
pub const HELICOPTER_TIME: f32 = rbr_gameplay::flow::HELICOPTER_TIME;
/// How far round the car the search reads the stage's foliage, metres.
const COVER_REACH: f32 = 130.0;
/// The body's middle over the skids, metres (the sound's and the camera's point).
const BODY: f32 = 1.5;

/// One call-out: when it was called (the frame's end time) and its plan.
#[derive(Debug, Clone, PartialEq)]
struct Run {
    start: f64,
    plan: site::Plan,
}

/// The stage's rescue helicopter.
pub struct Helicopter {
    parts: Vec<model::Part>,
    /// Stage mesh indices, one per part ([`Helicopter::locate`]), and the matrix each was last given.
    slots: Vec<usize>,
    given: Vec<Option<Mat4>>,
    shown: bool,
    probe: Option<Arc<StageProbe>>,
    posts: Vec<crate::roadside::Post>,
    driveline: Vec<DriveLineRecord>,
    seed: u32,
    rescue_step: Option<u32>,
    called: bool,
    frames: usize,
    time: f64,
    run: Option<Run>,
    smoke_kind: Option<Smoke>,
    burst: Burst,
    crt: CrtRand,
    smoke: Vec<Thrown>,
    events: Vec<Event>,
}

impl Helicopter {
    /// The helicopter of stage `name`, its meshes (hidden until called) and textures added to `stage`; `seed` seeds
    /// the landing's picks (the drive's `--seed`). Call [`Helicopter::locate`] once every other mesh is in the stage.
    pub fn load(
        data: &rbr_formats::data::Data,
        name: &str,
        stage: &mut Stage,
        seed: u32,
    ) -> Result<Helicopter, String> {
        let taken = stage.textures.keys().filter(|key| key.set == TextureSet::Character);
        let first = taken.map(|key| key.index + 1).max().unwrap_or(0);
        let model = model::load(first)?;
        stage.textures.extend(model.textures);
        stage.meshes.extend(model.parts.iter().map(|p| p.mesh.clone()));
        stage.meshes.sort_by_key(|mesh| mesh.layer);
        Ok(Helicopter {
            given: vec![None; model.parts.len()],
            parts: model.parts,
            slots: Vec::new(),
            shown: true,
            probe: None,
            posts: Vec::new(),
            driveline: driveline(data, name),
            seed,
            rescue_step: None,
            called: false,
            frames: 0,
            time: 0.0,
            run: None,
            smoke_kind: crate::stage::sky_map(name).and_then(scripted::smoke),
            burst: Burst::default(),
            crt: CrtRand::srand(seed),
            smoke: Vec::new(),
            events: Vec::new(),
        })
    }

    /// Finds the parts' meshes in `stage` (adding meshes sorts it), by their vertices as added.
    pub fn locate(&mut self, stage: &Stage) {
        let mut taken = vec![false; stage.meshes.len()];
        self.slots = self
            .parts
            .iter()
            .filter_map(|part| {
                let k = stage.meshes.iter().enumerate().position(|(k, m)| !taken[k] && *m == part.mesh)?;
                taken[k] = true;
                Some(k)
            })
            .collect();
    }

    /// The stage's collision mesh and the `.trk`'s trees and poles, for the landing's checks; without a collision
    /// mesh it lands ahead of the car ([`site::Tier::Fallback`]).
    pub fn set_ground(&mut self, probe: Option<Arc<StageProbe>>, posts: Vec<crate::roadside::Post>) {
        self.probe = probe;
        self.posts = posts;
    }

    /// Calls the helicopter on the next frame stepped.
    pub fn call(&mut self) {
        self.called = true;
    }

    /// Calls the helicopter when the drive reaches step counter `step` (ours, for checks and captures).
    pub fn set_rescue_step(&mut self, step: Option<u32>) {
        self.rescue_step = step;
    }

    /// Starts over: no helicopter.
    pub fn reset(&mut self) {
        self.called = false;
        self.frames = 0;
        self.time = 0.0;
        self.run = None;
        self.burst = Burst::default();
        self.smoke.clear();
        self.events.clear();
    }

    /// Steps through the playback frames up to the one showing (`shown`), as `Characters::follow`; a call is planned
    /// on its frame with the stage's foliage (`stage`) and the people standing on it (`people()`, stage axes, asked
    /// for then). A drive shown from an earlier frame starts over.
    pub fn follow<'a>(
        &mut self,
        frames: impl Iterator<Item = (f64, &'a Sample)>,
        shown: usize,
        stage: &Stage,
        people: impl Fn() -> Vec<Vec3>,
    ) {
        if shown + 1 < self.frames {
            self.reset();
        }
        for (end, sample) in frames.skip(self.frames).take((shown + 1).saturating_sub(self.frames)) {
            // On the first frame at or past it: a live drive's frames skip steps.
            if self.run.is_none() && self.rescue_step.is_some_and(|step| sample.step >= step) {
                self.called = true;
            }
            if std::mem::take(&mut self.called) {
                self.start(end, sample, stage, &people());
            }
            let dt = (end - self.time).max(0.0) as f32;
            self.time = end;
            self.burst(dt);
            self.frames += 1;
        }
    }

    /// Plans the landing for the car of `sample`.
    fn start(&mut self, time: f64, sample: &Sample, stage: &Stage, people: &[Vec3]) {
        let started = std::time::Instant::now();
        let car = Vec3::from(sample.car.position);
        let velocity = Vec3::from(sample.car.velocity).truncate();
        let along = rbr_gameplay::driveline::sample_direction(&self.driveline, sample.track)
            .map(|[x, y, _]| Vec2::new(x, y))
            .filter(|d| d.length_squared() > 1e-6)
            .unwrap_or(velocity);
        let road: Vec<Vec3> = self
            .driveline
            .iter()
            .map(|r| Vec3::new(r.vectors[0].x, r.vectors[0].y, r.vectors[0].z))
            .filter(|p| p.truncate().distance(car.truncate()) < COVER_REACH + 20.0)
            .collect();
        let cover = site::Cover::near(&stage.meshes, &self.slots, car, COVER_REACH);
        let people: Vec<Vec3> = people.iter().map(|p| Vec3::new(p.x, p.z, p.y)).collect();
        let probe = site::local_probe(&stage.meshes, &self.slots, self.probe.as_deref(), car, COVER_REACH);
        let ground = site::Ground { probe: &probe, road: &road, cover: &cover, posts: &self.posts, people: &people };
        let plan = site::plan(&ground, car, along, site::mix(self.seed ^ sample.step.wrapping_mul(0x9e37_79b9)));
        let at = plan.flight.site;
        eprintln!(
            "rescue: called at step {}: lands {:?} at ({:.1}, {:.1}, {:.1}), {:.0} m from the car, cruise {:.0} m, seen from \
             {:.1} \
             (spots passed over: {:?}; planned in {:.0} ms)",
            sample.step,
            plan.tier,
            at.x,
            at.y,
            at.z,
            at.truncate().distance(car.truncate()),
            plan.flight.cruise,
            plan.eye,
            plan.rejected,
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.run = Some(Run { start: time, plan });
        self.burst = Burst::default();
        self.events.push(Event::RescueCalled(stage_axes(at)));
    }

    /// The landing planned at the call, once called.
    pub fn plan(&self) -> Option<&site::Plan> {
        self.run.as_ref().map(|run| &run.plan)
    }

    /// Seconds since the call, while called.
    fn since(&self) -> Option<f32> {
        self.run.as_ref().map(|run| (self.time - run.start) as f32)
    }

    /// Whether the call-out runs: the flow's [`HELICOPTER_TIME`] from the call (the helicam's time, its dust's).
    pub fn active(&self) -> bool {
        self.since().is_some_and(|t| t < HELICOPTER_TIME)
    }

    /// The helicopter's body in stage space while it is on the stage (the sound's source).
    pub fn position(&self) -> Option<Vec3> {
        let (run, t) = (self.run.as_ref()?, self.since()?);
        Some(stage_axes(run.plan.flight.pose(t).transform_point3(Vec3::Y * BODY)))
    }

    /// The helicam (mode 8) while the call-out runs: from the plan's eye, looking at the helicopter.
    pub fn helicam(&self, fov: f32) -> Option<Lens> {
        if !self.active() {
            return None;
        }
        let eye = stage_axes(self.run.as_ref()?.plan.eye);
        let target = self.position()?;
        Some(Lens { eye, forward: (target - eye).normalize_or(Vec3::Z), up: Vec3::Y, fov, near: crate::coords::NEAR })
    }

    /// The events since the last call (the call, for the sound).
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// `Burst` while the call-out runs: the retail dust from the ground under the helicopter.
    fn burst(&mut self, dt: f32) {
        let (Some(flight), true) = (self.run.as_ref().map(|run| run.plan.flight), self.active()) else { return };
        let Some(t) = self.since() else { return };
        let body = flight.position(t);
        let ground = flight.site.z;
        let count = self.burst.tick(dt, Some(body.z - ground));
        let at = Vec3::new(body.x, body.y, ground + scripted::BURST_LIFT);
        for _ in 0..count {
            let velocity = scripted::burst_velocity(&mut self.crt);
            self.smoke.push((self.frames, at, velocity));
        }
    }

    /// The dust thrown since the last call: the map's smoke and each particle's playback frame, point and velocity,
    /// physics axes (for [`crate::particles::Particles::rescue_smoke`]).
    pub fn take_smoke(&mut self) -> Option<(Smoke, Vec<Thrown>)> {
        let smoke = std::mem::take(&mut self.smoke);
        Some((self.smoke_kind?, smoke)).filter(|(_, s)| !s.is_empty())
    }

    /// Places the parts for the time stepped (rotors turned), or hides them before a call. Only a part that moved is
    /// given again.
    pub fn apply(&mut self, renderer: &mut Renderer) {
        let visible = self.run.is_some();
        if visible != self.shown {
            for &slot in &self.slots {
                renderer.set_visible(slot, visible);
            }
            self.shown = visible;
        }
        let (Some(flight), Some(t)) = (self.run.as_ref().map(|run| run.plan.flight), self.since()) else {
            self.given.iter_mut().for_each(|g| *g = None);
            return;
        };
        let body = crate::coords::physics_to_stage() * flight.pose(t);
        let (main, tail) = flight::rotors(t);
        for (k, (part, &slot)) in self.parts.iter().zip(&self.slots).enumerate() {
            let spin = match part.spin {
                model::Spin::Fixed => Quat::IDENTITY,
                model::Spin::Main => Quat::from_rotation_y(main),
                model::Spin::Tail => Quat::from_rotation_x(tail),
            };
            let matrix = body * part.node * Mat4::from_quat(spin);
            if self.given[k] == Some(matrix) {
                continue;
            }
            self.given[k] = Some(matrix);
            let normals = Mat4::from_mat3(glam::Mat3::from_mat4(matrix));
            let mut vertices = part.mesh.vertices.clone();
            for v in &mut vertices {
                v.position = matrix.transform_point3(Vec3::from(v.position)).to_array();
                v.normal = normals.transform_vector3(Vec3::from(v.normal)).to_array();
            }
            renderer.set_vertices(slot, &vertices, mesh_bounds(&vertices));
        }
    }
}

/// Physics axes (z up) to stage axes (y up).
fn stage_axes(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, p.y)
}

/// The stage's driveline records, when its `.trk` reads.
fn driveline(data: &rbr_formats::data::Data, name: &str) -> Vec<DriveLineRecord> {
    let Ok(bytes) = rbr_formats::stage_files::read(data, name, "trk") else { return Vec::new() };
    let Ok(trk) = rbr_formats::trk::parse(&bytes) else { return Vec::new() };
    trk.chunks
        .into_iter()
        .find_map(|c| match c.payload {
            rbr_formats::trk::ChunkPayload::DriveLine(d) => Some(d.records),
            _ => None,
        })
        .unwrap_or_default()
}

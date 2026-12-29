//! The stage's actors: the characters ([`crate::characters`]) and the rescue helicopter ([`crate::rescue`]), loaded on
//! one collision probe, stepped to the frame shown, posed, filmed and heard together. A struct, not a trait: the
//! helicopter lands clear of the people the characters stand on the stage.

use crate::camera::Lens;
use crate::characters::scripted::Event;
use crate::characters::{self, Characters};
use crate::game_camera;
use crate::ghost;
use crate::live::RaceHud;
use crate::particles::Fall;
use crate::playback::{Playback, Sample};
use crate::recovery::Staged;
use crate::renderer::Renderer;
use crate::rescue::dust::{Smoke, Thrown};
use crate::rescue::Helicopter;
use crate::roadside::Post;
use crate::sound::{Group, Role};
use crate::stage::Stage;
use crate::stage_probe::StageProbe;
use glam::Mat4;
use rbr_formats::data::Data;
use std::sync::Arc;

/// The camera the scripted events force: whether the helicam and a recovery's camera run, and the lens for
/// [`crate::views::Shown::lens`] (the helicam over the recovery's).
pub type Scripted = (bool, bool, Option<Lens>);

/// What the helicopter loads with: the `.trk`'s trees and poles it lands clear of
/// ([`crate::roadside::Roadside::posts`]) and the step it is called at (ours, for checks and captures).
pub struct Rescue<'a> {
    pub posts: &'a [Post],
    pub at: Option<u32>,
}

/// The stage's characters, and the rescue helicopter with a drive; either is `None` when it did not load (reported).
#[derive(Default)]
pub struct Actors {
    pub characters: Option<Characters>,
    pub rescue: Option<Helicopter>,
}

impl Actors {
    /// Stage `name`'s characters and, with `rescue`, the helicopter, their meshes added to `stage`; `probe` is the
    /// stage's collision mesh. Call [`Actors::locate`] once every other mesh
    /// is in the stage.
    pub fn load(
        data: &Data,
        name: &str,
        stage: &mut Stage,
        probe: Option<Arc<StageProbe>>,
        options: characters::load::Options,
        rescue: Option<Rescue<'_>>,
    ) -> Actors {
        let characters = match Characters::load_with(data, name, stage, options, probe.clone()) {
            Ok(characters) => {
                let r = &characters.report;
                eprintln!(
                    "characters: {} of {} items placed ({} other group variants, {} declined by Load, {} people as our \
                     figures, {} scripted events), failed {:?}, unmodelled calls {:?}",
                    r.spawned, r.items, r.other_variant, r.declined, r.people, r.scripted, r.failed, r.unknown_calls
                );
                Some(characters)
            }
            Err(e) => {
                eprintln!("characters: not loaded: {e}");
                None
            }
        };
        let rescue = rescue.and_then(|Rescue { posts, at }| {
            let started = std::time::Instant::now();
            match Helicopter::load(data, name, stage, options.seed) {
                Ok(mut rescue) => {
                    rescue.set_rescue_step(at);
                    rescue.set_ground(probe, posts.to_vec());
                    eprintln!("rescue: helicopter loaded in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
                    Some(rescue)
                }
                Err(e) => {
                    eprintln!("rescue: not loaded: {e}");
                    None
                }
            }
        });
        Actors { characters, rescue }
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.characters.is_none() && self.rescue.is_none()
    }

    /// Finds the actors' meshes in `stage` (adding meshes sorts it).
    pub fn locate(&mut self, stage: &Stage) {
        if let Some(characters) = &mut self.characters {
            characters.locate(stage);
        }
        if let Some(rescue) = &mut self.rescue {
            rescue.locate(stage);
        }
    }

    /// Calls the helicopter on the next frame stepped.
    pub fn call_rescue(&mut self) {
        if let Some(rescue) = &mut self.rescue {
            rescue.call();
        }
    }

    /// Steps the characters and the helicopter (with a drive only) to the frame shown and returns the scripted events;
    /// [`Actors::apply`] poses them once the frame's camera is known. The characters follow the drive's frames, else
    /// `seconds` of viewer time, with the start countdown (live play's RAC1 `race`, else the drive's race time from
    /// 7 s, ours).
    pub fn step(
        &mut self,
        playback: Option<&Playback>,
        stage: &Stage,
        seconds: f64,
        race: Option<RaceHud>,
    ) -> Vec<Event> {
        let mut events = match &mut self.characters {
            Some(characters) => {
                let events = step_characters(characters, playback, seconds, race);
                if let Some(playback) = playback {
                    characters.plan_recovery(stage, playback);
                }
                events
            }
            None => Vec::new(),
        };
        if let (Some(rescue), Some(playback)) = (&mut self.rescue, playback) {
            // The people standing on the stage, kept from under it.
            let characters = self.characters.as_ref();
            let people = || characters.map_or_else(Vec::new, |c| c.states().iter().map(|s| s.position).collect());
            rescue.follow(playback.frames(), playback.index(), stage, people);
            let called = rescue.take_events();
            for event in &called {
                eprintln!("scripted event: {event:?}");
            }
            events.extend(called);
        }
        events
    }

    /// The camera the scripted events force. The helicopter's mode 8 sets no field of view and keeps the last mode's,
    /// the game's 75 in every mode the player reaches (`game_camera::fov`); a recovery's is its own.
    pub fn camera(&self) -> Scripted {
        let fov = game_camera::fov(game_camera::FOV_DEGREES);
        let heli = self.rescue.as_ref().and_then(|r| r.helicam(fov));
        let recovery = self.characters.as_ref().and_then(Characters::recovery_lens);
        (heli.is_some(), recovery.is_some(), heli.or(recovery))
    }

    /// The car as a recovery's scene has it ([`Playback::stage_car`]) and how dark its cuts make the picture, 0 to 1.
    pub fn recovery(&self) -> (Option<Staged>, f32) {
        self.characters.as_ref().map_or((None, 0.0), |c| (c.recovery_car(), c.recovery_shade()))
    }

    /// Poses the characters seen through `views` and places the helicopter.
    pub fn apply(&mut self, renderer: &mut Renderer, views: &[Mat4]) {
        if let Some(characters) = &mut self.characters {
            characters.apply(renderer, views);
        }
        if let Some(rescue) = &mut self.rescue {
            rescue.apply(renderer);
        }
    }

    /// The scripted events' sound: their `events` and the helicopter's body.
    pub fn sound(&self, events: &[Event]) -> crate::sound::Events {
        crate::sound::events(events, self.rescue.as_ref().and_then(Helicopter::position))
    }

    /// The helicopter's dust thrown since the last call ([`Helicopter::take_smoke`]).
    pub fn take_dust(&mut self) -> Option<(Smoke, Vec<Thrown>)> {
        self.rescue.as_mut().and_then(Helicopter::take_smoke)
    }

    /// The wheels a recovery's car fell on since the last call.
    pub fn take_falls(&mut self) -> Vec<Fall> {
        self.characters.as_mut().map(Characters::take_falls).unwrap_or_default()
    }

    /// The crew cheering the car it put back, as the sound hears it.
    pub fn cheering(&self) -> Option<Group> {
        let at = self.characters.as_ref()?.cheering()?;
        Some(Group { role: Role::Spectator, at: [at.x, at.z, at.y], count: crate::recovery::CREW as u32 })
    }
}

/// Steps the characters to the frame shown ([`Actors::step`]); returns their scripted events.
fn step_characters(
    characters: &mut Characters,
    playback: Option<&Playback>,
    seconds: f64,
    race: Option<RaceHud>,
) -> Vec<Event> {
    match playback {
        Some(playback) => {
            // Live play's HUD is the shown frame's.
            let shown = playback.sample().step;
            let countdown = |sample: &Sample| match race {
                Some(race) => (sample.step == shown).then_some((race.countdown, race.jump_start)),
                None => {
                    let time = ghost::race_time(sample, playback.step_clock());
                    Some((rbr_gameplay::race_clock::COUNTDOWN - time, false))
                }
            };
            characters.follow(playback.frames(), playback.index(), countdown)
        }
        None => characters.step(seconds, None),
    }
    let events = characters.take_events();
    for event in &events {
        eprintln!("scripted event: {event:?}");
    }
    events
}

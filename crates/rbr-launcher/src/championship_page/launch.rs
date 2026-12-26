//! The championship in the launcher: the Championship tab's page (`Form::championship_page`) and a stage's launch
//! (`Form::start_championship_stage`), the way the Drive page starts any stage, on the itinerary's road and clock.

use std::cell::RefCell;
use std::path::Path;

use rbr_formats::saves::SaveDir;
use rbr_gameplay::car_damage::CarriedDamage;
use rbr_gameplay::race_options::{DamageLevel, RaceOptions};
use rbr_gameplay::weather::{Draws, Preset, Weather};
use rbr_recording::physics::PhysicsId;
use rbr_season::config::Damage;
use rbr_season::event::{Conditions, Turn};

use super::view::Env;
use super::{wetness, Request, StageStart};
use crate::catalog::{self, TyreChoice};
use crate::command::{clock_args, temperature_args};
use crate::pages::Issue;
use crate::settings::wetness_name;
use crate::settings::TyreStart;
use crate::{car_browser, Form};

impl Form {
    /// The Championship tab: the presets, the builder and the championship under way. A championship drives its own
    /// car (the Drive page's car follows it).
    pub(crate) fn championship_page(&mut self, ui: &mut egui::Ui) {
        // The browsers and the no-cars notice are not restyled here: they keep the old pages' padding.
        let padded = egui::Margin { left: 14, right: 4, top: 14, bottom: 8 };
        let browser: Option<fn(&mut Form, &mut egui::Ui)> = if self.catalog.cars.is_empty() {
            Some(|form, ui| _ = form.no_cars_yet(ui))
        } else if self.car_browser.open && self.car_browser.target != car_browser::Target::Drive {
            Some(Form::car_browser_page)
        } else if self.stage_browser.open && self.stage_browser.target == car_browser::Target::Championship {
            Some(Form::stage_browser_page)
        } else {
            None
        };
        if let Some(page) = browser {
            egui::Frame::new().inner_margin(padded).show(ui, |ui| page(self, ui));
            return;
        }
        if self.championship.pool.is_none() {
            let items = super::pool::items(&self.catalog, &self.season);
            let cache = self.here().join(super::pool::CACHE);
            self.championship.pool = Some(super::pool::Pool::start(self.data.clone(), cache, items));
        }
        let event_car = self.championship.run.as_ref().map(|r| r.event.config.car.clone());
        let car_missing = match &event_car {
            // The copy chosen stays when RSF and the added cars both have the car (one key).
            Some(key) if self.car().is_some_and(|c| c.key == *key) => false,
            Some(key) => match self.catalog.cars.iter().position(|c| c.key == *key) {
                Some(i) => {
                    self.car = i;
                    false
                }
                None => true,
            },
            None => false,
        };
        // The service's park opens on the car's repair tree.
        // A car rebuilt under Super Rally has no park.
        let service = self.championship.run.as_ref().and_then(|r| match r.event.turn {
            Turn::Service { minutes, .. } if super::view::rejoin(&r.event).is_none() => Some(minutes),
            _ => None,
        });
        match service {
            Some(minutes) if self.championship.park.is_none() && self.championship.view == super::View::Running => {
                let car = self.car().cloned().unwrap_or_default();
                let archive = self.ngp_archive();
                self.championship.open_park(&car, Path::new(&archive), minutes);
            }
            None => self.championship.park = None,
            _ => {}
        }
        self.select_setup();
        let blocker = if car_missing {
            Some(Issue {
                text: format!("the championship's car {} is not installed", event_car.unwrap_or_default()),
                fix: None,
            })
        } else {
            self.launch_blocker()
        };
        let here = self.here();
        let mut profile = self.championship.profile.clone();
        let rows = &self.car_browser;
        let favourites = &self.favourite_cars;
        let car_info =
            |car: usize| rows.row(car).map(|row| (row.title.clone(), row.detail(), favourites.contains(&row.name)));
        let setups = &self.setup;
        let saved = |surface| setups.saved_names(surface);
        let seed = rbr_season::seed::seed_from_unix_ms(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        );
        let archive = self.ngp_archive();
        let next = self.championship.next_stage().map(|(_, _, s)| (s.stage.key.parse(), s.conditions, s.clock));
        self.championship.temperatures = match next {
            Some((Ok(map), conditions, clock)) => self.championship_temperatures(map, conditions, clock),
            _ => None,
        };
        let car_tyres = RefCell::new(self.car_tyres.clone());
        let env = Env {
            here: &here,
            profile: &mut profile,
            cars: &self.catalog.cars,
            default_car: self.car,
            car_info: &car_info,
            saved: &saved,
            blocker: blocker.as_ref(),
            ngp_only: !self.drive_physics().keeps_championship(),
            physics: self.drive_physics(),
            car_tyres: &car_tyres,
            seed,
            archive: Path::new(&archive),
            renamed: &self.catalog.renamed,
        };
        let request = self.championship.ui(ui, env);
        self.championship.profile = profile;
        self.car_tyres = car_tyres.into_inner();
        match request {
            Some(Request::Launch(start)) => self.start_championship_stage(start),
            Some(Request::Setup) => self.open_setup(),
            Some(Request::BrowseCar) => {
                let car = self.championship.car.unwrap_or(self.car);
                self.car_browser.open_on(car_browser::Target::Championship, car, &self.favourite_cars, None);
            }
            Some(Request::BrowseStage) => {
                self.stage_browser.open_for(car_browser::Target::Championship, self.map, &self.favourite_maps);
            }
            None => {}
        }
    }

    /// The physical car's air and road temperatures on a championship's stage, °C, by the itinerary's road and clock; none
    /// on NGP.
    fn championship_temperatures(&self, map: u32, conditions: Conditions, clock: f32) -> Option<[i32; 2]> {
        let physical = self.drive_physics().is_physical();
        let (_, weather, _) = physical.then(|| self.championship_weather(map, conditions).ok())??;
        self.temperatures(&weather, minutes(clock), None, None)
    }

    /// Why a championship stage does not start on the drive's physics: the season under way started on another line,
    /// or the physics keeps no championship.
    fn stage_refusal(&self) -> Option<String> {
        let drive = self.drive_physics();
        let season = self.championship.run.as_ref().map(|r| &r.event.physics);
        match season.filter(|s| s.line() != drive.on_season(s)) {
            Some(season) => Some(other_line(season, &drive.on_season(season))),
            None => (!drive.keeps_championship()).then(|| NO_CHAMPIONSHIP.to_owned()),
        }
    }

    /// The stage and weather a championship stage runs on: the map's weather row with the road's wetness (the nearest one
    /// otherwise), and whether the road needs `--wetness` over the row's.
    fn championship_weather(
        &self,
        map: u32,
        conditions: Conditions,
    ) -> Result<(catalog::Stage, Weather, bool), String> {
        let entry = self.catalog.map(map).ok_or(format!("map {map}: not installed"))?;
        let season = entry.season(&self.season);
        let want = wetness(conditions).1;
        let mut rows: Vec<usize> = season.rows_of(map).collect();
        rows.sort_by_key(|&k| season.rows[k].wetness.min(2).abs_diff(want));
        let mut last = format!("map {map} has no weather row");
        for k in rows {
            match self.catalog.stage_weather(&self.season, map, Preset::Random, Draws { row: Some(k), wear: 1 }) {
                Ok((stage, weather)) => {
                    let off = weather.wetness.min(2) != want;
                    return Ok((stage, Weather { wetness: want, wear: 1, ..weather }, off));
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Starts a championship's stage like the Drive page's Start, on the itinerary's road and clock, the tyre and setup
    /// picked, the championship's damage and the files `stage_start` named.
    pub fn start_championship_stage(&mut self, start: StageStart) {
        let StageStart { map, conditions, clock, tyre, setup, damage, args: mut extra } = start;
        // A recorded stage is driven on the season's own physics line: on another line it doesn't start
        // (a trial, practice that is not recorded, still does).
        let recorded = extra.iter().any(|a| a == "--championship");
        let weather = match self.stage_refusal().filter(|_| recorded) {
            None => self.championship_weather(map, conditions),
            Some(why) => Err(why),
        };
        match weather {
            Ok((stage, weather, off)) => {
                self.map = self.catalog.map_index(map).unwrap_or(self.map);
                self.validate_weather_row();
                self.select_setup();
                if let Err(e) = self.setup.choose(&setup) {
                    eprintln!("launcher: setup {}: {e}; the stage keeps the current setup", setup.label());
                }
                // A championship stage is offered to the stage record and the personal best; a trial is practice.
                if recorded {
                    let saves = SaveDir::new(&self.records()).path.display().to_string();
                    extra.extend([
                        "--saves".to_owned(),
                        saves,
                        "--profile".to_owned(),
                        self.championship.profile.clone(),
                    ]);
                }
                if off {
                    extra.extend(["--wetness".to_owned(), wetness_name(weather.wetness).to_owned()]);
                }
                let temperatures = self.championship_temperatures(map, conditions, clock);
                extra.extend(temperature_args(temperatures, TyreStart::default()));
                let damage = match damage {
                    Damage::Off => DamageLevel::Off,
                    Damage::Reduced => DamageLevel::Reduced,
                    Damage::Realistic => DamageLevel::Realistic,
                };
                let options = RaceOptions { weather: Preset::Random, damage, ..self.options };
                let chosen = std::mem::replace(&mut self.tyre, TyreChoice::Fixed(tyre));
                if let Some(args) = self.launch_args(stage, options, weather, extra, clock_args(Some(minutes(clock)))) {
                    self.spawn(args);
                }
                self.tyre = chosen;
            }
            Err(e) => self.status = e,
        }
        if self.child.is_none() {
            self.championship.abort_stage_start();
        }
    }
}

/// The itinerary's `clock`, hours, as minutes past midnight.
fn minutes(clock: f32) -> u32 {
    (clock * 60.0).round() as u32 % (24 * 60)
}

/// Why a championship stage does not start with the experimental physics.
pub const NO_CHAMPIONSHIP: &str = "Championship stages need NGP 7 physics (Settings page): \
     this physics saves no championship results.";

/// Why a season of the physics line `season` is not continued on `drive`'s: a season is driven on the line it started
/// on, never switched.
pub fn other_line(season: &PhysicsId, drive: &PhysicsId) -> String {
    format!(
        "This championship runs on {}, and the Settings page drives {} now: switch the physics back to continue it, or \
         abandon it.",
        season.line_label(),
        drive.line_label()
    )
}

/// `--screenshot`: the Championship tab on a championship built from the fixture's stages ([`super::fixture`]): the presets without and with a saved
/// championship, the builder, and a season's welcome, a stage, a service (on the car of `damage`, a damage file),
/// the standings later in the rally, the rally's end with its trials and the season's end.
pub fn shots(form: &mut Form, dir: &Path, damage: Option<&Path>) -> Result<(), String> {
    use super::fixture;
    use crate::capture::shot;
    use rbr_season::config::Preset;
    use rbr_season::event::PlayerResult;
    form.page = crate::pages::Page::Championship;
    form.championship.ai = Ok(fixture::ai());
    form.championship.pool = Some(super::pool::Pool::Ready(fixture::stages()));
    let profile = form.championship.profile.clone();
    form.championship.screenshot_saved(&profile, None);
    shot(&dir.join("championship.png"), |ctx| form.ui(ctx))?;
    let line = "Season · Rally 2 of 6 · Rally of the Lakes · Stage 3 of 6".to_owned();
    form.championship.screenshot_saved(&profile, Some(line));
    shot(&dir.join("championship-saved.png"), |ctx| form.ui(ctx))?;
    form.championship.abandoning = true;
    shot(&dir.join("championship-abandon.png"), |ctx| form.ui(ctx))?;
    form.championship.abandoning = false;
    form.championship.open_builder(Preset::Weekend, &form.catalog.cars, form.car, 20261105);
    shot(&dir.join("championship-builder.png"), |ctx| form.ui(ctx))?;
    crate::capture::shot_sized(&dir.join("championship-builder-whole.png"), (1280, 1500), |ctx| form.ui(ctx))?;

    // A season of two rallies in the Drive page's car and its class's cars.
    let mut event = fixture::fixture_event();
    if let Some(car) = form.car() {
        (event.config.car, event.config.class) = (car.key.clone(), super::class_of(car));
    }
    let cars = super::class_cars(&form.catalog.cars, &event.config.class);
    for (k, entrant) in event.field.iter_mut().enumerate().filter(|_| !cars.is_empty()) {
        entrant.car = cars[k % cars.len()].clone();
    }
    let fresh = event.clone();
    let master = fixture::ai().0;
    // The player's pace against the reference: mid-field, slower on the wet stage.
    let drive = |event: &mut rbr_season::event::Event, n: usize| {
        for _ in 0..n {
            let rbr_season::event::Turn::Stage { rally, stage } = event.turn else { return };
            let reference = event.rallies[rally].stages[stage].reference;
            let time = reference * [1.092, 1.084, 1.11, 1.078, 1.09, 1.086][stage % 6];
            event.stage_done(&master, PlayerResult { time, penalties: 0.0, retired: false });
            if matches!(event.turn, rbr_season::event::Turn::Service { .. }) && n > 1 {
                event.turn_done();
            }
        }
    };
    let at = |form: &mut Form, event: &rbr_season::event::Event, name: &str| {
        form.championship.screenshot_event(event.clone());
        shot(&dir.join(format!("{name}.png")), |ctx| form.ui(ctx))
    };
    at(form, &event, "championship-welcome")?;
    event.turn_done();
    drive(&mut event, 1);
    at(form, &event, "championship-stage")?;
    while !matches!(event.turn, rbr_season::event::Turn::Service { .. }) {
        drive(&mut event, 1);
    }
    at(form, &event, "championship-service")?;
    if let Some(path) = damage {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let carried = CarriedDamage::from_bytes(&bytes).ok_or("not a damage file")?;
        if let Some(run) = form.championship.run.as_mut() {
            run.damage = Some(carried);
        }
        form.championship.park = None;
        shot(&dir.join("championship-service-damaged.png"), |ctx| form.ui(ctx))?;
    }
    event.turn_done();
    drive(&mut event, 2);
    at(form, &event, "championship-standings")?;
    drive(&mut event, 6);
    at(form, &event, "championship-rally-over")?;
    event.turn_done();
    event.turn_done();
    drive(&mut event, 6);
    event.turn_done();
    at(form, &event, "championship-over")?;
    // Super Rally on a weekend: SS2 left wrecked, the car rebuilt at the overnight service after SS4.
    let mut event = fixture::fixture_of(Preset::Weekend, rbr_season::config::Length { rallies: 1, legs: 2, stages: 8 });
    (event.config.car, event.config.class) = (fresh.config.car.clone(), fresh.config.class.clone());
    event.turn_done();
    drive(&mut event, 1);
    event.stage_done(&master, PlayerResult { time: 0.0, penalties: 0.0, retired: true });
    at(form, &event, "championship-super-rally")?;
    form.championship.screenshot_saved(&profile, None);
    Ok(())
}

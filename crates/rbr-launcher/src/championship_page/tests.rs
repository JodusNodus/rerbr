use super::*;
use rbr_formats::data::Data;
use rbr_gameplay::flow::{EndRace, StageEnd};
use rbr_season::config::{Daylight, Skill, StagePool, Surfaces, Weather};

fn config() -> EventConfig {
    EventConfig {
        class: "Rally2".into(),
        car: "rsf-1".into(),
        length: Length { rallies: 1, legs: 1, stages: 6 },
        pool: StagePool::All,
        surfaces: Surfaces::Only(Surface::Gravel),
        daylight: Daylight::Day,
        weather: Weather::Changeable,
        damage: Damage::Realistic,
        team: 0,
        skill: Skill::Professional,
        difficulty: 0.6,
        adaptive: true,
        restart: true,
        power_stage: false,
        field_size: 12,
        seed: 1,
    }
}

fn stage(key: &str, surface: Surface, community: bool, length: f32) -> StageRef {
    StageRef { key: key.into(), name: key.into(), family: key.into(), surface, community, length }
}

#[test]
fn the_summary_reads_the_event_at_a_glance() {
    let stages = [
        stage("1", Surface::Gravel, false, 10_000.0),
        stage("2", Surface::Gravel, true, 14_000.0),
        stage("3", Surface::Tarmac, false, 30_000.0),
    ];
    assert_eq!(summary(&config(), Some(&stages)), "6 stages · 72 km · gravel · 12 Rally2 drivers");
    assert_eq!(summary(&config(), None), "6 stages · gravel · 12 Rally2 drivers");
    let retail = EventConfig { pool: StagePool::Retail, field_size: 1, ..config() };
    assert_eq!(summary(&retail, Some(&stages)), "6 stages · 60 km · gravel · 1 Rally2 driver");
    let season = EventConfig {
        length: Length { rallies: 2, legs: 1, stages: 3 },
        surfaces: Surfaces::Mixed,
        class: String::new(),
        ..config()
    };
    assert_eq!(summary(&season, Some(&stages)), "2 rallies · 6 stages · 108 km · mixed surfaces · 12 drivers");
    let weekend = EventConfig { length: Length { rallies: 1, legs: 3, stages: 12 }, ..config() };
    assert_eq!(summary(&weekend, None), "3 legs · 12 stages · gravel · 12 Rally2 drivers");
    let season = EventConfig { length: Length { rallies: 6, legs: 2, stages: 6 }, ..config() };
    assert_eq!(summary(&season, None), "6 rallies · 2 legs each · 36 stages · gravel · 12 Rally2 drivers");
    // No stage fits: no length.
    let snow = EventConfig { surfaces: Surfaces::Only(Surface::Snow), ..config() };
    assert_eq!(summary(&snow, Some(&stages)), "6 stages · snow · 12 Rally2 drivers");
    assert_eq!([0.0, 0.3, 0.6, 1.0].map(difficulty_word), ["Gentle", "Club", "National", "Pro"]);
    assert_eq!(clock_hm(20.5), "20:30");
}

fn car(key: &str, group: &str) -> Car {
    let model = rbr_formats::car_pack::Model { entry: rbr_formats::car_pack::model_entry("a", "a"), fallback: None };
    Car { key: key.into(), group: Some(group.into()), model: Ok(model), ..Car::default() }
}

/// A page on the fixture AI with a pool of the fixture's stages.
fn page(here: &Path) -> ChampionshipPage {
    page_on(here, Preset::QuickRally)
}

/// A page on the fixture AI with `preset`'s championship started.
fn page_on(here: &Path, preset: Preset) -> ChampionshipPage {
    let mut page = ChampionshipPage::new();
    page.ai = Ok(fixture::ai());
    let cars = [car("rsf-1", "Rally2")];
    page.open_builder(preset, &cars, 0, 3);
    page.start_event(here, "tester", &cars, &fixture::stages(), Path::new(""), rbr_season::event::ngp_physics());
    page
}

/// Drives the next stage: `rbr-standalone`'s files as it leaves them.
fn drive(page: &mut ChampionshipPage, here: &Path, time: f32, damage: Option<&CarriedDamage>) -> StageStart {
    let start = page.stage_start(here).unwrap();
    let (_, out, result) = ChampionshipPage::stage_files(here);
    let race = EndRace { time, splits: [time / 3.0, time * 2.0 / 3.0], retired: false };
    let end = StageEnd { cause: EndCause::Finish, end_race: race };
    // The stage wears the front tyres by an eighth, the rears by half that.
    let worn = start.args.iter().position(|a| a == "--tyre-wear").map(|i| rally::tyre_wear(&start.args[i + 1]));
    let tyre_wear = std::array::from_fn(|w| worn.unwrap_or_default()[w] + [0.125, 0.125, 0.0625, 0.0625][w]);
    let report = StageReport { end, drivable: true, false_start: false, tyre_wear };
    std::fs::write(&result, report.to_text()).unwrap();
    if let Some(damage) = damage {
        std::fs::write(&out, damage.to_bytes()).unwrap();
    }
    page.stage_closed(here, "tester", false);
    start
}

/// The next stage's result as it stands from the go to the finish line: a stage left.
fn leave(here: &Path) {
    let race = EndRace { time: 12.0, splits: [0.0; 2], retired: true };
    let end = StageEnd { cause: EndCause::Left, end_race: race };
    let report = StageReport { end, drivable: true, false_start: false, tyre_wear: [0.0; 4] };
    std::fs::write(ChampionshipPage::stage_files(here).2, report.to_text()).unwrap();
}

/// A service opens its park for every car: a spec car with no repair list of its own and no NGP archive gets the built-in
/// one, and a pack's list that does not read is named and passed over. Its button is the only way on.
#[test]
fn a_service_opens_its_park_without_the_car_s_or_ngp_s_files() {
    let here = crate::test_dir("park-without-files");
    let mut page = page(&here);
    let missing = here.join("physics.rbz");
    page.open_park(&car("golf", "GrA"), &missing, 20);
    let park = page.park.as_ref().expect("the park is open");
    assert_eq!((park.tree.len(), page.status.as_str()), (76, ""));
    std::fs::write(&missing, "not an archive").unwrap();
    page.open_park(&car("golf", "GrA"), &missing, 20);
    assert!(page.park.is_some() && page.status.contains("the standard one is used"), "{}", page.status);
}

#[test]
fn a_rally_runs_its_turns_with_service_damage_and_the_late_penalty() {
    let here = crate::test_dir("championship-turns");
    let mut page = page(&here);
    let turn = |page: &ChampionshipPage| page.run.as_ref().unwrap().event.turn.clone();
    assert_eq!(turn(&page), Turn::Welcome { rally: 0 });
    let (save, dmg, state) = ChampionshipPage::files(&here, "tester");
    assert!(save.is_file(), "saved at the welcome");
    page.turn_done(&here, "tester");
    // SS1: the road's tyre, the itinerary's clock and the flags; no damage carried yet.
    let start = drive(&mut page, &here, 300.0, None);
    let first = page.run.as_ref().unwrap().event.rallies[0].stages[0].clone();
    assert_eq!((start.map.to_string(), start.conditions), (first.stage.key.clone(), first.conditions));
    assert_eq!(start.tyre, rbr_gameplay::weather::tyre_kind(0, wetness(first.conditions).1).unwrap_or(3));
    let flag = |name: &str| start.args.iter().position(|a| a == name).map(|i| start.args[i + 1].as_str());
    assert_eq!(flag("--start-time"), Some(clock_hm(first.clock).as_str()));
    assert_eq!(flag("--championship-damage"), Some("realistic"));
    assert_eq!(flag("--rally-next"), Some("stage"));
    assert_eq!(flag("--damage-in"), None);
    // The fixture's Professional skill is the game's Professional.
    assert_eq!(flag("--championship"), Some("professional"));
    assert_eq!(turn(&page), Turn::Stage { rally: 0, stage: 1 });
    // SS2 keeps SS1's tyres, on what they are worn to; Continue reads the wear back.
    let wear = |args: &[String]| args.iter().position(|a| a == "--tyre-wear").map(|i| args[i + 1].clone());
    assert_eq!(wear(&start.args), None);
    let start = drive(&mut page, &here, 305.0, None);
    assert_eq!(wear(&start.args).as_deref(), Some("0.125,0.125,0.0625,0.0625"));
    let mut again = ChampionshipPage::new();
    again.continue_event(&here, "tester", &[]);
    assert_eq!(again.next_wear(), [0.25, 0.25, 0.125, 0.125]);
    // SS3 leaves damage and a service follows.
    let mut damage = CarriedDamage::default();
    damage.service_refresh();
    let start = drive(&mut page, &here, 310.0, Some(&damage));
    assert!(start.args.iter().any(|a| a == "service") && wear(&start.args).is_some());
    assert_eq!(turn(&page), Turn::Service { rally: 0, stage: 2, minutes: 20 });
    assert!(dmg.is_file());
    page.service_done(&here, "tester", 20.0, damage.clone());
    assert_eq!(turn(&page), Turn::Stage { rally: 0, stage: 3 });
    assert!(std::fs::read_to_string(&state).unwrap().contains("penalty = 20"));
    // SS4 takes the damage in and the penalty into its result.
    let start = drive(&mut page, &here, 320.0, None);
    assert!(start.args.iter().any(|a| a == "--damage-in"));
    assert_eq!(wear(&start.args), None, "the service fits new tyres");
    let event = &page.run.as_ref().unwrap().event;
    assert_eq!(event.results[0][3].0.unwrap().penalties, 20.0);
    assert_eq!(page.run.as_ref().unwrap().penalty, 0.0);
    // A stage left before the finish retires: the rally is over, its standings' player line has no total.
    page.stage_start(&here).unwrap();
    leave(&here);
    page.stage_closed(&here, "tester", false);
    assert_eq!(turn(&page), Turn::RallyOver { rally: 0 });
    let lines = page.run.as_ref().unwrap().event.rally_standings(0);
    assert_eq!(lines.iter().find(|l| l.entrant.is_none()).unwrap().total, None);
    page.turn_done(&here, "tester");
    assert_eq!(turn(&page), Turn::EventOver);
    // Continue reads it back with the damage; leaving the finished championship removes its files.
    let mut again = ChampionshipPage::new();
    again.ai = Ok(fixture::ai());
    assert!(again.saved_event(&here, "tester").is_some());
    again.continue_event(&here, "tester", &[]);
    assert!(again.run.as_ref().is_some_and(|r| r.damage.is_some()));
    again.leave_event(&here, "tester");
    assert!(!save.exists() && !dmg.exists() && !state.exists());
    assert_eq!(again.saved_event(&here, "tester"), None);
    std::fs::remove_dir_all(&here).unwrap();
}

#[test]
fn a_retired_car_is_rebuilt_overnight_and_restarts_the_next_leg() {
    let here = crate::test_dir("championship-super-rally");
    // Three legs of four stages: the overnight services after SS4 and SS8.
    let mut page = page_on(&here, Preset::Weekend);
    assert!(page.run.as_ref().unwrap().event.config.restart, "the presets restart");
    page.turn_done(&here, "tester");
    // SS1 is left wrecked: the field drives the rest of the leg, the car is rebuilt overnight.
    let mut damage = CarriedDamage::default();
    damage.service_refresh();
    page.stage_start(&here).unwrap();
    let (_, out, _) = ChampionshipPage::stage_files(&here);
    std::fs::write(&out, damage.to_bytes()).unwrap();
    leave(&here);
    page.stage_closed(&here, "tester", false);
    let run = page.run.as_ref().unwrap();
    assert_eq!(run.event.turn, Turn::Service { rally: 0, stage: 3, minutes: 45 });
    assert!(run.damage.is_none(), "rebuilt");
    assert!((0..4).all(|k| run.event.charged(0, k, None).is_some()));
    assert_eq!(super::view::rejoin(&run.event), Some(4));
    // No park: the restart moves on with the rebuilt car, no damage carried in.
    page.turn_done(&here, "tester");
    assert!(page.run.as_ref().unwrap().damage.is_none());
    let start = page.stage_start(&here).unwrap();
    assert!(!start.args.iter().any(|a| a == "--damage-in"));
    page.abort_stage_start();
    for time in [300.0, 305.0, 310.0, 315.0, 320.0, 325.0, 330.0, 335.0] {
        drive(&mut page, &here, time, None);
        if matches!(page.run.as_ref().unwrap().event.turn, Turn::Service { .. }) {
            page.service_done(&here, "tester", 0.0, CarriedDamage::default());
        }
    }
    // Classified: the charges and the driven stages make the total.
    let event = &page.run.as_ref().unwrap().event;
    assert_eq!(event.turn, Turn::RallyOver { rally: 0 });
    let charges: f32 = (0..4).filter_map(|k| event.charged(0, k, None)).sum();
    let mine = event.rally_standings(0).into_iter().find(|l| l.entrant.is_none()).unwrap();
    assert_eq!(mine.total, Some(charges + 2540.0));
    std::fs::remove_dir_all(&here).unwrap();
}

#[test]
fn a_trial_between_rallies_is_practice_that_is_not_recorded() {
    let here = crate::test_dir("championship-trial");
    let mut page = page(&here);
    let mut event = fixture::fixture_event();
    page.screenshot_event(event.clone());
    assert!(page.trial(false).is_err(), "trials come between rallies");
    event.turn = Turn::RallyOver { rally: 0 };
    page.screenshot_event(event.clone());
    let stage = page.trial(false).unwrap();
    assert_eq!(stage.map.to_string(), event.rallies[1].stages[0].stage.key);
    assert!(stage.args.is_empty(), "no championship flags, no files");
    // Its end changes nothing: the turn stays, nothing is recorded.
    page.stage_closed(&here, "tester", false);
    assert_eq!(page.run.as_ref().unwrap().event.turn, Turn::RallyOver { rally: 0 });
    assert!(page.run.as_ref().unwrap().event.results[0].iter().all(|(player, _)| player.is_none()));
    assert_eq!(page.trial(true).unwrap().map, YARD);
    page.abort_stage_start();
    assert!(!page.driving && !page.practice);
    std::fs::remove_dir_all(&here).unwrap();
}

#[test]
fn the_skill_levels_are_the_games_three_with_their_help_rules() {
    assert_eq!(assistance_note(Skill::Rookie), "10 s penalty");
    assert_eq!(assistance_note(Skill::Professional), "20 s penalty");
    assert!(assistance_note(Skill::Champion).starts_with("35 s penalty; a stuck car is not helped"));
}

#[test]
fn a_stage_that_never_starts_changes_nothing() {
    let here = crate::test_dir("championship-abort");
    let mut page = page(&here);
    page.turn_done(&here, "tester");
    page.stage_start(&here).unwrap();
    page.abort_stage_start();
    page.stage_closed(&here, "tester", false);
    assert_eq!(page.run.as_ref().unwrap().event.turn, Turn::Stage { rally: 0, stage: 0 });
    std::fs::remove_dir_all(&here).unwrap();
}

/// Only the player's own end of a drive retires: a stage that never got to the go, and one a crash broke off, are still
/// to drive; a finish counts even when the viewer crashed after it.
#[test]
fn an_error_or_a_stage_left_before_its_go_retires_nobody() {
    let here = crate::test_dir("championship-broken-off");
    let mut page = page(&here);
    page.turn_done(&here, "tester");
    let first = Turn::Stage { rally: 0, stage: 0 };
    // Closed while it loaded, and a load that failed: no result.
    for failed in [false, true] {
        page.stage_start(&here).unwrap();
        page.stage_closed(&here, "tester", failed);
        assert_eq!(page.run.as_ref().unwrap().event.turn, first);
        assert!(page.status.ends_with("it is still to drive."), "{}", page.status);
    }
    // A crash on the stage.
    page.stage_start(&here).unwrap();
    assert!(page.status.is_empty(), "the start clears what was said");
    leave(&here);
    page.stage_closed(&here, "tester", true);
    assert_eq!(page.run.as_ref().unwrap().event.turn, first);
    // One past the finish line.
    page.stage_start(&here).unwrap();
    let race = EndRace { time: 300.0, splits: [100.0, 200.0], retired: false };
    let end = StageEnd { cause: EndCause::Left, end_race: race };
    let report = StageReport { end, drivable: true, false_start: false, tyre_wear: [0.0; 4] };
    std::fs::write(ChampionshipPage::stage_files(&here).2, report.to_text()).unwrap();
    page.stage_closed(&here, "tester", true);
    let event = &page.run.as_ref().unwrap().event;
    assert_eq!(event.turn, Turn::Stage { rally: 0, stage: 1 });
    assert_eq!(event.results[0][0].0.unwrap().time, 300.0);
    std::fs::remove_dir_all(&here).unwrap();
}

/// A Quick rally on the installed stages and the real `ai.ini`, played with a fixed player pace (`RBR_DATA`).
#[test]
fn a_quick_rally_on_the_real_stages_and_ai_plays_through() {
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    let Some(data) = Data::from_env() else {
        eprintln!("skipping: RBR_DATA not set");
        return;
    };
    let install = std::env::var_os("RBR_DATA").map(PathBuf::from).unwrap();
    let season = rbr_gameplay::weather::Season::load();
    let catalog = crate::catalog::Catalog::scan(&install).unwrap();
    let here = crate::test_dir("championship-real");
    let cache = here.join(pool::CACHE);
    let (done, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
    let stages = pool::read(&data, &cache, pool::items(&catalog, &season), &done, &stop);
    assert!(stages.len() >= 20, "{} stages read", stages.len());
    let (master, roster) = rbr_season::ai::load_ai().unwrap();
    assert!(!rbr_season::team::team_offers(&roster).is_empty());

    let config = Preset::QuickRally.config("Rally2", "", 11);
    let class = pace::class_pace(&config.class);
    let profile = |s: &StageRef| pool::profile(&cache, s, &class);
    let cars = ["Skoda Fabia Rally2".to_owned(), "Citroen C3 Rally2".to_owned()];
    let mut event = Event::build(config, &stages, &cars, &roster, &profile).unwrap();
    let field = event.field.len();
    assert_eq!(event.rallies[0].stages.len(), 6);
    event.turn_done();
    let mut player = 0.0;
    // Saved and read back mid-rally, the championship runs on as the one never saved.
    let mut resumed: Option<Event> = None;
    while let Turn::Stage { rally, stage } = event.turn {
        if stage == 3 && resumed.is_none() {
            let loaded = Event::load(&event.save()).unwrap();
            assert_eq!(loaded, event, "read back before SS4");
            resumed = Some(loaded);
        }
        let order = event.start_order(rally, stage);
        assert_eq!(order.len(), field + 1);
        assert_eq!(order.iter().filter(|who| who.is_none()).count(), 1);
        assert!(event.road_wear(rally, stage) <= 2.0);
        let reference = event.rallies[rally].stages[stage].reference;
        assert!(reference > 30.0, "SS{} reference {reference}", stage + 1);
        let time = reference * 1.08;
        player += time;
        for event in std::iter::once(&mut event).chain(resumed.as_mut()) {
            event.stage_done(&master, PlayerResult { time, penalties: 0.0, retired: false });
            if let Turn::Service { .. } = event.turn {
                event.turn_done();
            }
        }
    }
    assert_eq!(resumed.as_ref(), Some(&event), "the resumed championship ends as the one never saved");
    assert_eq!(event.turn, Turn::RallyOver { rally: 0 });
    let standings = event.rally_standings(0);
    assert_eq!(standings.len(), field + 1);
    let place = standings.iter().position(|row| row.entrant.is_none()).unwrap();
    let total = standings[place].total.expect("the player finished");
    assert!((total - player).abs() < 0.5, "{total} against {player}");
    // A 8 % slower player is not winning against a field of the class's pace, and is not last.
    assert!(place > 0 && place < field, "the player is {} of {}", place + 1, field + 1);
    let totals: Vec<f32> = standings.iter().filter_map(|row| row.total).collect();
    assert!(totals.windows(2).all(|w| w[0] <= w[1]), "sorted by total");
    assert!(standings[0].points > 0 && standings[0].points >= standings.last().unwrap().points);
    let news = event.bulletins(0);
    assert!(!news.is_empty() && news.iter().all(|line| !line.trim().is_empty()), "{news:?}");
    assert_eq!(Event::load(&event.save()).unwrap(), event);
    std::fs::remove_dir_all(&here).unwrap();
}

#[test]
fn the_players_own_itinerary_and_field_models_start_the_championship() {
    let here = crate::test_dir("championship-own-plan");
    let mut page = ChampionshipPage::new();
    page.ai = Ok(fixture::ai());
    let cars = ["rsf-1", "rsf-2", "rsf-3"].map(|key| car(key, "Rally2"));
    page.open_builder(Preset::QuickRally, &cars, 0, 3);
    let stages = fixture::stages();
    page.pool = Some(Pool::Ready(stages.clone()));
    page.plan.follow(page.config.as_ref().unwrap(), &stages);
    // SS1 changed through the stage browser; a map outside the pool is refused.
    page.picking = Some(plan::Slot { rally: 0, leg: 0, at: Some(0) });
    page.pick_stage(99);
    assert!(!page.status.is_empty() && !page.plan.own());
    page.picking = Some(plan::Slot { rally: 0, leg: 0, at: Some(0) });
    page.pick_stage(27);
    assert!(page.plan.own());
    // Only the first model in the field.
    page.left_out = vec!["rsf-2".into(), "rsf-3".into()];
    page.start_event(&here, "tester", &cars, &stages, Path::new(""), rbr_season::event::ngp_physics());
    let event = &page.run.as_ref().unwrap().event;
    assert_eq!(event.rallies[0].stages[0].stage.name, "Pirka Menoko");
    assert_eq!(event.rallies[0].stages.len(), 6);
    assert!(event.field.iter().all(|e| e.car == "rsf-1"));
    std::fs::remove_dir_all(&here).unwrap();
}

/// A car RSF and the added cars both have is one key, so one model of the field.
#[test]
fn a_car_listed_twice_is_one_model_of_the_field() {
    let named = |name: &str, key: &str| Car { name: name.into(), ..car(key, "Group B") };
    let cars =
        [named("Audi quattro A2 GrpB", "pack-a2"), named("Audi quattro A2 group B", "pack-a2"), named("M1", "pack-m1")];
    assert_eq!(super::words::class_cars(&cars, "Group B"), ["pack-a2", "pack-m1"]);
    // A spec car is not a championship car yet.
    let spec =
        Car { physics: crate::catalog::Physics::Spec("/h/vehicles/a2/car.json".into()), ..car("spec-a2", "Group B") };
    assert_eq!(super::words::class_cars(&[cars[0].clone(), spec], "Group B"), ["pack-a2"]);
}

/// A season keeps the physics line it started on: its save is stamped (NGP's is not, and a save without a stamp is NGP's),
/// Continue reads the stamp back, and the drive's physics may continue or drive it only on that line.
#[test]
fn a_season_keeps_the_physics_line_it_started_on() {
    use super::view::Env;
    use crate::physics::PhysicsProfile::{Ngp, Physical, PhysicalClassic};
    let here = crate::test_dir("championship-physics-line");
    let cars = [car("rsf-1", "Rally2")];
    let start = |profile: &str, physics| {
        let mut page = ChampionshipPage::new();
        page.ai = Ok(fixture::ai());
        page.open_builder(Preset::QuickRally, &cars, 0, 3);
        page.start_event(&here, profile, &cars, &fixture::stages(), Path::new(""), physics);
        page
    };
    let (physical, ngp) = (Physical.season_physics(), Ngp.season_physics());
    start("ngp", ngp.clone());
    start("phys", physical.clone());
    let text = |profile| std::fs::read_to_string(ChampionshipPage::files(&here, profile).0).unwrap();
    assert!(!text("ngp").lines().any(|l| l.starts_with("L|")), "NGP's save is as before the stamp");
    assert!(text("phys").lines().any(|l| l == "L|physical@0.1.0"));
    let mut again = ChampionshipPage::new();
    again.ai = Ok(fixture::ai());
    let saved = again.saved_event(&here, "phys").unwrap().unwrap();
    assert_eq!(saved.physics, physical);
    again.continue_event(&here, "phys", &[]);
    assert_eq!(again.run.as_ref().unwrap().event.physics, physical);
    again.continue_event(&here, "ngp", &[]);
    assert_eq!(again.run.as_ref().unwrap().event.physics, ngp);

    // What each drive may do with each season: its own line's, else refused with the line named.
    let mut profile = String::new();
    let refusal = |drive: crate::physics::PhysicsProfile, season: &rbr_recording::physics::PhysicsId| {
        let env = Env {
            here: &here,
            profile: &mut profile.clone(),
            cars: &[],
            default_car: 0,
            car_info: &|_| None,
            saved: &|_| Vec::new(),
            blocker: None,
            ngp_only: !drive.keeps_championship(),
            physics: drive,
            tyre_set: &std::cell::Cell::new(Default::default()),
            seed: 0,
            archive: Path::new(""),
            renamed: &[],
        };
        env.refusal(season)
    };
    assert_eq!((refusal(Ngp, &ngp), refusal(Physical, &physical)), (None, None));
    // A season keeps its own tyres, whatever set is picked now.
    let classic = PhysicalClassic.season_physics();
    assert_ne!(classic, physical);
    assert_eq!((refusal(PhysicalClassic, &physical), refusal(Physical, &classic)), (None, None));
    assert!(refusal(Ngp, &classic).is_some_and(|r| r.contains("Classic tyres")));
    assert!(refusal(Physical, &ngp).is_some_and(|r| r.contains("NGP 7.4.778") && r.contains("ReRBR experimental 0.1")));
    assert!(refusal(Ngp, &physical).is_some_and(|r| r.contains("ReRBR experimental 0.1") && r.contains("NGP 7.4.778")));
    profile.clear();
    std::fs::remove_dir_all(&here).unwrap();
}

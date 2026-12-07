//! `RBR_DATA` and `RBR_RECORDINGS`: the stage characters of track-54_E load and react to the tanner drive the way the
//! original's run scripts and Driveline triggers make them; their people are our figures, where the items stand.

use rbr_formats::data::Data;
use rbr_render::characters::{load::Options, Characters};
use rbr_render::playback::Drive;
use rbr_render::stage::{self, Selection};

/// The stage's collision mesh, for the characters' load.
fn probe(data: &Data, name: &str) -> Option<std::sync::Arc<rbr_render::stage_probe::StageProbe>> {
    rbr_render::stage_probe::StageProbe::load(data, name).map(std::sync::Arc::new)
}

#[test]
fn tanner_drive_triggers_the_deer() {
    let (Some(data), Ok(recordings)) = (Data::from_env(), std::env::var("RBR_RECORDINGS")) else { return };
    let name = "track-54_E";
    let mut stage = stage::load(&data.install().join("Maps"), name, Selection::default()).expect("stage");
    // A race-start seed whose `PickRand` draws (`rand()`) pick the group holding the deer.
    let options = Options { seed: 2, ..Options::default() };
    let mut characters =
        Characters::load_with(&data, name, &mut stage, options, probe(&data, name)).expect("characters");
    characters.locate(&stage);
    let drive = Drive::parse(&std::fs::read(format!("{recordings}/drive-tanner-corolla.bin")).unwrap()).unwrap();

    // First step the deer leaves state 0, and first step it starts its second clip.
    let deer = 51378u32;
    let (mut triggered, mut reacting) = (None, None);
    for (end, sample) in drive.frames() {
        characters.step(end, characters.on_line(sample));
        for s in characters.states().into_iter().filter(|s| s.id == deer) {
            if s.state != 0.0 {
                triggered.get_or_insert(sample.step);
            }
            if s.clip == Some(1) {
                reacting.get_or_insert(sample.step);
            }
        }
    }
    let (Some(t), Some(r)) = (triggered, reacting) else {
        panic!("the deer never reacted: triggered {triggered:?}, clip 1 {reacting:?}")
    };
    assert!(t <= r, "the deer reacted before its trigger");
    // It bolts well before the car arrives (nearest at step ~2766).
    assert!((2000..2766).contains(&t), "deer trigger at {t}");
}

/// The retail people of track-54_E (media, the countdown marshal `load_start_race01c`, the finish walkers
/// `load_end_race01a/b`, the time card writer) are our figures, one per item, where the items stand.
#[test]
fn track_54_people_are_our_figures() {
    let Some(data) = Data::from_env() else { return };
    let name = "track-54_E";
    let mut stage = stage::load(&data.install().join("Maps"), name, Selection::default()).expect("stage");
    let options = Options { seed: 2, ..Options::default() };
    let characters = Characters::load_with(&data, name, &mut stage, options, probe(&data, name)).expect("characters");
    assert!(characters.report.people > 0, "{:?}", characters.report);
    let states = characters.states();
    let retail = ["spectator", "media", "marshal", "race01"];
    let people: Vec<_> = states.iter().filter(|s| retail.iter().any(|r| s.load.to_lowercase().contains(r))).collect();
    assert!(
        people.iter().all(|s| s.load.starts_with("ours:")),
        "{:?}",
        people.iter().map(|s| &s.load).collect::<Vec<_>>()
    );
    let ours = states.iter().filter(|s| s.load.starts_with("ours:crowd")).count();
    assert_eq!(ours, characters.report.people, "one figure per hand-placed person");
    // The sound hears them in groups, in the physics frame: stage (x, y, z) is physics (x, z, y).
    use rbr_render::sound::Role;
    let groups = rbr_render::people::groups(&stage, Some(&characters));
    assert_eq!(groups.iter().map(|g| g.count as usize).sum::<usize>(), ours);
    let roles: Vec<_> = groups.iter().map(|g| g.role).collect();
    assert!(roles.contains(&Role::Marshal) && roles.contains(&Role::Photographer), "{roles:?}");
    for g in groups.iter() {
        let at = glam::Vec3::new(g.at[0], g.at[2], g.at[1]);
        let near = |s: &&rbr_render::characters::State| s.position.distance(at) <= rbr_render::people::REACH;
        assert!(states.iter().filter(|s| s.load.starts_with("ours:crowd")).any(|s| near(&s)), "{g:?}");
    }
}

/// The RSF sample stages that name `start_animation2` (101, 138, 140): their retail countdown marshal
/// (`load_start_race01c`) is our figure, standing there instead.
#[test]
fn rsf_stages_have_our_crowd() {
    let (Some(data), Some(root)) = (Data::from_env(), std::env::var_os("RBR_RSF")) else { return };
    for id in ["101", "138", "140"] {
        let maps = std::path::Path::new(&root).join("Maps");
        let dir = std::fs::read_dir(&maps).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with(id));
        let dir = dir.unwrap_or_else(|| panic!("RSF {id} not in {}", maps.display())).path();
        let rsf = rbr_formats::rsf::open(&dir).unwrap();
        let name = rsf.stage(rsf.default_variant().unwrap());
        let mut stage = stage::load(&data.install().join("Maps"), &name, Selection::default())
            .unwrap_or_else(|e| panic!("RSF {id}: {e:?}"));
        let characters = Characters::load_with(&data, &name, &mut stage, Options::default(), probe(&data, &name))
            .expect("characters");
        let states = characters.states();
        assert!(!states.iter().any(|s| s.load.ends_with("load_start_race01c.lua")), "RSF {id}: a retail marshal");
        assert!(states.iter().any(|s| s.load.starts_with("ours:crowd")), "RSF {id}: no crowd");
    }
}

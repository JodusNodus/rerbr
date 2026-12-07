//! The people of the `Bareyo` BTB stage. Skipped when `RBR_RSF` is unset.

use rbr_btb::scene::Scene;
use rbr_btb::track;
use std::path::PathBuf;

#[test]
fn bareyo_has_standing_people_near_the_road() {
    let Some(root) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("skipping: RBR_RSF not set");
        return;
    };
    let mut folder = None;
    for track in track::scan(&root) {
        let track = track.unwrap_or_else(|(folder, e)| panic!("{}: {e}", folder.display()));
        if track.name == "Bareyo" {
            folder = Some(track.folder);
            break;
        }
    }
    let Some(folder) = folder else {
        eprintln!("skipping: no track named Bareyo");
        return;
    };
    let scene = Scene::load(&folder).unwrap_or_else(|e| panic!("Bareyo: {e}"));
    let people = rbr_btb::people::find(&scene);
    let mut spectator = 0;
    let mut marshal = 0;
    let mut photographer = 0;
    for person in &people {
        match person.role {
            rbr_btb::people::Role::Spectator => spectator += 1,
            rbr_btb::people::Role::Marshal => marshal += 1,
            rbr_btb::people::Role::Photographer => photographer += 1,
        }
    }
    eprintln!(
        "Bareyo people: {} (spectator {spectator}, marshal {marshal}, photographer {photographer})",
        people.len()
    );
    assert!(people.len() >= 20, "Bareyo people: {}", people.len());
    for person in &people {
        assert!(person.road.is_finite(), "{person:?}");
        assert!(person.object < scene.objects.len(), "{person:?}");
        assert!(person.placement < scene.objects[person.object].placements.len(), "{person:?}");
    }
    let mut sorted = people.clone();
    sorted.sort_by(|a, b| a.road.total_cmp(&b.road).then(a.object.cmp(&b.object)).then(a.placement.cmp(&b.placement)));
    assert_eq!(people, sorted, "people are nearest the road first");
}

#[test]
fn bareyo_people_gather_into_groups() {
    let Some(root) = std::env::var_os("RBR_RSF").map(PathBuf::from) else {
        eprintln!("skipping: RBR_RSF not set");
        return;
    };
    let mut folder = None;
    for track in track::scan(&root) {
        let track = track.unwrap_or_else(|(folder, e)| panic!("{}: {e}", folder.display()));
        if track.name == "Bareyo" {
            folder = Some(track.folder);
            break;
        }
    }
    let Some(folder) = folder else {
        eprintln!("skipping: no track named Bareyo");
        return;
    };
    let scene = Scene::load(&folder).unwrap_or_else(|e| panic!("Bareyo: {e}"));
    let groups = rbr_btb::people::groups(&scene, 12.0);
    let total: u32 = groups.iter().map(|g| g.count).sum();
    eprintln!("Bareyo groups: {} (total {total})", groups.len());
    assert!(!groups.is_empty(), "Bareyo groups is empty");
    for group in &groups {
        assert!(group.count >= 1, "{group:?}");
        assert!(group.position.iter().all(|v| v.is_finite()), "{group:?}");
    }
    let people = rbr_btb::people::find(&scene);
    assert!(total as usize >= people.len(), "total {total} < people {}", people.len());
}

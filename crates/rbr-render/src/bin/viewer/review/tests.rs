use super::file::{Pending, ReviewFile, STATUSES};
use super::line::{camera_string, parse_camera, Line};
use super::*;

/// A straight line east along y 100 of the physics frame, climbing 1 m in 10, s from 0 by 10 m.
fn line(offset: f64) -> Line {
    let text: String = (0..=10).map(|i| format!("K{i}={}, 100, {}, 1, 0, 0, {}, 0\n", i * 10, i, i * 10)).collect();
    Line::parse(&format!("[a]\n{text}"), offset).unwrap()
}

#[test]
fn stepping_adds_the_stage_offset_and_clamps_at_the_ends() {
    let l = line(1000.0);
    assert_eq!(l.range(), (1000.0, 1100.0));
    assert_eq!(l.step(1000.0, -5.0), 1000.0);
    assert_eq!(l.step(1098.0, 5.0), 1100.0);
    assert_eq!(l.step(1010.0, 50.0), 1060.0);
    assert_eq!(l.clamp(5000.0), 1100.0);
    // The same place as the piece's own s 35.
    let p = l.pose(1035.0);
    assert!((p.position.x - 35.0).abs() < 1e-4 && (p.position.z - 100.0).abs() < 1e-4, "{:?}", p.position);
    assert!((p.position.y - (3.5 + 1.2)).abs() < 1e-4);
}

#[test]
fn the_pose_looks_along_the_line_two_degrees_below_its_slope() {
    let l = line(0.0);
    // East is yaw 90 degrees; the climb is 0.1.
    let p = l.pose(50.0);
    assert!((p.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    let want = (0.1f64).atan() - 2f64.to_radians();
    assert!((f64::from(p.pitch) - want).abs() < 1e-5);
    // At the end the heading holds (the ends are held).
    assert!((l.pose(100.0).yaw - p.yaw).abs() < 1e-5);
    assert!((l.nearest(Vec3::new(42.0, 0.0, 99.0)) - 40.0).abs() < 1e-9);
}

#[test]
fn the_camera_string_is_the_cameras_six_numbers_and_comes_back() {
    let p = line(0.0).pose(30.0);
    let text = camera_string(&p);
    assert_eq!(text.split(',').count(), 6);
    let back = parse_camera(&text).unwrap();
    assert!((back.position - p.position).length() < 1e-3);
    assert!((back.forward() - p.forward()).length() < 1e-4);
    assert_eq!(parse_camera("1,2,3"), None);
    assert_eq!(parse_camera("a,b,c,d,e,f"), None);
}

#[test]
fn the_file_round_trips_and_keeps_unknown_fields() {
    let text = r#"{"version":1,"note":{"k":1},"comments":[{"id":3,"s":12.5,"camera":"1,2,3,0,0,1","fov":75,
        "point":[1,2,3],"ray":{"origin":[0,0,0],"direction":[0,0,1]},"text":"kerb","status":"fixed",
        "screenshot":"review/0003.png","after":"review/0003-after.png","reply":"done","tag":["x"]}]}"#;
    let file = ReviewFile::parse(text).unwrap();
    assert_eq!(file.comments[0].after.as_deref(), Some("review/0003-after.png"));
    let json: serde_json::Value = serde_json::from_str(&file.to_json()).unwrap();
    assert_eq!(json["note"], serde_json::json!({"k": 1}));
    assert_eq!(json["comments"][0]["tag"], serde_json::json!(["x"]));
    assert_eq!(json["comments"][0]["reply"], "done");
    assert_eq!(json["comments"][0]["ray"]["direction"], serde_json::json!([0.0, 0.0, 1.0]));
    assert_eq!(ReviewFile::parse(&file.to_json()).unwrap(), file);
    // Optional fields are left out when unset, and a missing status is open.
    let bare = ReviewFile::parse(r#"{"comments":[{"id":1}]}"#).unwrap();
    assert_eq!(bare.comments[0].status, STATUSES[0]);
    assert!(!bare.to_json().contains("\"after\""));
    assert_eq!(bare.next_id(), 2);
}

#[test]
fn a_reload_keeps_the_users_unwritten_text_and_status() {
    let on_disk = |status: &str, text: &str| {
        ReviewFile::parse(&format!(
            r#"{{"comments":[{{"id":1,"status":"{status}","text":"{text}","reply":"r"}},{{"id":2,"status":"open","text":"b"}}]}}"#
        ))
        .unwrap()
    };
    let mut mine = on_disk("open", "typed so far");
    let mut pending = Pending::default();
    pending.text.insert(1);
    // The parent set 1 fixed, added a reply and removed 2; the user's text stays, and a new comment of theirs too.
    mine.comments.push(super::file::Comment { id: 3, text: "new".into(), ..Default::default() });
    pending.text.insert(3);
    let mut disk = on_disk("fixed", "old");
    disk.comments.pop();
    mine.merge(disk, &pending);
    let ids: Vec<_> = mine.comments.iter().map(|c| c.id).collect();
    assert_eq!(ids, [1, 3]);
    assert_eq!((mine.comments[0].text.as_str(), mine.comments[0].status.as_str()), ("typed so far", "fixed"));
    assert_eq!(mine.comments[0].reply.as_deref(), Some("r"));
    // A status the user set wins for that comment.
    pending.status.insert(1, "wontfix".into());
    mine.merge(on_disk("fixed", "old"), &pending);
    assert_eq!(mine.comments[0].status, "wontfix");
}

#[test]
fn a_pin_saves_its_entry_at_once_with_the_camera_and_the_point() {
    let dir = std::env::temp_dir().join(format!("rbr-review-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("review.json");
    let _ = std::fs::remove_file(&path);
    let mut review = Review::new(path.clone(), dir.clone(), "TM_test".into(), line(100.0), ReviewFile::default(), None);
    let mut camera = review.cam;
    review.drive(&mut camera);
    review.pin(None, None);
    review.pin(Some(Vec3::new(1.0, 2.0, 3.0)), Some((Vec3::ZERO, Vec3::Z)));
    let saved = ReviewFile::load(&path).unwrap();
    assert_eq!(saved.comments.len(), 2);
    let (a, b) = (&saved.comments[0], &saved.comments[1]);
    assert_eq!((a.id, b.id), (1, 2));
    assert_eq!(
        (a.s, a.stage.as_str(), a.status.as_str(), a.screenshot.as_str()),
        (100.0, "TM_test", "open", "review/0001.png")
    );
    assert_eq!((a.point, a.ray.is_none(), a.text.as_str()), (None, true, ""));
    assert_eq!(b.point, Some([1.0, 2.0, 3.0]));
    assert_eq!(b.ray.as_ref().unwrap().direction, [0.0, 0.0, 1.0]);
    assert_eq!(a.camera, camera_string(&camera));
    assert!(a.created.len() >= 19 && a.created.contains('T'), "{}", a.created);
    // A text edit later is written by the autosave, and the parent's reply written meanwhile is kept.
    let mut disk = saved.clone();
    disk.comments[1].reply = Some("looked".into());
    std::thread::sleep(Duration::from_millis(20));
    disk.save(&path).unwrap();
    review.file.comments[0].text = "late".into();
    review.pending.text.insert(1);
    review.changed_at = Some(Instant::now() - Duration::from_secs(5));
    review.update(Instant::now());
    let saved = ReviewFile::load(&path).unwrap();
    assert_eq!(saved.comments[0].text, "late");
    assert_eq!(saved.comments[1].reply.as_deref(), Some("looked"));
    // A jump to a pin made on the line stays on the line.
    review.mode = Mode::Free;
    review.jump(1);
    assert_eq!(review.mode, Mode::Line);
}

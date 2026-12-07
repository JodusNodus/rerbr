use super::*;

fn floor() -> Arc<StageProbe> {
    let (a, b, c, d) = (
        Vec3::new(-100.0, -100.0, 2.0),
        Vec3::new(100.0, -100.0, 2.0),
        Vec3::new(100.0, 100.0, 2.0),
        Vec3::new(-100.0, 100.0, 2.0),
    );
    Arc::new(StageProbe::from_triangles(&[[a, c, b], [a, d, c]]))
}

/// An editor over a floor at height 2, its file in a fresh temporary folder.
fn editor(tag: &str) -> (Editor, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rbr-edit-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("edits.json");
    let _ = std::fs::remove_file(&path);
    let frame = Frame { origin: [748_000.0, 621_000.0] };
    let editor = Editor::new(path.clone(), frame, Edits::new("TM_test"), Some(floor()), library::Library::default());
    (editor, path)
}

#[test]
fn the_origin_is_read_from_the_stage_folder_and_a_missing_one_is_an_error() {
    let dir = std::env::temp_dir().join(format!("rbr-edit-origin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let missing = read_origin(&dir.join("nothing")).unwrap_err();
    assert!(missing.contains("tm-build.json"), "{missing}");
    std::fs::write(dir.join("tm-build.json"), r#"{"origin": [748805.0, 621688.5], "other": 1}"#).unwrap();
    assert_eq!(read_origin(&dir).unwrap(), [748_805.0, 621_688.5]);
    std::fs::write(dir.join("tm-build.json"), "{}").unwrap();
    assert!(read_origin(&dir).unwrap_err().contains("origin"));
}

#[test]
fn models_stand_on_the_shared_footing() {
    let (mut editor, _) = editor("footing");
    // The library is empty in tests: the missing id stands a one-metre box on the flat floor (2.0).
    let base = editor.model_base("nobody/nothing", 748_000.0, 621_000.0, 0.0, 1.0);
    assert!((base.y - 1.95).abs() < 1e-3, "{}", base.y);
    assert_eq!((base.x, base.z), (0.0, 0.0));
}

#[test]
fn the_edit_command_adds_moves_undoes_redoes_and_saves() {
    use serde_json::json;
    let (mut editor, path) = editor("serve-op");
    let added = editor
        .serve_op(
            &json!({"op": "add", "list": "tree_adds", "item": {"e": 748_001.0, "n": 621_002.0, "kind": "conifer"}}),
        )
        .unwrap();
    assert_eq!((added["list"].as_str(), added["index"].as_u64()), (Some("tree_adds"), Some(0)));
    editor.serve_op(&json!({"op": "move", "list": "tree_adds", "index": 0, "e": 748_005.0, "n": 621_006.0})).unwrap();
    assert_eq!(editor.edits().tree_adds[0].e, 748_005.0);
    assert_eq!(editor.serve_op(&json!({"op": "undo"})).unwrap()["undone"], true);
    assert_eq!(editor.edits().tree_adds[0].e, 748_001.0);
    assert_eq!(editor.serve_op(&json!({"op": "redo"})).unwrap()["redone"], true);
    editor.serve_op(&json!({"op": "save"})).unwrap();
    assert_eq!(Edits::load(&path).unwrap().tree_adds.len(), 1);
    assert!(editor.serve_op(&json!({"op": "tool"})).is_err());
}

#[test]
fn files_without_trims_or_covers_save_without_those_sections() {
    let (mut editor, path) = editor("no-sections");
    editor
        .serve_op(&serde_json::json!({"op": "add", "list": "props", "item": {"kind": "model", "id": "a/b", "e": 1, "n": 2, "yaw": 0}}))
        .unwrap();
    editor.save_now().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("trims") && !text.contains("covers"), "{text}");
    assert_eq!(Edits::load(&path).unwrap().props.len(), 1);
}

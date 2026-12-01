use super::*;
use rbr_render::camera::FreeFly;

fn floor() -> Arc<StageProbe> {
    let (a, b, c, d) = (
        Vec3::new(-100.0, -100.0, 2.0),
        Vec3::new(100.0, -100.0, 2.0),
        Vec3::new(100.0, 100.0, 2.0),
        Vec3::new(-100.0, 100.0, 2.0),
    );
    Arc::new(StageProbe::from_triangles(&[[a, c, b], [a, d, c]]))
}

const SIZE: Vec2 = Vec2::new(1280.0, 720.0);

/// An editor over a floor at height 2 with the camera 10 m above (5, -3) looking down and north (an eighth of a turn
/// off straight down), and its file in a fresh temporary folder.
fn editor(tag: &str) -> (Editor, PathBuf, Lens) {
    let dir = std::env::temp_dir().join(format!("rbr-edit-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("edits.json");
    let _ = std::fs::remove_file(&path);
    let frame = Frame { origin: [748_000.0, 621_000.0] };
    let mut editor = Editor::new(
        path.clone(),
        "TM_test".into(),
        frame,
        Edits::new("TM_test"),
        Some(floor()),
        None,
        Objects::default(),
    );
    let camera = FreeFly { position: Vec3::new(5.0, 12.0, -3.0), yaw: 0.0, pitch: -1.4 };
    let lens = camera.lens(1.0);
    editor.set_view(lens.view_projection(SIZE.x / SIZE.y), &lens, SIZE);
    (editor, path, lens)
}

fn frame_at(editor: &mut Editor, lens: &Lens, pixel: Vec2, now: Instant) {
    editor.pointer_moved(pixel);
    editor.set_view(lens.view_projection(SIZE.x / SIZE.y), lens, SIZE);
    editor.update(now);
}

fn click(editor: &mut Editor, lens: &Lens, pixel: Vec2, now: Instant) {
    frame_at(editor, lens, pixel, now);
    editor.left_button(true);
    editor.left_button(false);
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
fn a_new_prop_faces_the_camera() {
    let frame = Frame { origin: [1000.0, 2000.0] };
    let marker = Kind::Marker;
    let at = |eye| new_prop(&marker, Vec3::new(10.0, 5.0, 20.0), eye, &frame, 0.0);
    // The camera north of the prop: its front faces north; east of it: east.
    assert_eq!(at(Vec3::new(10.0, 8.0, 50.0)).yaw, 0.0);
    assert_eq!(at(Vec3::new(40.0, 8.0, 20.0)).yaw, 90.0);
    assert_eq!(at(Vec3::new(10.0, 8.0, -5.0)).yaw, 180.0);
    assert_eq!(at(Vec3::new(-20.0, 8.0, 20.0)).yaw, 270.0);
    let prop = at(Vec3::new(10.0, 8.0, 50.0));
    assert_eq!((prop.e, prop.n), (1010.0, 2020.0));
    assert_eq!(new_prop(&marker, Vec3::ZERO, Vec3::new(0.0, 1.0, 9.0), &frame, -15.0).yaw, 345.0);
}

#[test]
fn flying_to_a_marker_looks_at_it_from_behind_and_above() {
    let target = Vec3::new(30.0, 4.0, 10.0);
    let camera = fly_to(target, Vec3::new(0.0, -0.3, 1.0));
    assert!(camera.position.y > target.y && camera.position.z < target.z);
    let to = (target - camera.position).normalize();
    assert!((camera.forward() - to).length() < 1e-4);
}

#[test]
fn a_click_places_a_prop_on_the_ground_under_the_cursor_facing_the_camera() {
    let (mut editor, _, lens) = editor("place");
    editor.tool = Tool::Prop;
    editor.kind = Kind::Chevron { right: false };
    let now = Instant::now();
    click(&mut editor, &lens, SIZE / 2.0, now);
    assert_eq!(editor.doc.edits.props.len(), 1);
    let prop = &editor.doc.edits.props[0];
    // Where the centre ray meets the floor, in map metres (origin plus viewer x and north).
    let (hit, _) = {
        let hit = geo::pick(floor().as_ref(), lens.view_projection(SIZE.x / SIZE.y), Vec2::ZERO).unwrap();
        (hit, ())
    };
    assert!(
        (prop.e - (748_000.0 + f64::from(hit.x))).abs() < 1e-6
            && (prop.n - (621_000.0 + f64::from(hit.z))).abs() < 1e-6
    );
    assert!((hit.y - 2.0).abs() < 1e-3);
    // The camera is south of the prop (it looks north): the front faces south.
    assert!((prop.yaw - 180.0).abs() < 5.0, "{}", prop.yaw);
    assert_eq!(prop.kind, Kind::Chevron { right: false });
    assert_eq!(editor.selected, vec![Item::Prop(0)]);
}

#[test]
fn a_click_with_the_tree_tool_plants_the_pending_tree() {
    let (mut editor, _, lens) = editor("tree");
    editor.tool = Tool::Tree;
    editor.tree_kind = TreeKind::Broadleaf;
    editor.tree_species = "oak".to_owned();
    let now = Instant::now();
    click(&mut editor, &lens, SIZE / 2.0, now);
    assert_eq!(editor.doc.edits.tree_adds.len(), 1);
    let tree = &editor.doc.edits.tree_adds[0];
    let hit = geo::pick(floor().as_ref(), lens.view_projection(SIZE.x / SIZE.y), Vec2::ZERO).unwrap();
    assert!(
        (tree.e - (748_000.0 + f64::from(hit.x))).abs() < 1e-6
            && (tree.n - (621_000.0 + f64::from(hit.z))).abs() < 1e-6
    );
    assert_eq!(tree.kind, TreeKind::Broadleaf);
    assert_eq!(tree.species.as_deref(), Some("oak"));
    // Unset sizes mean the kind's defaults, as the build sizes them.
    assert_eq!((tree.height, tree.crown), (None, None));
    assert_eq!(editor.selected, vec![Item::TreeAdd(0)]);
}

#[test]
fn models_and_new_trees_stand_on_the_shared_footing() {
    let (mut editor, _, lens) = editor("footing");
    let now = Instant::now();
    frame_at(&mut editor, &lens, SIZE / 2.0, now);
    // The library is empty in tests: the missing id stands a one-metre box on the flat floor (2.0).
    editor.doc.add_prop(Prop {
        e: 748_000.0,
        n: 621_000.0,
        yaw: 0.0,
        kind: Kind::Model { id: "nobody/nothing".into(), scale: 1.0 },
    });
    let foot = editor.anchor(Item::Prop(0)).unwrap();
    assert!((foot.y - 1.95).abs() < 1e-3, "{}", foot.y);
    editor.doc.add_tree_add(TreeAdd {
        e: 748_000.0,
        n: 621_000.0,
        kind: TreeKind::Broadleaf,
        species: None,
        height: None,
        crown: None,
    });
    let foot = editor.anchor(Item::TreeAdd(0)).unwrap();
    assert!((foot.y - 1.95).abs() < 1e-3, "{}", foot.y);
}

#[test]
fn a_browser_drop_places_the_model_or_tree_under_the_cursor() {
    let (mut editor, _, lens) = editor("drop");
    let now = Instant::now();
    frame_at(&mut editor, &lens, SIZE / 2.0, now);
    assert!(editor.hover.is_some());
    assert!(editor.drop_payload("model:polyhaven/park_bench_01"));
    assert_eq!(editor.tool, Tool::Prop);
    assert_eq!(editor.library.chosen.as_deref(), Some("polyhaven/park_bench_01"));
    assert_eq!(editor.selected, vec![Item::Prop(0)]);
    assert!(editor.drop_payload("tree:Conifer:spruce"));
    assert_eq!(editor.tool, Tool::Tree);
    assert_eq!(editor.selected, vec![Item::TreeAdd(0)]);
    let tree = &editor.doc.edits.tree_adds[0];
    assert_eq!((tree.kind, tree.species.as_deref()), (TreeKind::Conifer, Some("spruce")));
    // No ground under the cursor (or over a panel) drops nothing.
    editor.hover = None;
    assert!(!editor.drop_payload("model:polyhaven/park_bench_01"));
    assert!(!editor.drop_payload("bogus"));
}

#[test]
fn q_and_e_turn_the_pending_prop_and_the_selected_one() {
    let (mut editor, _, lens) = editor("turn");
    editor.tool = Tool::Prop;
    editor.key(KeyCode::KeyE, keys::Mods::none());
    editor.key(KeyCode::KeyE, keys::Mods::none());
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    let placed = editor.doc.edits.props[0].yaw;
    editor.tool = Tool::Select;
    editor.key(KeyCode::KeyQ, keys::Mods::none());
    assert_eq!(editor.doc.edits.props[0].yaw, (placed - 15.0).rem_euclid(360.0));
    // The offset was spent by the placement.
    assert_eq!(editor.yaw_offset, 0.0);
    assert!(!editor.key(KeyCode::KeyW, keys::Mods::none()));
}

#[test]
fn a_click_places_a_disc_with_the_radius_and_classes() {
    let (mut editor, _, lens) = editor("disc");
    editor.tool = Tool::Disc;
    editor.disc_radius = 7.5;
    editor.disc_classes = vec![Class::Trees, Class::Grass];
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    let disc = &editor.doc.edits.remove[0];
    assert_eq!((disc.r, disc.what.clone()), (7.5, vec![Class::Trees, Class::Grass]));
}

#[test]
fn select_picks_the_nearest_marker_drag_moves_it_and_delete_removes_it() {
    let (mut editor, _, lens) = editor("select");
    let now = Instant::now();
    editor.tool = Tool::Prop;
    click(&mut editor, &lens, SIZE / 2.0, now);
    click(&mut editor, &lens, SIZE / 2.0 + Vec2::new(300.0, 0.0), now);
    assert_eq!(editor.doc.edits.props.len(), 2);
    editor.tool = Tool::Select;
    editor.selected = Vec::new();
    let first = editor.doc.edits.props[0].clone();
    // A click on the first marker (its glyph's middle is 0.8 m up) selects it, and one far from both selects nothing.
    let view = editor.view.unwrap();
    let marker = geo::project(
        view.view_projection,
        SIZE,
        Vec3::new(editor.frame.local(first.e, first.n).0, 2.8, editor.frame.local(first.e, first.n).1),
    )
    .unwrap()
    .0;
    click(&mut editor, &lens, marker, now);
    assert_eq!(editor.selected, vec![Item::Prop(0)]);
    click(&mut editor, &lens, Vec2::new(40.0, 40.0), now);
    assert!(editor.selected.is_empty());
    // A drag: press on the marker, move the pointer to another place, release.
    frame_at(&mut editor, &lens, marker, now);
    editor.left_button(true);
    let target = Vec2::new(640.0, 500.0);
    frame_at(&mut editor, &lens, target, now);
    editor.left_button(false);
    let moved = editor.doc.edits.props[0].clone();
    assert!((moved.e, moved.n) != (first.e, first.n));
    let expected = geo::pick(floor().as_ref(), lens.view_projection(SIZE.x / SIZE.y), geo::ndc(target, SIZE)).unwrap();
    assert_eq!(editor.frame.map_of(expected), (moved.e, moved.n));
    // The whole drag is one undo step.
    editor.key(KeyCode::KeyZ, keys::Mods::ctrl());
    assert_eq!(editor.doc.edits.props[0], first);
    editor.key(KeyCode::KeyY, keys::Mods::ctrl());
    assert_eq!(editor.doc.edits.props[0], moved);
    // Delete asks, Enter deletes the selected one.
    editor.selected = vec![Item::Prop(0)];
    editor.key(KeyCode::Delete, keys::Mods::none());
    assert!(editor.delete_pending);
    assert!(editor.key(KeyCode::Enter, keys::Mods::none()));
    assert_eq!(editor.doc.edits.props.len(), 1);
    assert!(editor.selected.is_empty());
}

#[test]
fn a_change_is_written_shortly_after_and_save_writes_it_at_once() {
    let (mut editor, path, lens) = editor("save");
    let now = Instant::now();
    editor.tool = Tool::Prop;
    click(&mut editor, &lens, SIZE / 2.0, now);
    assert!(!path.exists());
    frame_at(&mut editor, &lens, SIZE / 2.0, now + AUTOSAVE / 2);
    assert!(!path.exists());
    frame_at(&mut editor, &lens, SIZE / 2.0, now + AUTOSAVE * 2);
    assert_eq!(Edits::load(&path).unwrap().props.len(), 1);
    assert!(!editor.dirty());
    editor.key(KeyCode::KeyZ, keys::Mods::ctrl());
    assert!(editor.dirty());
    editor.key(KeyCode::KeyS, keys::Mods::ctrl());
    assert!(Edits::load(&path).unwrap().props.is_empty() && !editor.dirty());
}

#[test]
fn clicks_on_the_panel_go_to_egui_and_not_to_the_stage() {
    let (mut editor, _, lens) = editor("panel");
    editor.tool = Tool::Prop;
    editor.panel = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(290.0, 720.0));
    click(&mut editor, &lens, Vec2::new(100.0, 360.0), Instant::now());
    assert!(editor.doc.edits.props.is_empty());
    assert!(editor.take_events().iter().any(|e| matches!(e, egui::Event::PointerButton { pressed: true, .. })));
    assert!(editor.hover.is_none());
}

/// Clicks the Cover tool's corners, four around the middle of the image.
fn draw_cover(editor: &mut Editor, lens: &Lens, now: Instant) {
    for d in [Vec2::new(-120.0, -80.0), Vec2::new(120.0, -80.0), Vec2::new(120.0, 80.0), Vec2::new(-120.0, 80.0)] {
        click(editor, lens, SIZE / 2.0 + d, now);
    }
}

#[test]
fn the_cover_tool_draws_a_polygon_and_enter_finishes_it() {
    let (mut editor, _, lens) = editor("cover");
    editor.set_tool(Tool::Cover);
    editor.cover_kind = CoverKind::Bramble;
    editor.cover_density = 0.5;
    editor.cover_height = Some([0.7, 1.3]);
    draw_cover(&mut editor, &lens, Instant::now());
    assert_eq!(editor.draft.as_ref().map(|d| d.points.len()), Some(4));
    assert_eq!(editor.draft.as_ref().map(|d| d.tool), Some(Tool::Cover));
    assert!(editor.key(KeyCode::Enter, keys::Mods::none()));
    assert!(editor.draft.is_none());
    let covers = &editor.doc.edits.covers;
    assert_eq!(covers.len(), 1);
    assert_eq!(covers[0].polygon.len(), 4);
    assert_eq!((covers[0].kind, covers[0].density, covers[0].height), (CoverKind::Bramble, 0.5, Some([0.7, 1.3])));
    assert_eq!(editor.selected, vec![Item::Cover(0)]);
    // Enter with no draft is not taken.
    assert!(!editor.key(KeyCode::Enter, keys::Mods::none()));
    // The saved file holds the track maker's shape.
    editor.key(KeyCode::KeyS, keys::Mods::ctrl());
    let path = editor.path.clone();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"kind\": \"bramble\""), "{text}");
    assert!(text.contains("\"density\": 0.5"), "{text}");
    assert!(Edits::from_json(&text).unwrap() == editor.doc.edits);
}

#[test]
fn the_trim_tool_draws_a_polygon_and_enter_finishes_it() {
    let (mut editor, _, lens) = editor("trim");
    editor.set_tool(Tool::Trim);
    editor.trim_max = 1.5;
    editor.trim_min = Some(1.0);
    editor.trim_trimmed = true;
    draw_cover(&mut editor, &lens, Instant::now());
    assert_eq!(editor.draft.as_ref().map(|d| d.points.len()), Some(4));
    assert_eq!(editor.draft.as_ref().map(|d| d.tool), Some(Tool::Trim));
    assert!(editor.key(KeyCode::Enter, keys::Mods::none()));
    assert!(editor.draft.is_none());
    let trims = &editor.doc.edits.trims;
    assert_eq!(trims.len(), 1);
    assert_eq!(trims[0].polygon.len(), 4);
    assert_eq!((trims[0].max_height, trims[0].min_height, trims[0].trimmed), (1.5, Some(1.0), true));
    assert_eq!(editor.selected, vec![Item::Trim(0)]);
    // The saved file holds the track maker's shape.
    editor.key(KeyCode::KeyS, keys::Mods::ctrl());
    let path = editor.path.clone();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"max_height\": 1.5"), "{text}");
    assert!(text.contains("\"trimmed\": true"), "{text}");
    assert_eq!(Edits::from_json(&text).unwrap(), editor.doc.edits);
}

#[test]
fn the_patch_tool_shares_the_polygon_flow_and_the_first_corner_closes() {
    let (mut editor, _, lens) = editor("patch");
    editor.set_tool(Tool::Patch);
    editor.patch_ground = Ground::Gravel;
    let now = Instant::now();
    let corners = [Vec2::new(-100.0, -60.0), Vec2::new(100.0, -60.0), Vec2::new(0.0, 90.0)];
    for c in corners {
        click(&mut editor, &lens, SIZE / 2.0 + c, now);
    }
    assert_eq!(editor.draft.as_ref().map(|d| d.points.len()), Some(3));
    // Esc drops the draft.
    assert!(editor.key(KeyCode::Escape, keys::Mods::none()));
    assert!(editor.draft.is_none() && editor.doc.edits.patches.is_empty());
    assert!(!editor.key(KeyCode::Escape, keys::Mods::none()));
    for c in corners {
        click(&mut editor, &lens, SIZE / 2.0 + c, now);
    }
    // Clicking the first corner closes the ring.
    click(&mut editor, &lens, SIZE / 2.0 + corners[0], now);
    assert!(editor.draft.is_none());
    assert_eq!(editor.doc.edits.patches.len(), 1);
    assert_eq!(editor.doc.edits.patches[0].ground, Ground::Gravel);
    assert_eq!(editor.doc.edits.patches[0].polygon.len(), 3);
    assert_eq!(editor.selected, vec![Item::Patch(0)]);
}

#[test]
fn a_corner_drags_a_vertex_clicking_inside_selects_and_delete_removes() {
    let (mut editor, _, lens) = editor("vertex");
    editor.set_tool(Tool::Cover);
    let now = Instant::now();
    draw_cover(&mut editor, &lens, now);
    editor.key(KeyCode::Enter, keys::Mods::none());
    editor.set_tool(Tool::Select);
    editor.selected = Vec::new();
    // The middle of the image is inside the polygon: it selects the cover.
    click(&mut editor, &lens, SIZE / 2.0, now);
    assert_eq!(editor.selected, vec![Item::Cover(0)]);
    // Pressing a corner and moving the pointer drags that vertex.
    let first = editor.doc.edits.covers[0].polygon[0];
    let (x, z) = editor.frame.local(first[0], first[1]);
    let at = geo::project(editor.view.unwrap().view_projection, SIZE, Vec3::new(x, 2.3, z)).unwrap().0;
    frame_at(&mut editor, &lens, at, now);
    editor.left_button(true);
    let target = SIZE / 2.0 + Vec2::new(40.0, 60.0);
    frame_at(&mut editor, &lens, target, now);
    editor.left_button(false);
    let moved = editor.doc.edits.covers[0].polygon[0];
    assert_ne!(moved, first);
    let expected = geo::pick(floor().as_ref(), lens.view_projection(SIZE.x / SIZE.y), geo::ndc(target, SIZE)).unwrap();
    assert_eq!(editor.frame.map_of(expected), (moved[0], moved[1]));
    // One undo takes the corner back.
    editor.key(KeyCode::KeyZ, keys::Mods::ctrl());
    assert_eq!(editor.doc.edits.covers[0].polygon[0], first);
    // Delete asks, Enter deletes the area.
    editor.selected = vec![Item::Cover(0)];
    editor.key(KeyCode::Delete, keys::Mods::none());
    assert!(editor.delete_pending && !editor.doc.edits.covers.is_empty());
    editor.key(KeyCode::Enter, keys::Mods::none());
    assert!(editor.doc.edits.covers.is_empty() && editor.selected.is_empty());
}

#[test]
fn files_without_trims_save_without_a_trims_section() {
    let (mut editor, path, lens) = editor("no-trims");
    editor.tool = Tool::Prop;
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    editor.key(KeyCode::KeyS, keys::Mods::ctrl());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("trims"), "{text}");
    assert_eq!(Edits::load(&path).unwrap().props.len(), 1);
}

#[test]
fn files_without_covers_save_without_a_covers_section() {
    let (mut editor, path, lens) = editor("no-covers");
    editor.tool = Tool::Prop;
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    editor.key(KeyCode::KeyS, keys::Mods::ctrl());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("covers"), "{text}");
    assert_eq!(Edits::load(&path).unwrap().props.len(), 1);
}

#[test]
fn the_overlay_paints_patches_covers_corners_and_the_draft() {
    let (mut editor, _, lens) = editor("area-paint");
    editor.doc.add_patch(vec![[748_003.0, 620_995.0], [748_007.0, 620_995.0], [748_007.0, 620_999.0]], Ground::Dirt);
    editor.doc.add_cover(
        vec![[748_003.0, 621_001.0], [748_007.0, 621_001.0], [748_007.0, 621_005.0], [748_003.0, 621_005.0]],
        CoverKind::Scrub,
        0.5,
        Some([1.0, 2.0]),
    );
    editor.doc.add_trim(
        vec![[748_010.0, 621_010.0], [748_014.0, 621_010.0], [748_014.0, 621_014.0], [748_010.0, 621_014.0]],
        1.5,
        Some(1.0),
        true,
    );
    editor.selected = vec![Item::Cover(0)];
    editor.set_tool(Tool::Cover);
    frame_at(&mut editor, &lens, SIZE / 2.0, Instant::now());
    editor.draft = Some(Draft { tool: Tool::Cover, points: vec![[748_010.0, 621_010.0]] });
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
        ..Default::default()
    };
    let mut output = ctx.run_pass(input, |ctx| editor.paint(ctx));
    output.textures_delta.clear();
    assert!(!output.shapes.is_empty());
}

/// An editor with the test library, a model chosen, and the tool on Place prop.
fn model_editor(tag: &str) -> (Editor, Lens) {
    let (mut editor, _, lens) = editor(tag);
    editor.library = library::tests::library();
    editor.library.chosen = Some("polyhaven/park_bench_01".into());
    editor.library.scale = 1.5;
    editor.tool = Tool::Prop;
    editor.kind = Kind::Model { id: String::new(), scale: 1.0 };
    (editor, lens)
}

#[test]
fn a_click_places_the_chosen_library_model_at_the_scale_and_none_chosen_places_nothing() {
    let (mut editor, lens) = model_editor("model");
    editor.library.chosen = None;
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    assert!(editor.doc.edits.props.is_empty());
    editor.library.chosen = Some("polyhaven/park_bench_01".into());
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    assert_eq!(editor.doc.edits.props[0].kind, Kind::Model { id: "polyhaven/park_bench_01".into(), scale: 1.5 });
}

#[test]
fn ctrl_d_copies_the_selection_two_metres_to_the_cameras_right_and_selects_the_copy() {
    let (mut editor, lens) = model_editor("duplicate");
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    let first = editor.doc.edits.props[0].clone();
    // The camera looks north: its right is east.
    assert!(editor.key(KeyCode::KeyD, keys::Mods::ctrl()));
    assert_eq!(editor.doc.edits.props.len(), 2);
    let copy = &editor.doc.edits.props[1];
    assert!((copy.e - first.e - 2.0).abs() < 1e-6 && (copy.n - first.n).abs() < 1e-6, "{copy:?}");
    assert_eq!((copy.yaw, &copy.kind), (first.yaw, &first.kind));
    assert_eq!(editor.selected, vec![Item::Prop(1)]);
    // Nothing selected copies nothing; a disc copies too.
    editor.selected = Vec::new();
    editor.key(KeyCode::KeyD, keys::Mods::ctrl());
    assert_eq!(editor.doc.edits.props.len(), 2);
    editor.tool = Tool::Disc;
    click(&mut editor, &lens, SIZE / 2.0, Instant::now());
    editor.key(KeyCode::KeyD, keys::Mods::ctrl());
    assert_eq!(editor.doc.edits.remove.len(), 2);
    // One undo takes the copy back.
    editor.key(KeyCode::KeyZ, keys::Mods::ctrl());
    assert_eq!(editor.doc.edits.remove.len(), 1);
}

#[test]
fn a_dragged_prop_stays_on_the_ground_because_no_height_is_stored() {
    let (mut editor, lens) = model_editor("snap");
    let now = Instant::now();
    click(&mut editor, &lens, SIZE / 2.0, now);
    editor.tool = Tool::Select;
    let at = editor.anchor(Item::Prop(0)).unwrap();
    let marker = geo::project(editor.view.unwrap().view_projection, SIZE, at + Vec3::Y * 0.8).unwrap().0;
    frame_at(&mut editor, &lens, marker, now);
    editor.left_button(true);
    frame_at(&mut editor, &lens, Vec2::new(700.0, 520.0), now);
    editor.left_button(false);
    let moved = editor.anchor(Item::Prop(0)).unwrap();
    assert_ne!((moved.x, moved.z), (at.x, at.z));
    // The listed model stands on its footing: the flat floor less the shared 5 cm sink.
    assert!((moved.y - 1.95).abs() < 1e-3, "{moved}");
}

#[test]
fn tab_folds_the_panel_and_the_cursor_reads_in_map_metres() {
    let (mut editor, _, lens) = editor("fold");
    assert!(editor.key(KeyCode::Tab, keys::Mods::none()) && editor.folded);
    frame_at(&mut editor, &lens, SIZE / 2.0, Instant::now());
    let (e, n) = editor.cursor_map().unwrap();
    let hit = editor.hover.unwrap();
    assert_eq!((e, n), (748_000.0 + f64::from(hit.x), 621_000.0 + f64::from(hit.z)));
    editor.key(KeyCode::Tab, keys::Mods::none());
    assert!(!editor.folded);
}

#[test]
fn the_overlay_paints_library_models_listed_unlisted_and_with_no_index() {
    let (mut editor, lens) = model_editor("model-paint");
    let now = Instant::now();
    click(&mut editor, &lens, SIZE / 2.0, now);
    editor.library.chosen = Some("nobody/nothing".into());
    click(&mut editor, &lens, SIZE / 2.0 + Vec2::new(200.0, 0.0), now);
    assert_eq!(editor.doc.edits.props.len(), 2);
    let ctx = egui::Context::default();
    for with_index in [true, false] {
        if !with_index {
            editor.library = library::Library::load(None);
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, |ctx| editor.paint(ctx));
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

#[test]
fn the_overlay_paints_every_kind_without_a_view_or_with_one() {
    let (mut editor, _, lens) = editor("paint");
    let ctx = egui::Context::default();
    let run = |editor: &mut Editor| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
            ..Default::default()
        };
        ctx.run_pass(input, |ctx| editor.paint(ctx)).textures_delta.clear();
    };
    run(&mut editor);
    let now = Instant::now();
    editor.tool = Tool::Prop;
    editor.library = library::tests::library();
    editor.library.chosen = Some("kenney/traffic_cone".into());
    for kind in ui::kinds() {
        editor.kind = kind;
        click(&mut editor, &lens, SIZE / 2.0 + Vec2::new(0.0, -10.0), now);
    }
    editor.tool = Tool::Disc;
    click(&mut editor, &lens, SIZE / 2.0, now);
    run(&mut editor);
    assert!(editor.panel.width() > 100.0, "{:?}", editor.panel);
    assert_eq!(editor.doc.edits.props.len(), ui::kinds().len());
}

/// The real stage (`RBR_DATA`, and TM_chevron under the launcher's tracks folder): a camera 10 m above driveline
/// points looking straight down picks the road at the point, within 0.5 m in map coordinates.
#[test]
#[ignore = "needs the installed TM_chevron stage and RBR_DATA"]
fn picking_below_a_camera_over_the_driveline_lands_on_the_road() {
    let folder = std::env::var_os("HOME").map(PathBuf::from).unwrap().join(".local/share/rerbr/tracks/TM_chevron");
    let stage = folder.join("track-1_M").display().to_string();
    let data = Data::from_env().expect("RBR_DATA");
    let probe = load_probe(&data, &stage).expect("the stage's collision");
    let frame = Frame { origin: read_origin(&folder).unwrap() };
    let text = std::fs::read_to_string(folder.join("driveline.ini")).unwrap();
    let points: Vec<[f32; 3]> = text
        .lines()
        .filter(|l| l.starts_with('K'))
        .filter_map(|l| {
            let v: Vec<f32> = l.split_once('=')?.1.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            Some([v[0], v[1], v[2]])
        })
        .collect();
    assert!(points.len() > 1000);
    let mut worst: f64 = 0.0;
    for k in (0..points.len()).step_by(points.len() / 40) {
        let [x, y, z] = points[k];
        // The viewer's camera over the point: (x, z + h, y), looking straight down with north up the image.
        let lens = Lens {
            eye: Vec3::new(x, z + 10.0, y),
            forward: -Vec3::Y,
            up: Vec3::Z,
            fov: 1.0,
            near: rbr_render::coords::NEAR,
        };
        let vp = lens.view_projection(16.0 / 9.0);
        let hit = geo::pick(&probe, vp, Vec2::ZERO).expect("the road under the camera");
        let (e, n) = frame.map_of(hit);
        let (te, tn) = (frame.origin[0] + f64::from(x), frame.origin[1] + f64::from(y));
        let miss = (e - te).hypot(n - tn);
        worst = worst.max(miss);
        assert!(miss < 0.5, "point {k}: {miss} m off");
        assert!((hit.y - z).abs() < 1.5, "point {k}: road at {} but the driveline at {z}", hit.y);
    }
    eprintln!("worst miss over the sampled driveline: {worst:.4} m");
}

#[test]
fn the_map_toggles_picks_in_plan_and_leaves_on_double_click() {
    let (mut editor, _, lens) = editor("mapmode");
    assert!(!editor.map_mode());
    editor.toggle_map();
    assert!(editor.map_mode());
    let map = editor.map.clone().expect("map on");
    // Without a line or a cursor the map opens on the stage origin at 400 m across.
    assert_eq!(map.centre, [748_000.0, 621_000.0]);
    assert_eq!(map.span_m, 400.0);
    // The overlay point of the origin is the image's centre (points: scale 1 in tests).
    assert_eq!(editor.screen_of(748_000.0, 621_000.0), Some(Vec2::new(640.0, 360.0)));
    // A wheel-up over the stage zooms about the cursor.
    editor.pointer_moved(Vec2::new(640.0, 360.0));
    editor.scrolled(Vec2::new(0.0, 1.0));
    assert!(editor.map.as_ref().expect("map on").span_m < 400.0);
    editor.toggle_map();
    assert!(!editor.map_mode());
    editor.toggle_map();
    // A prop at the cursor's ground is picked by a click in plan.
    let item = editor.doc.add_prop(Prop { e: 748_000.0, n: 621_000.0, yaw: 0.0, kind: Kind::Marker });
    editor.set_view(lens.view_projection(SIZE.x / SIZE.y), &lens, SIZE);
    editor.update(Instant::now());
    editor.map_click();
    assert_eq!(editor.selected, vec![item]);
    // A second click soon after is a double-click: the 3D camera flies there and the map closes.
    editor.map_click();
    assert!(!editor.map_mode());
    assert!(editor.take_fly().is_some());
}

#[test]
fn b_cycles_the_backdrop_through_what_the_cache_holds() {
    let (mut editor, _, _) = editor("backdrop");
    assert_eq!(editor.backdrop(), Backdrop::Stage);
    // Without map data only the stage and the plain ground are offered.
    assert!(editor.map_data().is_none());
    assert!(editor.key(KeyCode::KeyB, keys::Mods::shift()));
    assert_eq!(editor.backdrop(), Backdrop::None);
    assert!(editor.status.contains("none"));
    assert!(editor.key(KeyCode::KeyB, keys::Mods::shift()));
    assert_eq!(editor.backdrop(), Backdrop::Stage);
    // The cached image uploads to a texture the panel paints (the window's path, no renderer needed).
    editor.map_cache = Some(("key".into(), vec![128; 640 * 360 * 4], 640, 360));
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 360.0))),
        ..Default::default()
    };
    let mut output = ctx.run_pass(input, |ctx| {
        assert!(editor.map_texture(ctx).is_some());
    });
    output.textures_delta.clear();
}

#[test]
fn shift_click_toggles_and_a_selects_all_alt_a_clears_ctrl_i_inverts() {
    let (mut editor, _, lens) = editor("multi");
    let now = Instant::now();
    editor.tool = Tool::Prop;
    click(&mut editor, &lens, SIZE / 2.0, now);
    click(&mut editor, &lens, SIZE / 2.0 + Vec2::new(300.0, 0.0), now);
    // Placing selects the new prop alone; A selects both.
    assert_eq!(editor.selected, vec![Item::Prop(1)]);
    editor.tool = Tool::Select;
    assert!(editor.key(KeyCode::KeyA, keys::Mods::none()));
    assert_eq!(editor.selected.len(), 2);
    // Shift+click the second marker toggles it back out.
    editor.set_mods(keys::Mods::shift());
    let glyph = editor.anchor(Item::Prop(1)).unwrap() + Vec3::Y * 0.8;
    let at = geo::project(editor.view.unwrap().view_projection, SIZE, glyph).unwrap().0;
    frame_at(&mut editor, &lens, at, now);
    editor.left_button(true);
    editor.left_button(false);
    assert_eq!(editor.selected, vec![Item::Prop(0)]);
    editor.set_mods(keys::Mods::none());
    // A selects all, Alt+A clears, Ctrl+I inverts back to all.
    assert!(editor.key(KeyCode::KeyA, keys::Mods::none()));
    assert_eq!(editor.selected.len(), 2);
    assert!(editor.key(KeyCode::KeyA, keys::Mods::alt()));
    assert!(editor.selected.is_empty());
    assert!(editor.key(KeyCode::KeyI, keys::Mods::ctrl()));
    assert_eq!(editor.selected.len(), 2);
}

#[test]
fn b_arms_a_box_and_a_click_on_empty_clears() {
    let (mut editor, _, lens) = editor("box");
    let now = Instant::now();
    editor.tool = Tool::Prop;
    click(&mut editor, &lens, SIZE / 2.0, now);
    click(&mut editor, &lens, SIZE / 2.0 + Vec2::new(300.0, 0.0), now);
    editor.tool = Tool::Select;
    editor.selected = Vec::new();
    // B arms the next drag; a box over the left marker selects only it.
    assert!(editor.key(KeyCode::KeyB, keys::Mods::none()));
    let glyph = editor.anchor(Item::Prop(0)).unwrap() + Vec3::Y * 0.8;
    let at = geo::project(editor.view.unwrap().view_projection, SIZE, glyph).unwrap().0;
    frame_at(&mut editor, &lens, at - Vec2::new(100.0, 100.0), now);
    editor.left_button(true);
    frame_at(&mut editor, &lens, at + Vec2::new(100.0, 100.0), now);
    editor.left_button(false);
    assert_eq!(editor.selected, vec![Item::Prop(0)]);
    // A click on empty ground clears (a box too small to hold anything).
    click(&mut editor, &lens, Vec2::new(40.0, 40.0), now);
    assert!(editor.selected.is_empty());
}

#[test]
fn g_grabs_r_rotates_and_s_scales_with_typed_values_and_esc_cancels() {
    let (mut editor, _, lens) = editor("transform");
    let now = Instant::now();
    editor.tool = Tool::Prop;
    editor.kind = Kind::Marker;
    click(&mut editor, &lens, SIZE / 2.0, now);
    editor.tool = Tool::Select;
    let first = editor.doc.edits.props[0].clone();
    // G then a pointer move grabs the prop along the ground.
    assert!(editor.key(KeyCode::KeyG, keys::Mods::none()));
    assert!(editor.transform.is_some());
    frame_at(&mut editor, &lens, SIZE / 2.0 + Vec2::new(100.0, 0.0), now);
    let moved = editor.doc.edits.props[0].clone();
    assert!((moved.e, moved.n) != (first.e, first.n));
    // Esc cancels back to the start.
    assert!(editor.key(KeyCode::Escape, keys::Mods::none()));
    assert!(editor.transform.is_none());
    assert_eq!(editor.doc.edits.props[0], first);
    // G, type 2, Enter moves 2 m east with no drag.
    assert!(editor.key(KeyCode::KeyG, keys::Mods::none()));
    assert!(editor.key(KeyCode::Digit2, keys::Mods::none()));
    assert!(editor.key(KeyCode::Enter, keys::Mods::none()));
    let typed = editor.doc.edits.props[0].clone();
    assert!(((typed.e - first.e) - 2.0).abs() < 1e-6 && (typed.n - first.n).abs() < 1e-6, "{typed:?} {first:?}");
    // R, type 90, Enter turns the yaw 90 degrees from the start.
    assert!(editor.key(KeyCode::KeyR, keys::Mods::none()));
    assert!(editor.key(KeyCode::Digit9, keys::Mods::none()));
    assert!(editor.key(KeyCode::Digit0, keys::Mods::none()));
    assert!(editor.key(KeyCode::Enter, keys::Mods::none()));
    let yaw = editor.doc.edits.props[0].yaw;
    assert!((yaw - first.yaw - 90.0).rem_euclid(360.0).abs() < 1e-6, "{yaw} {first:?}");
    // S with a typed factor scales a fence's height from its snapshot.
    editor.doc.edits.fences.push(rbr_stage_edits::Fence {
        line: vec![[0.0, 0.0], [10.0, 0.0]],
        kind: rbr_stage_edits::FenceType::WoodPostWire,
        height: 1.0,
    });
    editor.selected = vec![Item::Fence(0)];
    assert!(editor.key(KeyCode::KeyS, keys::Mods::none()));
    assert!(editor.key(KeyCode::Digit2, keys::Mods::none()));
    assert!(editor.key(KeyCode::Enter, keys::Mods::none()));
    assert_eq!(editor.doc.edits.fences[0].height, 2.0);
    // One undo takes the whole scale back.
    editor.key(KeyCode::KeyZ, keys::Mods::ctrl());
    assert_eq!(editor.doc.edits.fences[0].height, 1.0);
}

#[test]
fn shift_d_duplicates_and_grabs_and_h_hides_alt_h_unhides() {
    let (mut editor, _, lens) = editor("dup-hide");
    let now = Instant::now();
    editor.tool = Tool::Prop;
    editor.kind = Kind::Marker;
    click(&mut editor, &lens, SIZE / 2.0, now);
    // Shift+D duplicates the selection and grabs the copy; Esc cancels the grab and the copy.
    assert!(editor.key(KeyCode::KeyD, keys::Mods::shift()));
    assert_eq!(editor.doc.edits.props.len(), 2);
    assert!(editor.transform.is_some());
    assert!(editor.key(KeyCode::Escape, keys::Mods::none()));
    assert_eq!(editor.doc.edits.props.len(), 1);
    // H hides the selection: picking sees nothing until Alt+H unhides.
    assert!(editor.key(KeyCode::KeyA, keys::Mods::none()));
    assert!(editor.key(KeyCode::KeyH, keys::Mods::none()));
    assert_eq!(editor.hidden.len(), 1);
    assert!(editor.selected.is_empty());
    assert!(editor.nearest(SIZE / 2.0).is_none());
    assert!(editor.key(KeyCode::KeyH, keys::Mods::alt()));
    assert!(editor.hidden.is_empty());
    assert!(editor.key(KeyCode::KeyA, keys::Mods::none()));
    assert_eq!(editor.selected.len(), 1);
}

#[test]
fn numpad_views_frame_fly_and_ortho() {
    let (mut editor, _, _lens) = editor("views");
    // Numpad 1 faces north from the south, Ctrl+numpad 1 the opposite.
    assert!(editor.key(KeyCode::Numpad1, keys::Mods::none()));
    let front = editor.take_fly().expect("front view");
    assert!((front.forward() - Vec3::Z).length() < 1e-3);
    assert!(editor.key(KeyCode::Numpad1, keys::Mods::ctrl()));
    let back = editor.take_fly().expect("back view");
    assert!((back.forward() + Vec3::Z).length() < 1e-3);
    // Numpad 7 is the top orthographic map, keeping the toggle.
    assert!(editor.key(KeyCode::Numpad7, keys::Mods::none()));
    assert!(editor.map_mode());
    assert!(editor.key(KeyCode::Numpad7, keys::Mods::none()));
    assert!(!editor.map_mode());
    // Numpad . frames the selection, Home frames all.
    let item = editor.doc.add_prop(Prop { e: 748_000.0, n: 621_000.0, yaw: 0.0, kind: Kind::Marker });
    editor.selected = vec![item];
    assert!(editor.key(KeyCode::NumpadDecimal, keys::Mods::none()));
    assert!(editor.take_fly().is_some());
    assert!(editor.key(KeyCode::Home, keys::Mods::none()));
    assert!(editor.take_fly().is_some());
    // Shift+Backquote toggles fly, numpad 5 the ortho switch, T and N the panels.
    assert!(!editor.fly_mode());
    assert!(editor.key(KeyCode::Backquote, keys::Mods::shift()));
    assert!(editor.fly_mode());
    assert!(editor.key(KeyCode::Numpad5, keys::Mods::none()));
    assert!(editor.ortho());
    assert!(editor.key(KeyCode::KeyT, keys::Mods::none()));
    assert!(!editor.show_toolbar);
    assert!(editor.key(KeyCode::KeyN, keys::Mods::none()));
    assert!(!editor.show_sidebar && editor.folded);
}

use super::*;
use crate::stage::{Draw, FaceRole, Layer, Lod};
use rbr_formats::{ini, sgc};
use rbr_recording::detach;

use super::files::folder;
use super::meshes::{build_meshes, in_draw_order};
use super::parts::{detach_part, interior_part_for, part_for};
use super::shading::{draw_state, list_for, pass_for, FaceStyle, List, Pass};

#[test]
fn folder_is_the_second_component() {
    assert_eq!(folder("Cars\\xsara\\xsara.sgc"), Some("xsara"));
    assert_eq!(folder("Cars/Lancer_EVO_VII/x.sgc"), Some("Lancer_EVO_VII"));
    assert_eq!(folder("Cars"), None);
}

#[test]
fn mirrored_mesh_keeps_its_triangles_and_bad_triangles_are_dropped() {
    let mesh = sgc::Mesh {
        node: sgc::Node {
            name: "e_test".to_owned(),
            id: 1,
            parent: -1,
            transform: sgc::Transform {
                scale: [0.0; 3],
                axis: [0.0; 3],
                angle: 0.0,
                translation: [0.0; 3],
                axis2: [0.0; 3],
                angle2: 0.0,
            },
            world: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
        },
        damageable: false,
        centre: [0.0; 3],
        half_extent: [0.0; 3],
        stream_flags: sgc::STREAM_VERTICES,
        vertices: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .map(|position| sgc::Vertex { position, normal: [0.0, 0.0, 1.0] })
            .to_vec(),
        uvs: Vec::new(),
        aux: Vec::new(),
        // The second triangle names vertex 9, which the mesh does not have.
        triangles: vec![[0, 1, 2], [0, 1, 9]],
        faces: vec![sgc::Face { name: "m".to_owned(), prim_count: 2, min_vertex: 0, num_vertices: 3, start_index: 0 }],
        morph_targets: Vec::new(),
        morph_lists: Vec::new(),
    };
    let key = TextureRef { set: TextureSet::Car, index: 4 };
    let opaque = |texture| FaceStyle {
        texture,
        scrape: None,
        normal: None,
        shade: None,
        pass: Pass::Opaque,
        order: (List::Opaque, 0),
    };
    let plain = build_meshes(&mesh, Mat4::IDENTITY, &[opaque(Some(key))]);
    assert_eq!(plain.bad_triangles, 1);
    let [(_, plain, MeshDamage { dents: None, crack: None, .. })] = &plain.meshes[..] else {
        panic!("one mesh");
    };
    assert_eq!(plain.indices, vec![0, 1, 2]);
    assert_eq!(
        plain.draws,
        vec![Draw { indices: 0..3, state: draw_state(Some(key), None, None, Pass::Opaque, None), lod: Lod::Always }]
    );

    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let mirrored = build_meshes(&mesh, mirror, &[opaque(None)]);
    let mirrored = &mirrored.meshes[0].1;
    let corners: Vec<[f32; 3]> = mirrored.indices.iter().map(|&i| mirrored.vertices[i as usize].position).collect();
    assert_eq!(corners, [[0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    assert_eq!(mirrored.draws[0].state.textures, [None, None]);

    // Two faces drawn at different points: one mesh each, with only the vertices it uses.
    let two = sgc::Mesh {
        triangles: vec![[0, 1, 2], [1, 2, 0]],
        faces: vec![
            sgc::Face { prim_count: 1, ..mesh.faces[0].clone() },
            sgc::Face { prim_count: 1, start_index: 3, ..mesh.faces[0].clone() },
        ],
        ..mesh.clone()
    };
    let pane = FaceStyle {
        texture: None,
        scrape: None,
        normal: None,
        shade: None,
        pass: Pass::Blended,
        order: (List::Opaque, 1),
    };
    let later = FaceStyle { order: (List::Opaque, 2), ..opaque(None) };
    let built = build_meshes(&two, Mat4::IDENTITY, &[later, pane]);
    assert_eq!(built.meshes.len(), 2);
    assert_eq!(built.meshes[0].0, (List::Opaque, 1));
    assert_eq!(built.meshes[0].1.indices, vec![0, 1, 2]);
    assert_eq!(built.meshes[0].1.vertices[0].position, [1.0, 0.0, 0.0]);
    // The solid face after the blended pane is drawn after it, in the blended layer.
    let ordered = in_draw_order(built.meshes);
    assert!(ordered[0].0.draws[0].state.blend);
    assert_eq!(ordered[1].0.layer, Layer::Blended);
}

#[test]
fn interior_panels_detach_with_their_exterior_part() {
    assert_eq!(detach_part("e_door_l"), detach::part_index("e_door_l"));
    assert_eq!(detach_part("i_door_l"), detach::part_index("e_door_l"));
    assert_eq!(detach_part("i_bumper_f"), detach::part_index("e_bumper_f"));
    assert_eq!(detach_part("i_body"), None);
}

#[test]
fn a_damaged_panel_moves_by_its_placed_delta_and_scrapes() {
    let mut mesh = sgc::Mesh {
        node: sgc::Node {
            name: "e_body".to_owned(),
            id: 1,
            parent: -1,
            transform: sgc::Transform {
                scale: [0.0; 3],
                axis: [0.0; 3],
                angle: 0.0,
                translation: [0.0; 3],
                axis2: [0.0; 3],
                angle2: 0.0,
            },
            world: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
        },
        damageable: true,
        centre: [0.0; 3],
        half_extent: [0.0; 3],
        stream_flags: sgc::STREAM_VERTICES,
        vertices: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .map(|position| sgc::Vertex { position, normal: [0.0, 0.0, 1.0] })
            .to_vec(),
        uvs: Vec::new(),
        aux: Vec::new(),
        // Drawn from vertex 2 first, so the drawn order differs from the panel's.
        triangles: vec![[2, 0, 1]],
        faces: vec![sgc::Face { name: "m".to_owned(), prim_count: 1, min_vertex: 0, num_vertices: 3, start_index: 0 }],
        morph_targets: vec![sgc::MorphTarget {
            flag: 1,
            deltas: vec![[0.0, 0.0, -0.001], [0.0; 3], [0.002, 0.0, 0.0]],
        }],
        // Zone 1 moves vertex 2 fully and vertex 0 by half.
        morph_lists: vec![Vec::new(), vec![(2, 1.0), (0, 0.5)]],
    };
    let style = FaceStyle {
        texture: None,
        scrape: None,
        normal: None,
        shade: None,
        pass: Pass::Opaque,
        order: (List::Opaque, 0),
    };
    // A quarter turn about +y, then 5 m up: the delta turns with the panel.
    let matrix = Mat4::from_translation(Vec3::new(0.0, 5.0, 0.0)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let built = build_meshes(&mesh, matrix, &[style]);
    let (meshes, damage) = built.meshes.into_iter().map(|(_, m, d)| (m, d)).unzip();
    let mut car = Car {
        name: "x".to_owned(),
        meshes,
        damage,
        lamp_points: Vec::new(),
        textures: BTreeMap::new(),
        report: CarReport::default(),
    };
    let mut zones = [0.0; damage::ZONES];
    zones[1] = 0.5;
    car.dent(&zones);
    let moved: Vec<Vec3> = car.meshes[0].vertices.iter().map(|v| Vec3::from(v.position)).collect();
    // Vertex 2: weight 50, local (0, 1, 0) + 50 * (0.002, 0, 0) = (0.1, 1, 0).
    let expect = [
        matrix.transform_point3(Vec3::new(0.1, 1.0, 0.0)),
        matrix.transform_point3(Vec3::new(0.0, 0.0, -0.025)),
        matrix.transform_point3(Vec3::new(1.0, 0.0, 0.0)),
    ];
    for (got, want) in moved.iter().zip(expect) {
        assert!((*got - want).length() < 1e-5, "{got} {want}");
    }
    let alpha: Vec<u8> = car.meshes[0].vertices.iter().map(|v| v.color[3]).collect();
    assert_eq!(alpha, [damage::scrape_byte(0.5), damage::scrape_byte(0.25), 0]);

    // Without a morph target the panel is not deformed.
    mesh.morph_targets.clear();
    assert!(build_meshes(&mesh, matrix, &[style]).meshes[0].2.dents.is_none());
}

#[test]
fn the_glass_gets_an_inner_side_drawn_before_it() {
    let vertex = |position: [f32; 3]| Vertex { position, normal: [0.0, 0.0, 1.0], ..bytemuck::Zeroable::zeroed() };
    let mesh = |glass: bool| {
        let role = if glass { FaceRole::Glass } else { FaceRole::Body };
        let shade = Shade { role, ..Shade::default() };
        let pass = if glass { Pass::Blended } else { Pass::Opaque };
        Mesh {
            layer: Layer::Blended,
            bounds: None,
            cell: None,
            vertices: vec![vertex([0.0; 3]), vertex([1.0, 0.0, 0.0]), vertex([0.0, 1.0, 0.0])],
            indices: vec![0, 1, 2],
            draws: vec![Draw {
                indices: 0..3,
                state: draw_state(None, None, None, pass, Some(shade)),
                lod: Lod::Always,
            }],
            sun_cascades: true,
        }
    };
    let crack = MeshDamage { crack: Some(damage::Crack { window: 0, high: false }), ..MeshDamage::default() };
    let mut car = Car {
        name: "x".to_owned(),
        meshes: vec![mesh(false), mesh(true), mesh(true)],
        damage: vec![MeshDamage::default(), MeshDamage { detach: Some(3), ..MeshDamage::default() }, crack],
        lamp_points: Vec::new(),
        textures: BTreeMap::new(),
        report: CarReport::default(),
    };
    car.add_inner_glass();
    // One inner side, for the pane and not its crack overlay, ahead of the glass, wound and turned the other way, and
    // going with the pane's part.
    assert_eq!(car.meshes.len(), 4);
    assert_eq!(car.meshes[1].indices, [0, 2, 1]);
    assert_eq!(car.meshes[1].vertices[0].normal, [0.0, 0.0, -1.0]);
    assert_eq!(car.damage[1].detach, Some(3));
    assert_eq!(car.meshes[2], mesh(true));
}

#[test]
fn passes_and_lists_follow_class_and_opacity() {
    assert_eq!(pass_for("CarIntGlass", true), Pass::InteriorGlass);
    assert_eq!(pass_for("CarIntGlass", false), Pass::TwoSided);
    assert_eq!(pass_for("CarGlass", true), Pass::Blended);
    assert_eq!(pass_for("CarTextureNoDirt", true), Pass::Blended);
    assert_eq!(pass_for("CarGlass", false), Pass::Opaque);
    assert_eq!(pass_for("CarPlastic", true), Pass::Plastic);
    assert_eq!(pass_for("CarPlastic", false), Pass::Opaque);
    let blended = draw_state(None, None, None, Pass::Blended, None);
    assert!(blended.blend && !blended.depth_write && blended.cull_back);
    assert_eq!(blended.alpha_ref, Some(0));
    let plastic = draw_state(None, None, None, Pass::Plastic, None);
    assert!(plastic.blend && plastic.depth_write && !plastic.cull_back);
    assert!(!draw_state(None, None, None, Pass::InteriorGlass, None).cull_back);
    let two_sided = draw_state(None, None, None, Pass::TwoSided, None);
    assert!(two_sided.depth_write && !two_sided.blend && two_sided.alpha_ref.is_none() && !two_sided.cull_back);
    let opaque = draw_state(None, None, None, Pass::Opaque, None);
    assert!(opaque.depth_write && !opaque.blend && opaque.alpha_ref.is_none());

    // A normal map makes the draw a bump draw; without one there is no surface.
    assert!(opaque.surface.is_none());
    let normal = TextureRef { set: TextureSet::Car, index: 3 };
    let bumped = draw_state(None, None, Some(normal), Pass::Opaque, None);
    let map = bumped.surface.and_then(|surface| surface.normal).expect("a normal map");
    assert_eq!((map.texture, map.uv1, map.doubled, map.scale), (normal, false, false, [1.0; 2]));
    assert!(bumped.surface.is_some_and(|s| s.highlight.is_none() && s.sheen.is_none() && s.layers.is_none()));

    assert_eq!(list_for("CarRim", true), List::Wheels);
    assert_eq!(list_for("CarTire", false), List::Wheels);
    assert_eq!(list_for("CarGlass", true), List::Transparent);
    assert_eq!(list_for("CarGlass", false), List::Opaque);
    assert_eq!(list_for("CarTextureNoDirt", true), List::Opaque);
    assert_eq!(list_for("CarIntGlass", false), List::Transparent);
}

#[test]
fn skip_reasons_follow_name_and_part() {
    let parts = ini::parse("[e_wheel_gravel_lf]\r\nFaceBlock0_Shader = CarTire\r\nFaceBlock0_Material = m\r\n[e_light_lf]\r\nFaceBlock0_Shader = CarLight\r\nFaceBlock0_Material = m\r\nSwitch = true\r\nSwitchBox = light_lf\r\nPredicate = on\r\n[e_light_lf_off]\r\nFaceBlock0_Shader = CarLight\r\nFaceBlock0_Material = m\r\nSwitch = true\r\nSwitchBox = light_lf\r\nPredicate = off\r\n[e_box_off]\r\nFaceBlock0_Shader = CarLight\r\nFaceBlock0_Material = m\r\nSwitch = true\r\nSwitchBox = horn\r\nPredicate = off\r\n[e_sparewheelstrap_snow]\r\nFaceBlock0_Shader = CarTextureNoDirt\r\nFaceBlock0_Material = m\r\n[e_empty]\r\nSwitch = false\r\n[e_body]\r\nFaceBlock0_Shader = CarPaint\r\nFaceBlock0_Material = m\r\n")
        .unwrap();
    assert_eq!(part_for("ghost_external", &parts, SURFACE).unwrap_err(), Skip::Ghost);
    assert_eq!(part_for("texture_dirtmap", &parts, SURFACE).unwrap_err(), Skip::Overlay);
    assert_eq!(part_for("Plane_body", &parts, SURFACE).unwrap_err(), Skip::Plane);
    assert_eq!(part_for("i_bumper_f", &parts, SURFACE).unwrap_err(), Skip::LoaderDrops);
    assert_eq!(part_for("k_windscreen", &parts, SURFACE).unwrap_err(), Skip::LoaderDrops);
    assert_eq!(part_for("pc_e_premove", &parts, SURFACE).unwrap_err(), Skip::LoaderDrops);
    assert_eq!(part_for("i_body", &parts, SURFACE).unwrap_err(), Skip::Interior);
    assert_eq!(part_for("i_drivers", &parts, SURFACE).unwrap_err(), Skip::BakedCrew);
    assert_eq!(interior_part_for("i_drivers", &parts, SURFACE).unwrap_err(), Skip::BakedCrew);
    assert_eq!(part_for("e_missing", &parts, SURFACE).unwrap_err(), Skip::NoSection);
    assert!(part_for("e_light_lf", &parts, SURFACE).is_ok());
    assert!(part_for("e_light_lf_off", &parts, SURFACE).is_ok());
    assert_eq!(part_for("e_box_off", &parts, SURFACE).unwrap_err(), Skip::Switched);
    assert_eq!(part_for("e_wheel_gravel_lf", &parts, SURFACE).unwrap_err(), Skip::SurfaceWheel);
    assert_eq!(part_for("e_sparewheelstrap_snow", &parts, SURFACE).unwrap_err(), Skip::SurfaceWheel);
    assert_eq!(part_for("e_empty", &parts, SURFACE).unwrap_err(), Skip::NoShaderSlots);
    assert!(part_for("e_body", &parts, SURFACE).is_ok());
}

/// The names of the meshes `names` and of their sections once [`share_parts`] gave `set` its part.
fn shared(set: Set, names: &[&str]) -> Vec<String> {
    let zero = sgc::Transform {
        scale: [0.0; 3],
        axis: [0.0; 3],
        angle: 0.0,
        translation: [0.0; 3],
        axis2: [0.0; 3],
        angle2: 0.0,
    };
    let mut model: Vec<sgc::Element> = names
        .iter()
        .map(|name| {
            sgc::Element::Mesh(sgc::Mesh {
                node: sgc::Node { name: (*name).to_owned(), id: 1, parent: -1, transform: zero, world: [[0.0; 4]; 3] },
                damageable: false,
                centre: [0.0; 3],
                half_extent: [0.0; 3],
                stream_flags: 0,
                vertices: Vec::new(),
                uvs: Vec::new(),
                aux: Vec::new(),
                triangles: Vec::new(),
                faces: Vec::new(),
                morph_targets: Vec::new(),
                morph_lists: Vec::new(),
            })
        })
        .collect();
    let mut sections: Vec<Section> =
        names.iter().map(|name| Section { name: (*name).to_owned(), entries: Vec::new() }).collect();
    share_parts(set, &mut model, &mut sections);
    let meshes: Vec<String> = model
        .into_iter()
        .filter_map(|element| match element {
            sgc::Element::Mesh(mesh) => Some(mesh.node.name),
            _ => None,
        })
        .collect();
    assert_eq!(meshes, sections.into_iter().map(|section| section.name).collect::<Vec<_>>());
    meshes
}

#[test]
fn a_set_draws_the_part_a_model_holds_once() {
    let once = ["e_body", "e_body2", "i_internal", "i_internal2", "i_window_f"];
    let interior = ["i_body", "i_body2", "i_internal", "i_internal2", "i_window_f"];
    assert_eq!(shared(Set::Interior, &once), interior);
    let exterior = ["e_body", "e_body2", "e_internal", "e_internal2", "i_window_f"];
    assert_eq!(shared(Set::Exterior, &once), exterior);
    let ghost = ["ghost_external", "ghost_external2", "i_internal", "i_internal2", "i_window_f"];
    assert_eq!(shared(Set::Ghost, &once), ghost);
    // A model with parts of its own, whatever they are called after the prefix.
    let own = ["ghost_body", "e_body", "i_body_tukor", "i_internal", "e_internal_low"];
    for set in [Set::Interior, Set::Exterior, Set::Ghost] {
        assert_eq!(shared(set, &own), own, "{set:?}");
    }
}

#[test]
fn a_personal_camera_looking_out_the_side_is_not_taken() {
    let section = |pos: &str, target: &str| {
        let text = format!("[Cam_internal]\nPos = {pos}\nTarget = {target}\n");
        ini::parse(&text).unwrap().remove(0)
    };
    // The Porsche 911 GT3 RS (2010) RGT pack's: 60 degrees left.
    assert!(!looks_ahead(&section("-0.572096 0.787231 -0.881491", "3.9079 0.826193 -3.50321")));
    // Its own `Cam_internal`, straight ahead; and one a little to the side.
    assert!(looks_ahead(&section("0.35 0.897231 -0.901491", "0.35 0.806193 -3.50321")));
    assert!(looks_ahead(&section("0 0.9 -0.9", "0.5 0.9 -3.5")));
    // Without a place, as it is.
    assert!(looks_ahead(&ini::parse("[Cam_internal]\nFOV = 1\n").unwrap().remove(0)));
}

#[test]
fn a_second_sets_normal_map_moves_with_its_textures() {
    let key = |index| TextureRef { set: TextureSet::Car, index };
    let vertex = |position: [f32; 3]| Vertex { position, normal: [0.0, 0.0, 1.0], ..bytemuck::Zeroable::zeroed() };
    let texture = StageTexture { request: "t".to_owned(), image: None, glow: None };
    let car = |diffuse: u32, normal: u32| Car {
        name: "x".to_owned(),
        meshes: vec![Mesh {
            layer: Layer::Solid,
            bounds: None,
            cell: None,
            vertices: vec![vertex([0.0; 3]), vertex([1.0, 0.0, 0.0]), vertex([0.0, 1.0, 0.0])],
            indices: vec![0, 1, 2],
            draws: vec![Draw {
                indices: 0..3,
                state: draw_state(Some(key(diffuse)), None, Some(key(normal)), Pass::Opaque, None),
                lod: Lod::Always,
            }],
            sun_cascades: true,
        }],
        damage: vec![MeshDamage::default()],
        lamp_points: Vec::new(),
        textures: BTreeMap::from([(key(diffuse), texture.clone()), (key(normal), texture.clone())]),
        report: CarReport::default(),
    };
    let (stage, _) = car(0, 1).into_stage(Selection::default());
    let second = car(0, 1).after_textures_of(&stage);
    let state = &second.meshes[0].draws[0].state;
    assert_eq!(state.textures[0], Some(key(2)));
    assert_eq!(state.surface.and_then(|s| s.normal).map(|n| n.texture), Some(key(3)));
    assert_eq!(second.textures.keys().copied().collect::<Vec<_>>(), [key(2), key(3)]);
}

#[test]
fn a_car_texture_takes_the_glow_mask_beside_it() {
    let dds = |at: u8| rbr_formats::dds::rgba8_file(4, 4, &[at; 64]);
    let install = std::env::temp_dir().join(format!("rerbr-glow-{}", std::process::id()));
    let folder = install.join("Cars").join("x").join("textures");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("lit.dds"), dds(1)).unwrap();
    std::fs::write(folder.join("LIT_GLOW.DDS"), dds(2)).unwrap();
    std::fs::write(folder.join("plain.dds"), dds(3)).unwrap();
    std::fs::write(folder.join("bad.dds"), dds(4)).unwrap();
    std::fs::write(folder.join("bad_glow.dds"), b"not a dds").unwrap();
    let data = Data::new(&install, None);
    let mut textures = files::Textures::new(&data);
    let keys = ["Cars\\x\\textures\\lit.dds", "Cars\\x\\textures\\plain.dds", "Cars\\x\\textures\\bad.dds"]
        .map(|path| textures.key(path));
    let loaded = textures.finish(&mut CarReport::default());
    std::fs::remove_dir_all(&install).unwrap();
    assert_eq!(loaded[&keys[0]].glow.as_deref(), Some(dds(2).as_slice()));
    assert_eq!(loaded[&keys[1]].glow, None);
    assert_eq!(loaded[&keys[2]].glow, None);
}

#[test]
fn a_needle_is_lit_with_its_dials() {
    let install = std::env::temp_dir().join(format!("rerbr-needles-{}", std::process::id()));
    let folder = install.join("Cars").join("x").join("textures");
    std::fs::create_dir_all(&folder).unwrap();
    for (file, at) in [("dial.dds", 1), ("dial_glow.dds", 2), ("plain.dds", 3)] {
        std::fs::write(folder.join(file), rbr_formats::dds::rgba8_file(4, 4, &[at; 64])).unwrap();
    }
    let data = Data::new(&install, None);
    let mesh = |key| Mesh {
        layer: Layer::Solid,
        bounds: None,
        cell: None,
        vertices: Vec::new(),
        indices: Vec::new(),
        draws: vec![Draw {
            indices: 0..0,
            state: draw_state(Some(key), None, None, Pass::Opaque, None),
            lod: Lod::Always,
        }],
        sun_cascades: true,
    };
    let needle = MeshDamage { needle: Some(0), ..MeshDamage::default() };
    let worn = |dials: &str| {
        let mut textures = files::Textures::new(&data);
        let [dial, plain] = [dials, "plain.dds"].map(|file| textures.key(&format!("Cars\\x\\textures\\{file}")));
        let mut groups = [(dial, MeshDamage::default()), (plain, MeshDamage::default()), (plain, needle.clone())]
            .map(|(key, damage)| ((List::Opaque, 0), mesh(key), damage));
        light_needles(&mut groups, &mut textures);
        let keys = groups.map(|(_, mesh, _)| mesh.draws[0].state.textures[0].unwrap());
        assert_eq!(keys[..2], [dial, plain], "only the needle changes");
        let loaded = textures.finish(&mut CarReport::default());
        assert_eq!(loaded[&keys[2]].image, loaded[&plain].image, "it keeps its colour");
        loaded[&keys[2]].glow.clone()
    };
    let (lit, dark) = (worn("dial.dds"), worn("plain.dds"));
    std::fs::remove_dir_all(&install).unwrap();
    assert!(lit.is_some(), "beside a lit dial");
    assert_eq!(dark, None, "in a car whose dials are not");
}

//! Every installed car's made tyres (ours, `car::tyre`): the retail cars of `RBR_DATA` and the RSF cars of `RBR_RSF`
//! loaded with a tarmac, a gravel and a snow tyre fitted. A wheel whose rubber cannot be told from its rim keeps the
//! model's own; the test prints those and holds the share that is made.

use glam::Mat4;
use rbr_formats::data::Data;
use rbr_render::car::{self, tyre};

const RETAIL: [&str; 8] =
    ["ACCENT", "COROLLA", "IMPREZA00", "IMPREZA03", "LANCER_EVO_VII", "PEUGEOT_206", "XSARA", "ZR"];
const KINDS: [tyre::Kind; 3] = [tyre::Kind::TarmacDry, tyre::Kind::GravelDamp, tyre::Kind::Snow];

/// The wheels of `name` given a made tyre, per kind of [`KINDS`], each with the wheel set drawn and why the model's
/// tyres are kept.
fn made(data: &Data, name: &str) -> [(usize, String, Option<String>); 3] {
    KINDS.map(|kind| {
        let fitted = Some(tyre::Fitted { kind, ours: true });
        let car = car::load_fitted(data, name, Mat4::IDENTITY, car::Set::Exterior, false, fitted)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(car.report.missing_textures, Vec::<String>::new(), "{name} {kind:?}");
        assert_eq!(car.report.bad_triangles, 0, "{name} {kind:?}");
        for mesh in &car.meshes {
            assert!(mesh.indices.iter().all(|i| (*i as usize) < mesh.vertices.len()), "{name} {kind:?}");
            for key in mesh.draws.iter().flat_map(|draw| draw.state.textures).flatten() {
                assert!(car.textures.contains_key(&key), "{name} {kind:?}: texture {key:?}");
            }
        }
        // The four are made or kept together, so that a car's tyres match.
        assert_eq!(car.report.tyres_made, if car.report.tyres_kept.is_some() { 0 } else { 4 }, "{name} {kind:?}");
        (car.report.tyres_made, car.report.wheel_class, car.report.tyres_kept)
    })
}

#[test]
fn the_retail_cars_get_four_made_tyres_of_each_class() {
    let Some(data) = Data::from_env() else {
        eprintln!("skipping: RBR_DATA not set");
        return;
    };
    for name in RETAIL {
        let made = made(&data, name);
        eprintln!("{name}: {made:?}");
        for ((count, class, _), kind) in made.iter().zip(KINDS) {
            assert_eq!((*count, class.as_str()), (4, kind.class()), "{name} {kind:?}");
        }
    }
}

#[test]
fn most_rsf_cars_get_made_tyres() {
    let (Some(data), Some(root)) = (Data::from_env(), std::env::var_os("RBR_RSF")) else {
        eprintln!("skipping: RBR_DATA or RBR_RSF not set");
        return;
    };
    let install = rbr_formats::rsf::Install::open(std::path::Path::new(&root)).unwrap();
    // Side by side: a car's three loads draw its tyres' maps each time.
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(8);
    let share = install.cars.len().div_ceil(threads).max(1);
    let (mut cars, mut whole) = (0, [0; 3]);
    std::thread::scope(|scope| {
        let runs: Vec<_> = install
            .cars
            .chunks(share)
            .map(|chunk| {
                let (data, root) = (&data, &install.root);
                scope.spawn(move || {
                    let (mut cars, mut whole, mut kept) = (0, [0; 3], Vec::new());
                    for rsf_car in chunk {
                        let Ok(selected) = rbr_formats::rsf::select(data.clone(), &rsf_car.pack, Some(root)) else {
                            continue;
                        };
                        if selected.model.fallback.is_some() {
                            continue;
                        }
                        cars += 1;
                        for (k, (count, _, why)) in made(&selected.data, selected.folder()).into_iter().enumerate() {
                            whole[k] += usize::from(count == 4);
                            kept.extend(why.map(|why| format!("{}: {why}", selected.folder())));
                        }
                    }
                    (cars, whole, kept)
                })
            })
            .collect();
        for run in runs {
            let (count, made, kept) = run.join().expect("a car's load");
            cars += count;
            whole = std::array::from_fn(|k| whole[k] + made[k]);
            kept.iter().for_each(|line| eprintln!("{line}"));
        }
    });
    eprintln!("{cars} cars; with four made tyres {whole:?} (tarmac, gravel, snow)");
    assert!(cars > 0, "no RSF car with its own model under {}", install.root.display());
    assert!(whole.iter().all(|n| 10 * n >= 8 * cars), "{whole:?} of {cars}");
}

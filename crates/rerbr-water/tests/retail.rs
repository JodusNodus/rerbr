//! The water map on every retail stage (`RBR_DATA`): it builds under damp and wet, its cells in range, the same map
//! twice. Skipped without `RBR_DATA`.

use rbr_formats::{col, mat};
use rerbr_water::{Cell, Setting};

#[test]
fn every_retail_stage_builds_a_map_in_range_and_the_same_twice() {
    let Some(data) = std::env::var_os("RBR_DATA") else {
        eprintln!("RBR_DATA unset: skipped");
        return;
    };
    let maps = std::path::Path::new(&data).join("Maps");
    let mut stages: Vec<_> = std::fs::read_dir(&maps)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "col"))
        .collect();
    stages.sort();
    assert!(stages.len() > 40, "{} stages", stages.len());
    // The stages side by side, a thread each in turn.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let with_road = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(path) = stages.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    with_road.fetch_add(check(path), std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });
    let with_road = with_road.into_inner();
    assert!(with_road > 60, "{with_road} maps with road");
    let path = &stages[stages.len() / 2];
    let col = col::parse(&std::fs::read(path).unwrap()).unwrap();
    let mat = mat::parse(&std::fs::read(path.with_extension("mat")).unwrap()).unwrap();
    let setting = Setting::of_mat_words("worn", "wet").unwrap();
    let line = driveline(path);
    assert_eq!(rerbr_water::build(&col, &mat, &line, setting), rerbr_water::build(&col, &mat, &line, setting));
}

/// The drive line of the stage whose `.col` is at `path`.
fn driveline(path: &std::path::Path) -> Vec<[f32; 3]> {
    let trk = rbr_formats::trk::parse(&std::fs::read(path.with_extension("trk")).unwrap()).unwrap();
    let line = rerbr_water::driveline(&trk);
    assert!(line.len() > 1, "{}: a drive line", path.display());
    line
}

/// Builds the stage at `path` damp and wet and checks the maps; the number of maps with road.
fn check(path: &std::path::Path) -> usize {
    let col = col::parse(&std::fs::read(path).unwrap()).unwrap();
    let mat = mat::parse(&std::fs::read(path.with_extension("mat")).unwrap()).unwrap();
    let mut with_road = 0;
    for wetness in ["damp", "wet"] {
        let field = rerbr_water::build(&col, &mat, &driveline(path), Setting::of_mat_words("normal", wetness).unwrap());
        let road: Vec<Cell> =
            field.tiles().iter().flat_map(|t| t.cells.iter().copied()).filter(|c| c.flags & Cell::ROAD != 0).collect();
        if road.is_empty() {
            continue;
        }
        with_road += 1;
        let standing = road.iter().filter(|c| c.depth_um > 2000).count() as f32 / road.len() as f32;
        assert!(standing < 0.3, "{}: {:.1} % under standing water", path.display(), 100.0 * standing);
        assert!(road.iter().all(|c| c.wetness > 0), "{}: a road cell with no wetness", path.display());
        if wetness == "wet" {
            assert!(road.iter().all(|c| c.wetness == u16::MAX), "{}: rain soaks the road", path.display());
        }
    }
    with_road
}

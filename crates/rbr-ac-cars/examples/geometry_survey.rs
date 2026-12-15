//! `geometry_survey CARS_DIR`: converts the suspension of every car the reader takes and prints, per axle, the kind, the
//! outcome and the fit against AC's own linkage (largest camber and toe difference in degrees and half-track in mm over
//! +-80 mm of travel, the miss at rest in mm).
use rbr_ac_cars::{
    car::AcCar,
    source::{CarData, Prefer},
};
use rbr_ngp_car::geometry::axle_geometry;
use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).expect("CARS_DIR");
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
    names.sort();
    let (mut ok, mut exact, mut approx, mut fail, mut unread) = (0, 0, 0, 0, 0);
    for p in names {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let Ok(car) = CarData::open(&p, Prefer::Archive).and_then(|d| AcCar::read(&name, &d)) else {
            unread += 1;
            continue;
        };
        let mut line = format!("{name:<44}");
        for (rear, axle) in [(false, &car.front), (true, &car.rear)] {
            match axle_geometry(&rbr_ac_cars::spec::to_core(&car), rear, &Default::default()) {
                Ok([l, _]) => {
                    ok += 1;
                    let f = l.fit;
                    if f.camber_deg < 0.05 && f.toe_deg < 0.05 {
                        exact += 1
                    } else {
                        approx += 1
                    }
                    line += &format!(
                        " {:?} cam {:.2} toe {:.2} trk {:.1} steer {:.2} trav {:.1} miss {:.1};",
                        axle.kind,
                        f.camber_deg,
                        f.toe_deg,
                        f.track_mm,
                        f.steer_deg_per_mm,
                        f.travel_mm,
                        f.rest_miss * 1000.0
                    );
                }
                Err(e) => {
                    fail += 1;
                    line += &format!(" {:?} ERR {e};", axle.kind);
                }
            }
        }
        println!("{line}");
    }
    let _ = Path::new("");
    println!("axles: {ok} converted ({exact} fit within 0.05 deg, {approx} approximated), {fail} refused; cars unread: {unread}");
}

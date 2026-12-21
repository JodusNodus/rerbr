//! The engine scorecard's measurements (`harness/engine_scorecard.py`, `data/engine-targets.csv`): `cargo run
//! --release -p rbr-engine --example engine_scorecard -- [CAR_FOLDER ...] [class:GROUP:YEAR ...]`. Prints `key value`
//! lines: `SAMPLE:KEY` for each synthetic sample and each RSF car folder named (needs `RBR_RSF`), `model:KEY` for the
//! model's constants, `class:GROUP:YEAR:restrictor_mm` for each class asked (0 for none). Warm engine, reference air,
//! steady at a fixed speed unless a key says otherwise.

#[path = "../tests/rsf/mod.rs"]
mod rsf;

#[path = "engine_scorecard/bench.rs"]
mod bench;
use bench::measure;
use rbr_engine::{class, engine::RPM, gas::LAMBDA, samples, turbo, Car, Params};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (queries, folders): (Vec<&String>, Vec<&String>) = args.iter().partition(|a| a.starts_with("class:"));
    let mut cars: Vec<(String, Params)> = samples::all().into_iter().map(|(n, p)| (n.to_owned(), p)).collect();
    if !folders.is_empty() {
        let root = std::env::var_os("RBR_RSF").expect("RBR_RSF for RSF cars");
        for f in folders {
            cars.push((f.clone(), rsf::params(Path::new(&root), f).expect("the car")));
        }
    }
    let results: Vec<(String, Vec<(&str, f64)>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = cars.iter().map(|(n, p)| (n, scope.spawn(|| measure(p)))).collect();
        handles.into_iter().map(|(n, h)| (n.clone(), h.join().expect("a measurement"))).collect()
    });
    for (name, rows) in results {
        for (key, value) in rows {
            println!("{name}:{key} {value}");
        }
    }
    println!("model:bearing_loss_80k {}", turbo::losses(80_000.0 / RPM));
    println!("model:lambda {LAMBDA}");
    for q in queries {
        let mut parts = q.splitn(3, ':').skip(1);
        let (Some(group), Some(year)) = (parts.next(), parts.next().and_then(|y| y.parse().ok())) else {
            panic!("{q}: class:GROUP:YEAR");
        };
        let car = Car { folder: String::new(), group: Some(group.to_owned()), year: Some(year) };
        let mm = class::classify(&car, true).restrictor.map_or(0.0, |d| d * 1000.0);
        println!("{q}:restrictor_mm {mm}");
    }
}

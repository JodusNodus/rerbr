//! `cargo run --release --example roadvariants -- ROAD-LOOK.json`: each section's route metres and wear variant, and the
//! share of road length per variant.
use rbr_track_maker::look::Look;
fn main() {
    let look = Look::load(std::path::Path::new(&std::env::args().nth(1).expect("road-look.json"))).unwrap();
    let mut share = [0.; rbr_track_maker::roadwear::VARIANTS];
    for s in &look.sections {
        let v = Look::wear_variant(look.variant(s.from + 1.));
        share[v] += s.to - s.from;
        println!("{:6.0} -> {:6.0}  variant {v}", s.from, s.to);
    }
    let total: f64 = share.iter().sum();
    println!("share {:?}", share.map(|m| (m / total * 100.).round()));
}

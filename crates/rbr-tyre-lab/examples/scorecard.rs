//! The tyre-level numbers of `harness/tyre_scorecard.py`: one probed wheel's steady forces under the tyre model a
//! physics profile runs, printed as `key value` lines.
//!
//! Research tooling (ours, experimental). `--model` is the profile's `rbr_tyre` model name (`ngp`, `brush`): the
//! model is built by `rbr_tyre::model` from the wheel's tables, as the game builds it, and asked at each slip; where it
//! gives `None` (NGP's: `ngp`) NGP's own `patch_forces` answer, as in the game's seam (the brush takes soil with
//! loose-v1). The
//! model's force dynamics settle for `SETTLE` steps at each slip. Flat road, no sinking, no soil force: NGP's side is
//! the pure sweep (`sweep`), not its whole step (`ngp_transient --ramps-only`).
//!
//!   cargo run --release -p rbr-tyre-lab --example scorecard -- --probe P [--step N --wheel K] [--model ngp|brush]
//!       [--speed M/S] [--friction S,K | --friction-scale F] [--water W] [--soil M] [--tread D]
//!       [--tuning KEY=VALUE,...]
//!
//! `--friction S,K` puts a surface's static and kinetic friction in place of the probed one on a hard surface (no
//! soil), for a material no run reaches (NGP's ice, 116); `--friction-scale F` scales the probed static and kinetic
//! friction by F on a hard surface (a damp or wet material's level over the probed dry one). `--water W` gives the
//! model the surface's `WaterFactor` W (the probed friction level kept), and with it the key `stop_mu_x_4k`: the mean
//! braked peak μ_x of a stop from `--speed`, v0² / (2 ∫ v / μ dv) over the peaks at eight speeds (the measure of a wet
//! braking test's mean μ).
//! `--soil M` puts the loose layer's depth M (m) in place of the probed one's (a soil wheel stays on soil).
//! `--tread D` puts the tread remaining D (1 new) in place of the probed wheel's. `--tuning` tunes the brush as
//! `rbr-standalone --tyre-tuning` does (`rbr_tyre::Tuning`).

use rbr_tyre_lab::probe::{interp, parse_probe, patch_at, Params};
use rbr_tyre_lab::steady::Tyre;

#[path = "scorecard/metrics.rs"]
mod metrics;
impl metrics::Wheel for Tyre<'_> {
    fn speed(&mut self, v: f32) {
        self.speed = v;
    }
    fn half(&self, load: f32) -> f32 {
        patch_at(self.cloud, load, self.p.patch_length) / 2.
    }
    fn at_slip(&mut self, fz: f32, a: f32, k: f32) -> (f32, f32) {
        self.at_slip(fz, a, k)
    }
    fn mz(&mut self, fz: f32, a: f32, k: f32) -> f32 {
        self.mz(fz, a, k)
    }
    fn x63_y(&mut self, fz: f32, a: f32) -> f32 {
        self.x63_y(fz, a)
    }
    fn camber_per_fz(&mut self, fz: f32) -> f32 {
        self.camber_per_fz(fz)
    }
}
fn main() {
    let (mut probe, mut step, mut wheel) = (String::new(), None, 0u32);
    let (mut model, mut speed, mut friction, mut water) = (String::from("ngp"), 15.0f32, None, 0.0f32);
    let (mut tread, mut tuning, mut soil_as, mut scale) = (None, rbr_tyre::Tuning::default(), None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{a} needs a value"));
        match a.as_str() {
            "--probe" => probe = value(),
            "--step" => step = Some(value().parse::<u32>().expect("--step N")),
            "--wheel" => wheel = value().parse().expect("--wheel K"),
            "--model" => model = value(),
            "--speed" => speed = value().parse().expect("--speed M/S"),
            "--water" => water = value().parse().expect("--water W"),
            "--soil" => soil_as = Some(value().parse::<f32>().expect("--soil M")),
            "--tread" => tread = Some(value().parse::<f32>().expect("--tread D")),
            "--tuning" => tuning = rbr_tyre::Tuning::parse(&value()).unwrap_or_else(|e| panic!("{e}")),
            "--friction-scale" => scale = Some(value().parse::<f32>().expect("--friction-scale F")),
            "--friction" => {
                let v = value();
                let (s, k) = v.split_once(',').expect("--friction STATIC,KINETIC");
                friction = Some((s.parse::<f32>().expect("static"), k.parse::<f32>().expect("kinetic")));
            }
            _ => panic!("unknown arg {a}"),
        }
    }
    assert!(!probe.is_empty(), "--probe PATH required");
    let text = std::fs::read_to_string(&probe).unwrap_or_else(|e| panic!("{probe}: {e}"));
    let (dumps, cloud) = parse_probe(&text);
    let usable = |d: &&Params| d.load_axis.len() == 8 && d.crn_my.len() == 8 && d.static_friction > 0.0;
    let mut p = match step {
        Some(s) => dumps.iter().filter(usable).find(|d| d.step == s && d.wheel == wheel),
        None => dumps.iter().filter(usable).find(|d| d.wheel == wheel && d.speed > 5.0 && d.patch_length > 0.0),
    }
    .unwrap_or_else(|| panic!("{probe}: no usable dump for wheel {wheel} at step {step:?}"))
    .clone();
    if let Some(d) = tread {
        p.wear_op = 1.0 - d;
    }
    // The soil thickness under the wheel: the surface line's sixth field.
    let soil = text
        .split("# step")
        .filter(|block| block.split_whitespace().next().and_then(|s| s.parse::<u32>().ok()) == Some(p.step))
        .flat_map(|block| block.split("wheel:").skip(1))
        .find(|w| w.split_whitespace().next().and_then(|s| s.parse::<u32>().ok()) == Some(p.wheel))
        .and_then(|w| w.lines().find_map(|l| l.trim().strip_prefix("surface:")))
        .and_then(|s| s.split_whitespace().nth(5)?.parse::<f32>().ok())
        .unwrap_or(0.0);
    let soil = if let Some((s, k)) = friction {
        (p.static_friction, p.kinetic_friction) = (s, k);
        0.0
    } else if let Some(f) = scale {
        (p.static_friction, p.kinetic_friction) = (p.static_friction * f, p.kinetic_friction * f);
        0.0
    } else {
        soil_as.unwrap_or(soil)
    };
    let w = rbr_tyre_lab::probe::wheel(&p);
    let built = rbr_tyre::model(&model, std::slice::from_ref(&w), &tuning).unwrap_or_else(|e| panic!("{e}"));
    let t = Tyre { p: &p, cloud: &cloud, soil, model: built, speed, water, camber: 0.0 };
    println!(
        "# step {} wheel {} model {model} speed {speed} static {:.4} kinetic {:.4} soil {soil:.4} water {water} temp_grip {:.4}",
        t.p.step, t.p.wheel, t.p.static_friction, t.p.kinetic_friction, t.p.temperature_grip
    );

    // Inflation pressure: +0.5 bar on the probed pressure (NGP's stiffness factor at it; the patch length stays the
    // probe's), the change in per cent.
    let mut q = p.clone();
    q.stiffness_factor = interp(&p.press_axis, &p.stf_val, p.air_pressure + 50000.0);
    let model_q = rbr_tyre::model(&model, std::slice::from_ref(&w), &tuning).unwrap_or_else(|e| panic!("{e}"));
    let tq = Tyre { p: &q, cloud: &cloud, soil, model: model_q, speed, water, camber: 0.0 };
    metrics::measure(t, tq, speed, water);
}

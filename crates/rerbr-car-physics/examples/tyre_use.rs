//! Per-wheel utilisation on a real road material through the handling probe's pad manoeuvres.
//!
//!   tyre_use [--summary] CAR.json|PACK_DIR FAMILY TYRE TAG KIND,KMH,AMP[,EXTRA] [SETUP]
//!
//! FAMILY selects the car variant, independently of the tyre and ground. SETUP is a named
//! setup in the spec. CSV on stdout. Force signs are the wheel's, positive forward and left.
//! `--summary` gives one row for the strongest half second of cornering. For repeated runs,
//! set RBR_ENGINE_CACHE to a folder to reuse engine calibrations. `data/tyre-utilisation.csv` keeps it for the 2021 i20
//! Coupe WRC on ten tyres and 34 materials, a steering ramp at 60 km/h.
#[path = "common/probe.rs"]
mod probe;
use probe::{Drive, STRIDE};
use rerbr_tyre_model::{catalogue::by_name, rig::capacity, wheel::Tyre};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    let summary = args.next_if(|s| s == "--summary").is_some();
    let a: Vec<_> = args.collect();
    if !(5..=6).contains(&a.len()) {
        return Err("tyre_use [--summary] CAR.json|PACK_DIR FAMILY TYRE TAG KIND,KMH,AMP[,EXTRA] [SETUP]".into());
    }
    let spec = probe::read(&a[0])?;
    let ty = by_name(&a[2]).ok_or_else(|| format!("unknown tyre {}", a[2]))?;
    let tag = a[3].parse().map_err(|_| "expected a material number")?;
    if tag != 0 && rbr_formats::world::material(tag) == rbr_formats::world::material(0) {
        return Err(format!("unknown material {tag}"));
    }

    let drive = probe::run(&spec, &a[1], a.get(5).cloned(), ty, tag, a[4].parse()?)?;
    if summary {
        let c = probe::corner(&drive)?;
        let name = &ty.name;
        println!("tyre,material,time_s,kmh,lateral_g,beta_deg,steer,force_per_load,peak_per_load,fl_pct,fr_pct,rl_pct,rr_pct,front_pct,rear_pct,all_pct");

        print!(
            "{name},{tag},{:.3},{:.3},{:.5},{:.3},{:.4},{:.5},{:.5}",
            c.time, c.kmh, c.lateral_g, c.beta, c.steer, c.force_per_load, c.peak_per_load
        );
        for use_pct in c.usage {
            print!(",{}", use_pct.map(|v| format!("{v:.2}")).unwrap_or_default());
        }
        println!();
        return Ok(());
    }
    let Drive { logs, trace, steps } = drive;
    println!("time_s,kmh,lateral_g,beta_deg,steer,throttle,brake,wheel,load_n,camber_deg,slip_deg,kappa,slide,fx_n,fy_n,force_n,peak_n,use_pct,pressure_kpa,tread_c,worn");
    for i in steps {
        let s = &trace.all[i];
        let time = trace.t_run(i - trace.start);
        for (log, wheel) in logs.iter().zip(["FL", "FR", "RL", "RR"]) {
            print!(
                "{time:.3},{:.3},{:.5},{:.3},{:.4},{:.4},{:.4},{wheel},",
                s.v * 3.6,
                s.g,
                s.beta,
                s.steer,
                s.thr,
                s.brk
            );
            match &log.samples[i / STRIDE] {
                Some(contact) => report(contact),
                None => println!("0,,,,,,,,,,,,"),
            }
        }
    }
    Ok(())
}

fn report((tyre, x, f): &probe::spy::Contact) {
    let camber = x.camber_sin.asin().to_degrees();
    let angle = x.v_left.atan2(x.v_forward).to_degrees();
    let spin = x.spin * tyre.rolling_radius(x.radius);
    let kappa = (x.v_forward > 0.0).then(|| spin / x.v_forward - 1.0);
    let force = f.forward.hypot(f.left);
    let peak = capacity(tyre, x, f);
    let tread = tyre.tread_report();
    let number = |x: Option<f32>| x.map_or_else(String::new, |v| format!("{v:.5}"));
    println!(
        "{:.2},{camber:.3},{angle:.3},{},{:.4},{:.2},{:.2},{force:.2},{},{},{},{},{}",
        x.load,
        number(kappa),
        f.slide,
        f.forward,
        f.left,
        number(peak),
        number(peak.map(|p| 100.0 * force / p)),
        number(tyre.pressure().map(|p| (p * 0.001) as f32)),
        number(tread.as_ref().map(|t| t.tread as f32)),
        number(tread.map(|t| t.worn as f32))
    );
}

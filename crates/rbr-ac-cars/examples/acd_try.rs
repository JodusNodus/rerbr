//! `acd_try CAR_DIR NAME...`: tries each NAME (and its lower-case form) as the folder name a `data.acd` was packed
//! under, and says which turns `car.ini` into text.
use rbr_ac_cars::acd;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, names) = args.split_first().ok_or("usage: acd_try CAR_DIR NAME...")?;
    let bytes = std::fs::read(std::path::Path::new(dir).join("data.acd")).map_err(|e| e.to_string())?;
    for name in names {
        for n in [name.clone(), name.to_lowercase()] {
            let ok = acd::key_from_name(&n).and_then(|k| acd::decrypt(&bytes, &k)).map(|f| {
                f.iter().any(|(n, b)| n.eq_ignore_ascii_case("car.ini") && b.windows(8).any(|w| w == b"[HEADER]"))
            });
            println!("{n}: {ok:?}");
        }
    }
    Ok(())
}

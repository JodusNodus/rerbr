//! `edgehue DIFFUSE_DIR [edged]`: the worn road's long texture (Chevron's tune, stored 2x) encoded as the build does, against
//! its pixels before the DXT encode: mean |B/L - median| over the opaque texels (hue deviation) and mean |light error|, in
//! 8-bit levels, over the opaque texels and over the texels of the DXT blocks that hold transparent ones.
use rbr_track_maker::road::{texture_long_pixels, Tune, LONG, SIDE, STORE};
fn light(t: &[u8]) -> f64 {
    0.299 * f64::from(t[0]) + 0.587 * f64::from(t[1]) + 0.114 * f64::from(t[2])
}
fn ratio(t: &[u8]) -> f64 {
    f64::from(t[2]) / (light(t) + 1.)
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let edged = a.get(2).is_none_or(|v| v != "plain");
    let tune =
        Tune { tracks: 0.9, leaves: 0.35, grain: 0.6, contrast: 0.35, wear: 1., variant: 0, store: f64::from(STORE) };
    let target = [0.33f32, 0.33, 0.34].map(|c| c * STORE);
    let raw = texture_long_pixels(std::path::Path::new(&a[1]), target, 0.1, edged, &tune).unwrap();
    let dds = rbr_btb_writer::textures::encode_fine(true, SIDE, SIDE * LONG, raw.clone());
    let (w, h, back) = rbr_btb_writer::textures::decode(&dds).unwrap();
    let (w, h) = (w as usize, h as usize);
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let report = |name: &str, pick: &dyn Fn(usize) -> bool| {
        let idx: Vec<usize> = (0..w * h).filter(|i| pick(*i)).collect();
        let m = median(idx.iter().map(|&i| ratio(&raw[i * 4..])).collect());
        let hue_raw = idx.iter().map(|&i| (ratio(&raw[i * 4..]) - m).abs()).sum::<f64>() / idx.len() as f64;
        let hue_enc = idx.iter().map(|&i| (ratio(&back[i * 4..]) - m).abs()).sum::<f64>() / idx.len() as f64;
        let err =
            idx.iter().map(|&i| (light(&back[i * 4..]) - light(&raw[i * 4..])).abs()).sum::<f64>() / idx.len() as f64;
        println!(
            "{name}: {} texels, hue dev raw {hue_raw:.4} encoded {hue_enc:.4}, mean light error {err:.2}",
            idx.len()
        );
    };
    let opaque = |i: usize| raw[i * 4 + 3] >= 250;
    let mixed = |i: usize| {
        let (bx, by) = ((i % w) / 4 * 4, (i / w) / 4 * 4);
        (0..16).any(|k| raw[((by + k / 4) * w + bx + k % 4) * 4 + 3] < 250)
    };
    report("opaque texels", &opaque);
    report("opaque texels in blocks with transparent ones", &|i| opaque(i) && mixed(i));
    report("opaque texels in all-opaque blocks", &|i| opaque(i) && !mixed(i));
}

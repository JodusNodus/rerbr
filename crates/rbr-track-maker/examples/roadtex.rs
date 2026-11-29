//! `cargo run --release --example roadtex -- DIFFUSE_DIR OUT.png [litter] [wear]`: the road's long texture (the road look
//! of Chevron's own values) as a PNG, to look at the wear without building a piece.
use rbr_track_maker::road::{texture_long_tuned, Tune};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let litter: f32 = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.1);
    let wear: f64 = a.get(4).and_then(|v| v.parse().ok()).unwrap_or(1.);
    let tune = Tune { tracks: 0.9, leaves: 0.35, grain: 0.75, contrast: 0.8, wear, variant: std::env::var("VARIANT").ok().and_then(|v| v.parse().ok()).unwrap_or(0) };
    let dds = texture_long_tuned(std::path::Path::new(&a[1]), [0.33, 0.33, 0.34], litter, false, &tune).unwrap();
    let (w, h, rgba) = rbr_btb_writer::textures::decode(&dds).unwrap();
    let rows = (h / 4) as usize; // the first two widths
    let file = std::fs::File::create(&a[2]).unwrap();
    let mut enc = png::Encoder::new(file, w, rows as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba[..rows * w as usize * 4]).unwrap();
    let luma: f64 = rgba.chunks_exact(4).map(|t| 0.2126 * f64::from(t[0]) + 0.7152 * f64::from(t[1]) + 0.0722 * f64::from(t[2])).sum::<f64>() / (rgba.len() / 4) as f64 / 255.;
    println!("mean luma {luma:.4}");
}

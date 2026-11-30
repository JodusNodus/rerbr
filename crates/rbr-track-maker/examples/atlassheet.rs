//! Writes the GPU grass atlas as a PNG over a mid-grey ground for a look: `atlassheet OUT.png`.
fn main() {
    let out = std::env::args().nth(1).expect("atlassheet OUT.png");
    let (w, h) = rbr_track_maker::meadow::atlas_size();
    let rgba = rbr_track_maker::meadow::atlas_rgba();
    // Over a dark ground, as the renderer draws it (the colours are albedo, lit up by the sun).
    let mut rgb = Vec::with_capacity(w * h * 3);
    for p in rgba.chunks_exact(4) {
        let a = f32::from(p[3]) / 255.;
        for &v in &p[..3] {
            rgb.push((f32::from(v) * a * 2.2 + 40. * (1. - a)).min(255.) as u8);
        }
    }
    let file = std::fs::File::create(out).unwrap();
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
}

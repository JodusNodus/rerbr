//! `cargo run --release --example roadtex -- DIFFUSE_DIR OUT.png [litter] [wear]`: the road's long texture (the road look
//! of Chevron's own values) as a PNG, to look at the wear without building a piece (VARIANT the wear variant, CROWN the
//! grass crown's share, FULL the whole texture rather than its first two widths, PLAIN without the repairs).
use rbr_track_maker::road::{texture_long_tuned, Tune};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let litter: f32 = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.1);
    let wear: f64 = a.get(4).and_then(|v| v.parse().ok()).unwrap_or(1.);
    let tune = Tune {
        tracks: 0.9,
        leaves: 0.35,
        grain: 0.6,
        contrast: 0.35,
        wear,
        variant: std::env::var("VARIANT").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
        store: 1.,
        crown: std::env::var("CROWN").ok().and_then(|v| v.parse().ok()).unwrap_or(0.),
        repairs: std::env::var("PLAIN").is_err(),
    };
    let dds = texture_long_tuned(
        std::path::Path::new(&a[1]),
        std::env::var("TARGET").ok().map_or([0.33, 0.33, 0.34], |t| {
            let v: Vec<f32> = t.split(',').filter_map(|n| n.parse().ok()).collect();
            [v[0], v[1], v[2]]
        }),
        litter,
        false,
        &tune,
    )
    .unwrap();
    let (w, h, rgba) = rbr_image::decode(&dds).unwrap();
    // The first two widths, or with FULL set all of it.
    let rows = if std::env::var("FULL").is_ok() { h } else { h / 4 } as usize;
    let file = std::fs::File::create(&a[2]).unwrap();
    let mut enc = png::Encoder::new(file, w, rows as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba[..rows * w as usize * 4]).unwrap();
    let luma: f64 = rgba
        .chunks_exact(4)
        .map(|t| 0.2126 * f64::from(t[0]) + 0.7152 * f64::from(t[1]) + 0.0722 * f64::from(t[2]))
        .sum::<f64>()
        / (rgba.len() / 4) as f64
        / 255.;
    println!("mean luma {luma:.4}");
    // Hue noise: the centre of the road is one hue before the DXT, so the spread of R/L and B/L is the encoder's.
    let (mut sr, mut sb, mut n, mut mr, mut mb) = (0f64, 0f64, 0f64, 0f64, 0f64);
    let hue: Vec<(f64, f64)> = rgba
        .chunks_exact(4)
        .enumerate()
        .filter(|(i, _)| {
            let x = i % w as usize;
            x > w as usize / 5 && x < w as usize * 4 / 5
        })
        .map(|(_, t)| {
            let l = 0.2126 * f64::from(t[0]) + 0.7152 * f64::from(t[1]) + 0.0722 * f64::from(t[2]) + 1.;
            (f64::from(t[0]) / l, f64::from(t[2]) / l)
        })
        .collect();
    for (r, b) in &hue {
        mr += r;
        mb += b;
        n += 1.;
    }
    let (mr, mb) = (mr / n, mb / n);
    for (r, b) in &hue {
        sr += (r - mr).powi(2);
        sb += (b - mb).powi(2);
    }
    println!("hue spread R/L {:.4} B/L {:.4} (mean {mr:.3} {mb:.3})", (sr / n).sqrt(), (sb / n).sqrt());
}

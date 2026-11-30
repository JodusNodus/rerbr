//! `crownsheet IN.png OUT.png [SEED]`: a baked broadleaf atlas (the tree cache's PNG) through the crown looks
//! (`finer`, `shade`, `clumped`), before above and after below, on a sky grey, for a quick look at the cards.
use rbr_track_maker::crown;

fn leafy(t: &[u8]) -> bool {
    let (max, min) = (t[0].max(t[1]).max(t[2]), t[0].min(t[1]).min(t[2]));
    t[1] >= t[0] || f32::from(max - min) > 0.4 * f32::from(max)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&a[1]).unwrap()));
    let mut reader = dec.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let (w, h) = (info.width as usize, info.height as usize);
    let mut before = buf[..w * h * 4].to_vec();
    crown::finer(&mut before, w, 2);
    crown::shade(&mut before, w, 1.15, 0.8, 0.35);
    let mut after = before.clone();
    crown::clumped(&mut after, w, seed, &leafy);
    let mut out = vec![0u8; w * h * 2 * 4];
    for (k, img) in [&before, &after].into_iter().enumerate() {
        for (i, t) in img.chunks_exact(4).enumerate() {
            let al = f32::from(t[3]) / 255.;
            for c in 0..3 {
                let sky = [150., 160., 175.][c];
                out[(k * w * h + i) * 4 + c] = (f32::from(t[c]) * al * 1.6 + sky * (1. - al)).min(255.) as u8;
            }
            out[(k * w * h + i) * 4 + 3] = 255;
        }
    }
    let mut enc = png::Encoder::new(std::fs::File::create(&a[2]).unwrap(), w as u32, (2 * h) as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&out).unwrap();
}

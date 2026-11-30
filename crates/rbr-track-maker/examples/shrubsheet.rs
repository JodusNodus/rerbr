//! `shrubsheet MANIFEST TREE_MODELS CACHE OUT_DIR`: bakes the manifest's shrubs and writes each model's card atlas as a PNG.
use rbr_track_maker::treeset::{Models, TreeSet};
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (manifest, assets, cache, out) = (Path::new(&a[1]), Path::new(&a[2]), Path::new(&a[3]), Path::new(&a[4]));
    let ts = TreeSet::load(manifest, assets).unwrap();
    let models = Models::load(assets, cache, None, Some(ts), true, true, &|m| eprintln!("{m}")).unwrap();
    std::fs::create_dir_all(out).unwrap();
    for (name, (w, h, rgba)) in models.shrub_atlases() {
        let file = out.join(format!("{}.png", name.replace(['/', '#', ':'], "_")));
        let mut enc = png::Encoder::new(std::fs::File::create(&file).unwrap(), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        println!("{}", file.display());
    }
}

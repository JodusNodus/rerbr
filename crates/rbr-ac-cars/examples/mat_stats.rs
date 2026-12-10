//! Per material of a car KN5: mean RGBA of its diffuse, detail and maps textures (`mat_stats CAR_KN5 [MATERIAL_SUBSTRING]`).
use rbr_ac_tracks::assetto::kn5;
fn mean(bytes: &[u8]) -> String {
    match rbr_image::decode(bytes) {
        Some((w, h, rgba)) => {
            let mut s = [0u64; 4];
            rgba.chunks_exact(4).for_each(|p| (0..4).for_each(|k| s[k] += u64::from(p[k])));
            let n = (w * h) as u64;
            format!("{w}x{h} {:3} {:3} {:3} a{:3}", s[0] / n, s[1] / n, s[2] / n, s[3] / n)
        }
        None => "undecodable".into(),
    }
}
fn main() {
    let path = std::env::args().nth(1).expect("kn5 path");
    let filter = std::env::args().nth(2).unwrap_or_default().to_lowercase();
    let m = kn5::read(std::path::Path::new(&path), true, true, &kn5::IDENTITY).unwrap();
    for (i, mat) in m.materials.iter().enumerate() {
        if !mat.name.to_lowercase().contains(&filter) {
            continue;
        }
        println!("M{i} {} [{}] det {:?}", mat.name, mat.shader, mat.properties.get("detailUVMultiplier"));
        for (slot, t) in &mat.textures {
            if matches!(slot.as_str(), "txDiffuse" | "txDetail" | "txMaps" | "txMask" | "txNormalDetail") {
                println!("    {slot:10} {t:28} {}", m.textures.get(t).map_or("missing".into(), |b| mean(b)));
            }
        }
    }
}

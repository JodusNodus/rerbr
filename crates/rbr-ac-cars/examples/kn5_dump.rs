//! Lists a car KN5's meshes (name, material, lod range, bounds): `kn5_dump CAR_KN5`.
use rbr_ac_tracks::assetto::kn5;
fn main() {
    let path = std::env::args().nth(1).expect("kn5 path");
    let m = kn5::read(std::path::Path::new(&path), true, false, &kn5::IDENTITY).unwrap();
    for (i, mat) in m.materials.iter().enumerate() {
        println!(
            "M{i} {} [{}] blend {} at {} {:?} {:?}",
            mat.name, mat.shader, mat.blend, mat.alpha_test, mat.textures, mat.properties
        );
    }
    for me in &m.meshes {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for v in &me.vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(v.position[k]);
                hi[k] = hi[k].max(v.position[k]);
            }
        }
        println!(
            "{:30} mat {:3} lod {}..{} tri {:6} helper {} act {} vis {} rend {} x {:.2}..{:.2} y {:.2}..{:.2} z {:.2}..{:.2}",
            me.name, me.material, me.lod_in, me.lod_out, me.triangle_count, me.helper as u8, me.active as u8, me.visible as u8, me.renderable as u8, lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]
        );
    }
}

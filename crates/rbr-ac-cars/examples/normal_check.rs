//! Per mesh: the share of triangles whose vertex normals disagree with the face normal (`normal_check CAR_KN5`).
use rbr_ac_tracks::assetto::kn5;
fn main() {
    let path = std::env::args().nth(1).expect("kn5 path");
    let m = kn5::read(std::path::Path::new(&path), true, false, &kn5::IDENTITY).unwrap();
    let (mut bad_all, mut all) = (0usize, 0usize);
    for me in &m.meshes {
        let mut bad = 0usize;
        let mut sample = [0f32; 3];
        for t in &me.triangles {
            let v = t.map(|i| me.vertices[i as usize]);
            let e1: Vec<f32> = (0..3).map(|k| v[1].position[k] - v[0].position[k]).collect();
            let e2: Vec<f32> = (0..3).map(|k| v[2].position[k] - v[0].position[k]).collect();
            let f = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let n: [f32; 3] = std::array::from_fn(|k| v[0].normal[k] + v[1].normal[k] + v[2].normal[k]);
            sample = v[0].normal;
            if (0..3).map(|k| f[k] * n[k]).sum::<f32>().abs()
                < 0.2
                    * ((0..3).map(|k| f[k] * f[k]).sum::<f32>().sqrt())
                    * ((0..3).map(|k| n[k] * n[k]).sum::<f32>().sqrt())
            {
                bad += 1;
            }
        }
        if me.triangles.len() > 2000 {
            println!(
                "{:30} tri {:6} off {:5.1}% n0 {:?}",
                me.name,
                me.triangles.len(),
                100.0 * bad as f32 / me.triangles.len() as f32,
                sample
            );
        }
        bad_all += bad;
        all += me.triangles.len();
    }
    println!("total off {:.1}%", 100.0 * bad_all as f32 / all as f32);
}

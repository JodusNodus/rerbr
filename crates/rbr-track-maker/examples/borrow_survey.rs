//! Survey of a KN5: per material (texture sizes, triangles, mesh names, world area, UV area, texel density).
//! Reads the player's install in place; writes only a TSV to stdout. `cargo run --release --example borrow_survey -- FILE.kn5`.
use rbr_ac_tracks::assetto::kn5;
use std::collections::BTreeMap;

fn size(b: &[u8]) -> (u32, u32) {
    if b.len() > 24 && &b[..4] == b"\x89PNG" {
        let r = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap());
        (r(16), r(20))
    } else if b.len() > 20 && &b[..4] == b"DDS " {
        let r = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        (r(16), r(12))
    } else {
        (0, 0)
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("kn5");
    let m = kn5::read(std::path::Path::new(&path), true, true, &kn5::IDENTITY).expect("read");
    #[derive(Default)]
    struct Agg {
        tris: usize,
        meshes: usize,
        area: f64,
        uv: f64,
        names: Vec<String>,
    }
    let mut agg: BTreeMap<usize, Agg> = BTreeMap::new();
    for me in &m.meshes {
        let a = agg.entry(me.material).or_default();
        a.meshes += 1;
        a.tris += me.triangles.len();
        if a.names.len() < 3 && !a.names.contains(&me.name) {
            a.names.push(me.name.clone());
        }
        for t in &me.triangles {
            let v = |i: u32| me.vertices[i as usize];
            let (p0, p1, p2) = (v(t[0]), v(t[1]), v(t[2]));
            let e1 = [0, 1, 2].map(|k| p1.position[k] - p0.position[k]);
            let e2 = [0, 1, 2].map(|k| p2.position[k] - p0.position[k]);
            let c = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            a.area += 0.5 * ((c[0] * c[0] + c[1] * c[1] + c[2] * c[2]) as f64).sqrt();
            let u1 = [p1.uv[0] - p0.uv[0], p1.uv[1] - p0.uv[1]];
            let u2 = [p2.uv[0] - p0.uv[0], p2.uv[1] - p0.uv[1]];
            a.uv += 0.5 * ((u1[0] * u2[1] - u1[1] * u2[0]) as f64).abs();
        }
    }
    println!(
        "material\tshader\ttris\tmeshes\tarea_m2\tuv_area\tmain_tex\ttex_wxh\ttexel_per_m\tother_textures\tmesh_names"
    );
    let mut rows: Vec<_> = agg.into_iter().collect();
    rows.sort_by_key(|(_, a)| std::cmp::Reverse(a.tris));
    for (i, a) in rows {
        let mat = &m.materials[i];
        let main = mat.textures.get("txDiffuse").cloned().unwrap_or_default();
        let (w, h) = m.textures.get(&main).map(|b| size(b)).unwrap_or((0, 0));
        let density = if a.area > 0.0 { ((w as f64 * h as f64 * a.uv) / a.area).sqrt() } else { 0.0 };
        let others: Vec<String> = mat
            .textures
            .iter()
            .filter(|(k, _)| k.as_str() != "txDiffuse")
            .map(|(k, v)| {
                let (w, h) = m.textures.get(v).map(|b| size(b)).unwrap_or((0, 0));
                format!("{k}={v}:{w}x{h}")
            })
            .collect();
        println!(
            "{}\t{}\t{}\t{}\t{:.0}\t{:.3}\t{}\t{}x{}\t{:.1}\t{}\t{}",
            mat.name,
            mat.shader,
            a.tris,
            a.meshes,
            a.area,
            a.uv,
            main,
            w,
            h,
            density,
            others.join(","),
            a.names.join("|")
        );
    }
}

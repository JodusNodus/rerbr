//! Cross-sections of the LiDAR's ground returns at the stations of a prepared stage's driveline (`RBR_PROBE_XSECTION` of
//! `rbr-ac-tracks probe`): `lidar_xsection LINE.csv ORIGIN_E ORIGIN_N LIDAR_DIR OUT.csv`. The paved strip's edges are the
//! build's own (`paved::along`); each row is `s,right,left` then the median height of the returns within 1.5 m along in
//! 0.25 m bins from 8 m right to 8 m left of the line (blank where fewer than two returns). A scratch tool of the
//! notes' "cross-section against the LiDAR" check.
use rbr_btb_writer::road::Line;
use rbr_track_maker::{lidar, paved};

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let origin = [a[2].parse::<f64>().map_err(|e| e.to_string())?, a[3].parse::<f64>().map_err(|e| e.to_string())?];
    let text = std::fs::read_to_string(&a[1]).map_err(|e| e.to_string())?;
    let points: Vec<[f64; 3]> = text
        .lines()
        .filter_map(|l| {
            let v: Vec<f64> = l.split(',').filter_map(|v| v.parse().ok()).collect();
            (v.len() >= 2).then(|| [v[0] + origin[0], v[1] + origin[1], 0.])
        })
        .collect();
    let line = Line::new(points.clone(), vec![5.; points.len()]);
    let mut tiles: Vec<_> = std::fs::read_dir(&a[4])
        .map_err(|e| e.to_string())?
        .filter_map(|f| f.ok().map(|f| f.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "laz" || e == "las"))
        .collect();
    tiles.sort();
    let cloud = paved::Cloud::load(&tiles, &line, 12.)?;
    let strips = paved::along(&cloud, &line);
    // Stations every 20 m with a strip, binned in 16 m cells so each return meets only the few near it.
    let stations: Vec<_> = strips.iter().filter(|s| (s.s / 20.).fract().abs() < 1e-9).collect();
    let frames: Vec<([f64; 2], [f64; 2], [f64; 2])> = stations
        .iter()
        .map(|st| {
            let (p, t) = line.sample(st.s);
            let l = t[0].hypot(t[1]).max(1e-9);
            ([p[0], p[1]], [t[0] / l, t[1] / l], [-t[1] / l, t[0] / l])
        })
        .collect();
    let cell = |v: f64| (v / 16.).floor() as i64;
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (k, f) in frames.iter().enumerate() {
        grid.entry((cell(f.0[0]), cell(f.0[1]))).or_default().push(k);
    }
    let mut bins: Vec<Vec<Vec<f64>>> = vec![vec![Vec::new(); 64]; stations.len()];
    for q in cloud.each() {
        for cx in cell(q[0]) - 1..=cell(q[0]) + 1 {
            for cy in cell(q[1]) - 1..=cell(q[1]) + 1 {
                for &k in grid.get(&(cx, cy)).into_iter().flatten() {
                    let (p, d, n) = frames[k];
                    let (rx, ry) = (q[0] - p[0], q[1] - p[1]);
                    let (along, across) = (rx * d[0] + ry * d[1], rx * n[0] + ry * n[1]);
                    if along.abs() <= 1.5 && across.abs() < 8. {
                        bins[k][((across + 8.) / 0.25).floor() as usize].push(q[3]);
                    }
                }
            }
        }
    }
    let mut out = String::new();
    let _ = lidar::GROUND;
    for (st, bins) in stations.iter().zip(bins) {
        let (r, l) = st.edges.map_or((f64::NAN, f64::NAN), |e| e);
        out += &format!("{:.1},{r:.3},{l:.3}", st.s);
        for mut b in bins {
            b.sort_by(f64::total_cmp);
            if b.len() >= 2 {
                out += &format!(",{:.4}", b[b.len() / 2]);
            } else {
                out += ",";
            }
        }
        out += "\n";
    }
    std::fs::write(&a[5], out).map_err(|e| e.to_string())
}

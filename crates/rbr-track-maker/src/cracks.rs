//! Drawn fillers for the ground's T-junction cracks. A split cell's edge middle (a half-metre point) can be settled onto the
//! road band or dropped under it while the neighbouring whole cell's edge stays straight between its corners, so the two
//! faces meet in plan but not in height: seen from the low side at a grazing angle the gap shows the sky as a thin white
//! sliver beside the road. The fillers are vertical triangles (the edge's two corners and the middle) in both windings,
//! drawn only: the collision keeps the ground as it was.
use rbr_btb_writer::geometry::Triangle;
use std::collections::HashMap;

/// Shortest edge (m) looked at, and the least height gap (m) that is filled.
const MIN_EDGE: f64 = 0.9;
const MIN_GAP: f64 = 0.004;

type Key = [i64; 2];
type Corner = ([f64; 3], [f32; 2], [f32; 3]);

fn key(p: &[f64; 3]) -> Key {
    [p[0], p[1]].map(|v| (v * 1000.).round() as i64)
}

/// Vertical triangles closing the T-junction gaps of `ground`: for each edge belonging to one face only whose plan middle is
/// a corner of another face at another height.
pub fn fill(ground: &[Triangle]) -> Vec<Triangle> {
    let mut corners: HashMap<Key, Corner> = HashMap::new();
    let mut edges: HashMap<(Key, Key), (usize, [Corner; 2])> = HashMap::new();
    for t in ground {
        let c: [Corner; 3] = std::array::from_fn(|i| (t.pos[i], t.uv[i], t.normal[i]));
        for (i, v) in c.iter().enumerate() {
            corners.entry(key(&v.0)).or_insert(*v);
            let w = c[(i + 1) % 3];
            let (a, b) = (key(&v.0), key(&w.0));
            let (k, ends) = if a <= b { ((a, b), [*v, w]) } else { ((b, a), [w, *v]) };
            edges.entry(k).or_insert((0, ends)).0 += 1;
        }
    }
    let mut out = Vec::new();
    for ((ka, kb), (count, [a, b])) in &edges {
        let length = (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]);
        if *count != 1 || length < MIN_EDGE {
            continue;
        }
        let middle = [(ka[0] + kb[0]) / 2, (ka[1] + kb[1]) / 2];
        let Some(m) = corners.get(&middle) else { continue };
        if (m.0[2] - (a.0[2] + b.0[2]) / 2.).abs() < MIN_GAP {
            continue;
        }
        let triangle = |c: [Corner; 3]| Triangle {
            pos: c.map(|v| v.0),
            uv: c.map(|v| v.1),
            normal: c.map(|v| v.2),
            material: ground[0].material,
        };
        out.extend([triangle([*a, *m, *b]), triangle([*b, *m, *a])]);
    }
    // The hash order is not stable: sort so a build is the same every time.
    out.sort_by(|p, q| {
        p.pos
            .iter()
            .flatten()
            .zip(q.pos.iter().flatten())
            .map(|(x, y)| x.total_cmp(y))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Triangle {
        Triangle { pos: [a, b, c], uv: [[0.; 2]; 3], normal: [[0., 0., 1.]; 3], material: Some(1) }
    }

    #[test]
    fn a_middle_off_its_neighbours_straight_edge_is_closed_and_a_matching_one_is_not() {
        // Whole cell right of x = 0 (edge (0,0)-(0,1) straight at z 0), split cell left with its middle at 0.1.
        let whole = [tri([0., 0., 0.], [1., 0., 0.], [0., 1., 0.]), tri([1., 0., 0.], [1., 1., 0.], [0., 1., 0.])];
        let split = |z: f64| {
            [
                tri([-1., 0., 0.], [0., 0.5, z], [0., 0., 0.]),
                tri([-1., 0., 0.], [-1., 1., 0.], [0., 0.5, z]),
                tri([-1., 1., 0.], [0., 1., 0.], [0., 0.5, z]),
            ]
        };
        let cracked: Vec<_> = whole.iter().chain(&split(0.1)).copied().collect();
        let fillers = fill(&cracked);
        assert_eq!(fillers.len(), 2);
        assert!(fillers.iter().all(|t| t.pos.iter().all(|p| p[0] == 0.)));
        let level: Vec<_> = whole.iter().chain(&split(0.)).copied().collect();
        assert!(fill(&level).is_empty());
    }
}

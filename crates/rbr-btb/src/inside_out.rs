//! Solids of a stage's collision mesh wound inside out (ours; the plugin takes them as they are). The ground mesh collides
//! with a face's front alone, so a tree or a box whose faces look inwards draws a car in and holds it instead of stopping it.

use std::collections::HashMap;

/// An edge rising less than this, m, and than a fifth of its length is level: a solid may stand open at its foot, and a
/// post at its top. (A thin bar's open end, cut aslant, is not: what it leaves out would outweigh the bar.)
const LEVEL: f32 = 0.05;
const SLOPE: f32 = 0.2;
/// What is lower than this is a piece of the ground, m.
const LOW: f32 = 0.1;
/// A ring of walls alone no wider than this is a solid even without a top, m (a guess): no car stands inside it. A wider
/// one looking inwards may be a yard's, one with a floor a pit's.
const POST: f32 = 5.0;

/// The faces to turn round, of those with the corners `faces` (z up, the front the side `(p1 - p0) x (p2 - p0)` points to):
/// every face of each solid that looks inwards. A solid is a set of faces joined at their corners whose rising edges each
/// join two faces wound alike, closed everywhere above its foot unless it is a post ([`POST`]).
pub(crate) fn turned(faces: &[[[f32; 3]; 3]]) -> Vec<u32> {
    let mut index: HashMap<[u32; 3], u32> = HashMap::new();
    let mut points: Vec<[f32; 3]> = Vec::new();
    let mut corner = |p: [f32; 3]| {
        *index.entry(p.map(|v| (v + 0.0).to_bits())).or_insert_with(|| {
            points.push(p);
            points.len() as u32 - 1
        })
    };
    let corners: Vec<[u32; 3]> = faces.iter().map(|f| f.map(&mut corner)).collect();
    let mut parent: Vec<u32> = (0..points.len() as u32).collect();
    fn root(parent: &mut [u32], mut a: u32) -> u32 {
        while parent[a as usize] != a {
            parent[a as usize] = parent[parent[a as usize] as usize];
            a = parent[a as usize];
        }
        a
    }
    for &[a, b, c] in &corners {
        let a = root(&mut parent, a);
        for other in [b, c] {
            let other = root(&mut parent, other);
            parent[other as usize] = a;
        }
    }
    let mut solids: HashMap<u32, Vec<u32>> = HashMap::new();
    for (k, c) in corners.iter().enumerate() {
        solids.entry(root(&mut parent, c[0])).or_default().push(k as u32);
    }
    let mut out: Vec<u32> = solids.into_values().filter(|s| looks_inwards(s, &corners, &points)).flatten().collect();
    out.sort_unstable();
    out
}

fn looks_inwards(solid: &[u32], corners: &[[u32; 3]], points: &[[f32; 3]]) -> bool {
    let at = |i: u32| points[i as usize];
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in solid.iter().flat_map(|&f| corners[f as usize]).map(at) {
        for k in 0..3 {
            (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k]));
        }
    }
    if high[2] - low[2] < LOW {
        return false;
    }
    let mut walls = true;
    // Twice its volume, by the faces' way out from its middle: a face that lies level adds nothing, so an open foot or
    // top does not count.
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    let volume: f32 = solid
        .iter()
        .map(|&f| {
            let [a, b, c] = corners[f as usize].map(|i| {
                let p = at(i);
                [p[0] - middle[0], p[1] - middle[1], p[2] - low[2]]
            });
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            walls &= n[2].abs() <= n[0].hypot(n[1]);
            ((a[0] + b[0] + c[0]) * n[0] + (a[1] + b[1] + c[1]) * n[1]) / 6.0
        })
        .sum();
    if volume >= 0.0 {
        return false;
    }
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for [a, b, c] in solid.iter().map(|&f| corners[f as usize]) {
        for edge in [(a, b), (b, c), (c, a)] {
            *edges.entry(edge).or_default() += 1;
        }
    }
    let post = walls && (high[0] - low[0]).max(high[1] - low[1]) < POST;
    edges.iter().all(|(&(a, b), &count)| {
        let (p, q) = (at(a), at(b));
        let level = (p[2] - q[2]).abs() < LEVEL.min(SLOPE * (p[0] - q[0]).hypot(p[1] - q[1]));
        let may_open = level && (post || p[2].max(q[2]) < low[2] + LEVEL);
        count == 1 && (may_open || edges.contains_key(&(b, a)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prism on `ring` (counter-clockwise from above), its foot at z = 0, looking outwards.
    fn prism(ring: &[[f32; 2]], height: f32, top: bool) -> Vec<[[f32; 3]; 3]> {
        let p = |k: usize, z: f32| [ring[k % ring.len()][0], ring[k % ring.len()][1], z];
        let sides = (0..ring.len()).flat_map(|k| {
            let [a, b, c, d] = [p(k, 0.0), p(k + 1, 0.0), p(k + 1, height), p(k, height)];
            [[a, b, c], [a, c, d]]
        });
        let lid = (1..ring.len() - 1).filter(|_| top).map(|k| [p(0, height), p(k, height), p(k + 1, height)]);
        sides.chain(lid).collect()
    }

    fn round(faces: &[[[f32; 3]; 3]]) -> Vec<[[f32; 3]; 3]> {
        faces.iter().map(|&[a, b, c]| [a, c, b]).collect()
    }

    fn square(at: f32, half: f32) -> [[f32; 2]; 4] {
        [[at - half, -half], [at + half, -half], [at + half, half], [at - half, half]]
    }

    #[test]
    fn only_a_solid_that_looks_inwards_is_turned() {
        // A trunk with and without a top, and a house: whole where they look inwards, else none of them.
        for (half, top, solid) in [(0.2, true, true), (0.2, false, true), (6.0, true, true), (6.0, false, false)] {
            let out = prism(&square(900.0, half), 3.0, top);
            assert_eq!(turned(&out), [], "{half} {top}: outwards");
            let all: Vec<u32> = (0..out.len() as u32).collect();
            assert_eq!(turned(&round(&out)), if solid { all } else { Vec::new() }, "{half} {top}: inwards");
        }
        // Beside a good one, only the bad one; one with a side missing or a side turned is no solid.
        let mut both = prism(&square(0.0, 0.2), 3.0, true);
        let good = both.len() as u32;
        both.extend(round(&prism(&square(3.0, 0.2), 3.0, true)));
        assert_eq!(turned(&both), (good..2 * good).collect::<Vec<_>>());
        let bad = round(&prism(&square(3.0, 0.2), 3.0, true));
        assert_eq!(turned(&bad[1..]), []);
        let mut mixed = bad.clone();
        mixed[0].swap(1, 2);
        assert_eq!(turned(&mixed), []);
        // A pit's walls look inwards rightly.
        let pit: Vec<_> = round(&prism(&square(0.0, 1.0), 1.0, false))
            .into_iter()
            .chain([
                [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0]],
                [[-1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
            ])
            .collect();
        assert_eq!(turned(&pit), []);
        // A road, either way up, and a patch of ground a centimetre off flat.
        let patch = prism(&square(0.0, 1.0), 0.01, true);
        assert_eq!(turned(&patch), []);
        assert_eq!(turned(&round(&patch)), []);
        let road =
            [[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 4.0, 0.2]], [[0.0, 0.0, 0.0], [4.0, 4.0, 0.2], [0.0, 4.0, 0.2]]];
        assert_eq!(turned(&road), []);
        assert_eq!(turned(&round(&road)), []);
    }
}

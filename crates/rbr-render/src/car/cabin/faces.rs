//! The car's opaque faces as the cabin's bake casts its rays at them: a tree of boxes over the triangles, each box split
//! where the surface area heuristic (binned, along its longest side) puts the least work.

use glam::{Vec3, Vec3A};

/// The most triangles a box is not split at.
const LEAF: usize = 4;
/// The places a box is tried to split at, and one more.
const BINS: usize = 16;
/// The triangles from which a box's halves are built side by side.
const SIDE_BY_SIDE: usize = 4096;

/// Where a ray starts, off its own face along the normal, metres, and where it starts to count the shell: the exterior
/// models hold a copy of what is seen through the glass, some of it painted as the shell is, a finger's width over the
/// cabin's own (the Impreza GC8's steering wheel).
pub(super) const START: f32 = 0.003;
const SHELL_START: f32 = 0.05;
/// None of the cabin's faces: the shell.
pub(super) const NO_FACE: u32 = u32::MAX;

struct Triangle {
    corner: Vec3A,
    edges: [Vec3A; 2],
    face: u32,
}

/// A box of the tree: a leaf's triangles, or the box after it and the one `next` on.
struct Node {
    low: Vec3A,
    high: Vec3A,
    triangles: std::ops::Range<u32>,
    next: u32,
}

/// The faces and their tree, its first box around all, and the car's shell about them.
pub(super) struct Faces {
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
    shell: Option<Box<Faces>>,
}

impl Faces {
    /// The tree of `triangles` but those `left_out` marks (by their order, none past its end), or `None` without any.
    pub(super) fn of(triangles: &[[Vec3; 3]], left_out: &[bool]) -> Option<Faces> {
        let kept = |k: usize| !left_out.get(k).copied().unwrap_or(false);
        let mut triangles: Vec<Triangle> = triangles
            .iter()
            .enumerate()
            .filter(|&(k, _)| kept(k))
            .map(|(k, corners)| (k, corners.map(Vec3A::from)))
            .map(|(k, [a, b, c])| Triangle { corner: a, edges: [b - a, c - a], face: k as u32 })
            .collect();
        let nodes = if triangles.is_empty() { return None } else { build(&mut triangles, 0) };
        Some(Faces { nodes, triangles, shell: None })
    }

    /// The faces within the exterior's `shell`.
    pub(super) fn in_shell(self, shell: Option<Faces>) -> Faces {
        Faces { shell: shell.map(Box::new), ..self }
    }

    /// What a ray along `dir` from a face at `p` of normal `n` meets within `reach` ([`Faces::hit`]), or how far the
    /// shell is ([`NO_FACE`]).
    pub(super) fn seen_from(&self, (p, n): (Vec3, Vec3), dir: Vec3, reach: f32) -> Option<(f32, u32)> {
        let shell = || self.shell.as_ref()?.hit(p + n * SHELL_START, dir, reach);
        self.hit(p + n * START, dir, reach).or_else(|| shell().map(|(d, _)| (d + SHELL_START, NO_FACE)))
    }

    /// The nearest face a ray from `from` along `dir` meets within `reach`, either side: how far and which.
    pub(super) fn hit(&self, from: Vec3, dir: Vec3, reach: f32) -> Option<(f32, u32)> {
        let (from, dir) = (Vec3A::from(from), Vec3A::from(dir));
        let over = dir.recip();
        // How far the ray enters a box, infinity when it does not before `most`.
        let enters = |node: &Node, most: f32| {
            let (a, b) = ((node.low - from) * over, (node.high - from) * over);
            let near = a.min(b).max_element().max(0.0);
            if near <= a.max(b).min_element().min(most) {
                near
            } else {
                f32::INFINITY
            }
        };
        let mut best = (reach, u32::MAX);
        let mut stack = [(0.0f32, 0u32); 64];
        let mut held = 1;
        while held > 0 {
            held -= 1;
            let (near, k) = stack[held];
            if near >= best.0 {
                continue;
            }
            let node = &self.nodes[k as usize];
            if node.next == 0 {
                for t in &self.triangles[node.triangles.start as usize..node.triangles.end as usize] {
                    if let Some(far) = t.meets(from, dir).filter(|&far| far < best.0) {
                        best = (far, t.face);
                    }
                }
                continue;
            }
            let child = |k: u32| (enters(&self.nodes[k as usize], best.0), k);
            let (a, b) = (child(k + 1), child(k + node.next));
            for child in if a.0 <= b.0 { [b, a] } else { [a, b] } {
                if child.0 < best.0 && held < stack.len() {
                    stack[held] = child;
                    held += 1;
                }
            }
        }
        (best.1 != u32::MAX).then_some(best)
    }
}

impl Triangle {
    fn middle(&self) -> Vec3A {
        self.corner + (self.edges[0] + self.edges[1]) / 3.0
    }

    fn bounds(&self) -> (Vec3A, Vec3A) {
        let [b, c] = self.edges.map(|e| self.corner + e);
        (self.corner.min(b).min(c), self.corner.max(b).max(c))
    }

    /// How far a ray from `from` along `dir` meets it, either side (Möller and Trumbore).
    fn meets(&self, from: Vec3A, dir: Vec3A) -> Option<f32> {
        let [b, c] = self.edges;
        let p = dir.cross(c);
        let over = 1.0 / b.dot(p);
        let to = from - self.corner;
        let u = to.dot(p) * over;
        let q = to.cross(b);
        let v = dir.dot(q) * over;
        let t = c.dot(q) * over;
        (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
    }
}

const NOTHING: (Vec3A, Vec3A) = (Vec3A::INFINITY, Vec3A::NEG_INFINITY);

fn around(a: (Vec3A, Vec3A), b: (Vec3A, Vec3A)) -> (Vec3A, Vec3A) {
    (a.0.min(b.0), a.1.max(b.1))
}

/// The boxes over `triangles`, the first of which is the tree's `first`: the box around all, then its halves'.
fn build(triangles: &mut [Triangle], first: u32) -> Vec<Node> {
    let (low, high) = triangles.iter().map(Triangle::bounds).fold(NOTHING, around);
    let count = triangles.len() as u32;
    let node = |next| Node { low, high, triangles: first..first + count, next };
    let (from, to) = triangles.iter().map(|t| (t.middle(), t.middle())).fold(NOTHING, around);
    let axis = (to - from).max_position();
    if triangles.len() <= LEAF || to[axis] <= from[axis] {
        return vec![node(0)];
    }
    let scale = (BINS as f32 - 0.001) / (to[axis] - from[axis]);
    let bin = |t: &Triangle| ((t.middle()[axis] - from[axis]) * scale) as usize;
    let mut bins = [(0usize, NOTHING); BINS];
    for t in triangles.iter() {
        let bin = &mut bins[bin(t).min(BINS - 1)];
        *bin = (bin.0 + 1, around(bin.1, t.bounds()));
    }
    // The work of the triangles before and after each place: their number times their box's surface.
    let work = |(count, (low, high)): (usize, (Vec3A, Vec3A))| {
        let side = (high - low).max(Vec3A::ZERO);
        count as f32 * side.dot(Vec3A::new(side.y, side.z, side.x))
    };
    let join = |a: (usize, (Vec3A, Vec3A)), b: (usize, (Vec3A, Vec3A))| (a.0 + b.0, around(a.1, b.1));
    let place = (1..BINS)
        .map(|k| {
            let sum = |bins: &[(usize, (Vec3A, Vec3A))]| bins.iter().copied().fold((0, NOTHING), join);
            (k, work(sum(&bins[..k])) + work(sum(&bins[k..])))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(BINS / 2, |best| best.0);
    let mut split = 0;
    for k in 0..triangles.len() {
        if bin(&triangles[k]) < place {
            triangles.swap(split, k);
            split += 1;
        }
    }
    let mut nodes = vec![node(0)];
    let side_by_side = triangles.len() >= SIDE_BY_SIDE;
    let (a, b) = triangles.split_at_mut(split);
    let second = first + split as u32;
    let (a, b) = if side_by_side {
        rayon::join(|| build(a, first), || build(b, second))
    } else {
        (build(a, first), build(b, second))
    };
    nodes[0].next = 1 + a.len() as u32;
    nodes.extend(a);
    nodes.extend(b);
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers 0 to 1, the same every run.
    fn numbers() -> impl FnMut() -> f32 {
        let mut state = 1u32;
        move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1 << 24) as f32
        }
    }

    #[test]
    fn a_ray_meets_the_nearest_face_as_a_look_at_every_face_does() {
        let mut next = numbers();
        let mut point = |size: f32| Vec3::new(next(), next(), next()) * size;
        let triangles: Vec<[Vec3; 3]> = (0..500)
            .map(|_| {
                let at = point(2.0);
                [at, at + point(0.3), at + point(0.3)]
            })
            .collect();
        let left_out: Vec<bool> = (0..triangles.len()).map(|k| k % 7 == 0).collect();
        let faces = Faces::of(&triangles, &left_out).unwrap();
        let mut met = 0;
        for _ in 0..300 {
            let (from, dir) = (point(2.0), (point(2.0) - Vec3::ONE).normalize());
            let nearest = faces.triangles.iter().fold(None, |best: Option<(f32, u32)>, t| {
                let far = t.meets(from.into(), dir.into()).filter(|&far| far < best.map_or(1.5, |b| b.0));
                far.map(|far| (far, t.face)).or(best)
            });
            let hit = faces.hit(from, dir, 1.5);
            assert_eq!(hit.map(|h| h.1), nearest.map(|h| h.1));
            assert!(hit.is_none_or(|h| h.1 % 7 != 0), "a face left out");
            met += usize::from(hit.is_some());
        }
        assert!(met > 50 && met < 300, "{met}");
        assert!(Faces::of(&triangles[..1], &[true]).is_none());
    }
}

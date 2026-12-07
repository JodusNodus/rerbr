//! Solitary crowns: a big field oak's crown comes out of the leaf-off LiDAR as one detected crown of half its spread, and
//! the canopy fill ([`crate::trees`]) covers the rest with small trees, so the video's lone giants (s 5999, 6447, 13224)
//! were drawn as a clump of slender ones. A small, isolated clump of touching crowns that is mostly fill is one tree: the
//! tallest detected crown (the tallest fill where the detector found none), as wide as the clump's canopy.

use crate::trees::{Kind, Source, TreePlacement};
use std::collections::HashMap;

/// Crowns whose discs come this close (m) or overlap are one canopy.
const GAP: f64 = 0.5;
/// A clump of more crowns than this, or more detected ones (not fill) than [`DETECTED`], is a copse or a wood.
const MEMBERS: usize = 10;
const DETECTED: usize = 2;
/// Two detected crowns this far apart or closer (share of their radii's sum) are one crown the leaf-off returns split
/// (s 13224: 14.6 and 18 m, radii 2.9 and 3.6, 4.5 m apart), fill or none.
const SPLIT: f64 = 0.75;
/// The clump's tallest detected crown is at least this high (m): a big tree, not a hedgerow of scrub.
const HEIGHT: f64 = 10.;
/// The clump's canopy reaches at most this far (m) from that crown's trunk.
const REACH: f64 = 13.;
/// The merged crown's radius, at most this share of the height (a field oak is as wide as tall, rarely wider).
const ASPECT: f64 = 0.75;

/// `trees` with each solitary clump merged into its tallest detected crown ([`Source::Solitary`]), and how many clumps
/// and fill crowns that took. `side(e, n)` is the side of the road a point lies on (its sign): crowns meeting over the
/// road are two rows, not one tree (s 6447 merged a left-hand clump into a tree at the right-hand edge).
pub fn merge(trees: Vec<TreePlacement>, side: &dyn Fn(f64, f64) -> f64) -> (Vec<TreePlacement>, usize, usize) {
    let crowns: Vec<usize> = (0..trees.len()).filter(|&i| trees[i].kind != Kind::Shrub).collect();
    let cell = |v: f64| (v / 10.).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, &i) in crowns.iter().enumerate() {
        grid.entry((cell(trees[i].e), cell(trees[i].n))).or_default().push(k);
    }
    let mut parent: Vec<usize> = (0..crowns.len()).collect();
    fn root(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    for (k, &i) in crowns.iter().enumerate() {
        let t = &trees[i];
        let (x, y) = (cell(t.e), cell(t.n));
        for j in
            (x - 2..=x + 2).flat_map(|a| (y - 2..=y + 2).map(move |b| (a, b))).filter_map(|c| grid.get(&c)).flatten()
        {
            let u = &trees[crowns[*j]];
            if *j > k && (u.e - t.e).hypot(u.n - t.n) <= t.crown_radius + u.crown_radius + GAP {
                let (a, b) = (root(&mut parent, k), root(&mut parent, *j));
                parent[a] = b;
            }
        }
    }
    let mut clumps: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, &i) in crowns.iter().enumerate() {
        let r = root(&mut parent, k);
        clumps.entry(r).or_default().push(i);
    }
    let mut drop = vec![false; trees.len()];
    let mut merged: Vec<(usize, TreePlacement)> = Vec::new();
    let mut absorbed = 0;
    for members in clumps.values() {
        if let Some((main, tree)) = solitary(&trees, members, side) {
            for &i in members {
                drop[i] = i != main;
            }
            absorbed += members.len() - 1;
            merged.push((main, tree));
        }
    }
    let count = merged.len();
    let mut out = trees;
    for (main, tree) in merged {
        out[main] = tree;
    }
    let out = out.into_iter().enumerate().filter(|(i, _)| !drop[*i]).map(|(_, t)| t).collect();
    (out, count, absorbed)
}

/// The clump `members` (indices into `trees`) as one tree, if it is a solitary crown: its main crown's index and the tree.
fn solitary(
    trees: &[TreePlacement],
    members: &[usize],
    side: &dyn Fn(f64, f64) -> f64,
) -> Option<(usize, TreePlacement)> {
    if members.len() < 2 || members.len() > MEMBERS || members.iter().any(|&i| trees[i].kind != Kind::Broadleaf) {
        return None;
    }
    let detected: Vec<usize> = members.iter().copied().filter(|&i| !trees[i].fill).collect();
    let split = |a: &TreePlacement, b: &TreePlacement| {
        (a.e - b.e).hypot(a.n - b.n) <= SPLIT * (a.crown_radius + b.crown_radius)
    };
    let one = matches!(detected[..], [a, b] if split(&trees[a], &trees[b]));
    if detected.len() > DETECTED || (detected.len() * 2 > members.len() && !one) {
        return None;
    }
    // The tallest detected crown, or the tallest fill where the detector found none (s 13224: three fill crowns).
    let pool = if detected.is_empty() { members } else { &detected[..] };
    let main = *pool.iter().max_by(|&&a, &&b| trees[a].height.total_cmp(&trees[b].height))?;
    let m = &trees[main];
    let reach = members
        .iter()
        .map(|&i| (trees[i].e - m.e).hypot(trees[i].n - m.n) + trees[i].crown_radius)
        .fold(m.crown_radius, f64::max);
    let height = members.iter().map(|&i| trees[i].height).fold(m.height, f64::max);
    let own = side(m.e, m.n);
    if m.height < HEIGHT || reach > REACH || members.iter().any(|&i| side(trees[i].e, trees[i].n) != own) {
        return None;
    }
    // The drawn crown is the detected radius times `FIELD_CROWN_GAIN`; this one is the canopy's own.
    let radius = reach.min(ASPECT * height) / crate::treeset::FIELD_CROWN_GAIN;
    Some((
        main,
        TreePlacement { height, crown_radius: radius.max(m.crown_radius), fill: false, source: Source::Solitary, ..*m },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(e: f64, n: f64, height: f64, crown_radius: f64, fill: bool) -> TreePlacement {
        TreePlacement {
            e,
            n,
            ground_z: 0.,
            height,
            crown_radius,
            kind: Kind::Broadleaf,
            fill,
            cover: Default::default(),
            species: Default::default(),
            source: Source::Lidar,
            hand_kind: false,
            leaves: None,
        }
    }

    #[test]
    fn a_lone_crown_takes_its_fill_and_a_copse_or_wood_stays() {
        // The s 5999 oak: a 14.9 m crown of 5 m and five fill crowns round it.
        let oak = vec![
            tree(0., 0., 14.9, 5., false),
            tree(1., 5., 13.5, 2.7, true),
            tree(5., 1.5, 12.6, 2.5, true),
            tree(6., 6.5, 10.7, 2.1, true),
            tree(-4., 3.5, 10.5, 2.1, true),
            tree(-4.5, -2.5, 9.2, 2., true),
        ];
        let (out, clumps, absorbed) = merge(oak, &|_, _| 1.);
        assert_eq!((out.len(), clumps, absorbed), (1, 1, 5));
        let t = &out[0];
        assert_eq!((t.e, t.n, t.height, t.source), (0., 0., 14.9, Source::Solitary));
        assert!(t.crown_radius * crate::treeset::FIELD_CROWN_GAIN > 10.5, "{}", t.crown_radius);
        // Three detected crowns touching are a copse; a clump with no detected crown is fill only.
        let copse = vec![tree(0., 0., 14., 4., false), tree(7., 0., 13., 4., false), tree(3., 6., 12., 4., false)];
        assert_eq!(merge(copse, &|_, _| 1.).1, 0);
        let pair = vec![tree(0., 0., 14., 4., false), tree(7.5, 0., 13., 4., false)];
        assert_eq!(merge(pair, &|_, _| 1.).1, 0);
        // The s 13224 oak: two detected crowns well inside each other.
        let split = vec![tree(0., 0., 18., 3.6, false), tree(4.5, 0., 14.6, 2.9, false)];
        let (out, clumps, _) = merge(split, &|_, _| 1.);
        assert_eq!((out.len(), clumps, out[0].height), (1, 1, 18.));
        let fill = vec![tree(0., 0., 14., 4., true), tree(7., 0., 13., 4., true)];
        let (out, clumps, _) = merge(fill, &|_, _| 1.);
        assert_eq!((clumps, out[0].fill, out[0].height), (1, false, 14.));
        // A crown among a wood's many is not solitary.
        let wood: Vec<_> =
            (0..20).map(|k| tree(f64::from(k % 5) * 6., f64::from(k / 5) * 6., 15., 3.5, k % 3 != 0)).collect();
        assert_eq!(merge(wood.clone(), &|_, _| 1.).0.len(), wood.len());
        // A clump the road runs through (along e = 2) stays as it is.
        let across = vec![tree(0., 0., 14., 4., false), tree(5., 0., 12., 2.5, true), tree(0., 5., 12., 2.5, true)];
        assert_eq!(merge(across, &|e, _| (2. - e).signum()).1, 0);
    }
}

//! Hand-placed ground cover (the edits' `covers`): bracken, bramble or scrub on a bank or verge where the video shows it and
//! the point cloud has none. A jittered grid over the polygon ([`understorey`]'s hash), each kind with its own spacing,
//! sizes and look; shrub cards like the rest (no collision). The caller clears them from the road ([`crate::clearing`]).
use crate::trees::{Cover, Kind, TreePlacement};
use rbr_stage_edits::{Cover as Entry, CoverKind};

/// Per kind: grid step (m), height range (m), radius range (m), look.
fn style(kind: CoverKind) -> (f64, (f64, f64), (f64, f64), Cover) {
    match kind {
        CoverKind::Bracken => (1.4, (0.5, 0.95), (0.7, 1.1), Cover::Bracken),
        CoverKind::Bramble => (1.6, (0.7, 1.3), (0.8, 1.2), Cover::Bramble),
        CoverKind::Scrub => (1.9, (1.0, 2.0), (0.9, 1.4), Cover::Scrub),
    }
}

/// The shrubs of the entries, on `ground` (a point with none is skipped).
pub fn seed(entries: &[Entry], ground: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<TreePlacement> {
    let mut out = Vec::new();
    for c in entries.iter().filter(|c| c.polygon.len() >= 3) {
        let (step, (h0, h1), (r0, r1), look) = style(c.kind);
        let (h0, h1) = c.height.map_or((h0, h1), |[a, b]| (a.min(b), a.max(b)));
        let lo = c.polygon.iter().fold([f64::MAX; 2], |m, p| [m[0].min(p[0]), m[1].min(p[1])]);
        let hi = c.polygon.iter().fold([f64::MIN; 2], |m, p| [m[0].max(p[0]), m[1].max(p[1])]);
        let cell = |v: f64| (v / step).floor() as i64;
        for i in cell(lo[0])..=cell(hi[0]) {
            for j in cell(lo[1])..=cell(hi[1]) {
                let h = crate::understorey::hash(i, j);
                let unit = |shift: u32| ((h >> shift) & 0xFFFF) as f64 / 65_536.;
                let (e, n) = (
                    (i as f64 + 0.5 + 0.35 * (2. * unit(0) - 1.)) * step,
                    (j as f64 + 0.5 + 0.35 * (2. * unit(16) - 1.)) * step,
                );
                if unit(32) >= c.density.clamp(0., 1.) || !c.contains(e, n) {
                    continue;
                }
                let Some(ground_z) = ground(e, n) else { continue };
                let k = unit(48);
                out.push(TreePlacement {
                    e,
                    n,
                    ground_z,
                    height: h0 + (h1 - h0) * k,
                    crown_radius: r0 + (r1 - r0) * (1. - ((h >> 20) & 0xFFFF) as f64 / 65_536.),
                    kind: Kind::Shrub,
                    fill: false,
                    cover: look,
                    species: Default::default(),
                    source: crate::trees::Source::Cover,
                    hand_kind: false,
                    leaves: None,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: CoverKind, density: f64) -> Entry {
        Entry { polygon: vec![[0., 0.], [20., 0.], [20., 10.], [0., 10.]], kind, density, height: None }
    }

    #[test]
    fn a_polygon_is_seeded_inside_by_kind_and_density_and_the_same_each_time() {
        let flat = |_: f64, _: f64| Some(4.);
        let full = seed(&[entry(CoverKind::Bracken, 1.)], &flat);
        // 200 m² at one seed in 1.4 m x 1.4 m.
        assert!((80..130).contains(&full.len()), "{}", full.len());
        assert!(full.iter().all(|s| {
            s.cover == Cover::Bracken
                && s.kind == Kind::Shrub
                && s.ground_z == 4.
                && (0. ..20.).contains(&s.e)
                && (0. ..10.).contains(&s.n)
                && (0.5..0.95).contains(&s.height)
        }));
        assert_eq!(seed(&[entry(CoverKind::Bracken, 1.)], &flat).len(), full.len());
        let half = seed(&[entry(CoverKind::Bracken, 0.5)], &flat).len();
        assert!(half > full.len() / 3 && half < full.len() * 2 / 3, "{half}");
        assert!(seed(&[entry(CoverKind::Bracken, 0.)], &flat).is_empty());
        let scrub = seed(&[Entry { height: Some([2., 3.]), ..entry(CoverKind::Scrub, 1.) }], &flat);
        assert!(!scrub.is_empty() && scrub.iter().all(|s| s.cover == Cover::Scrub && (2. ..3.).contains(&s.height)));
        // No ground, no shrub.
        assert!(seed(&[entry(CoverKind::Bramble, 1.)], &|_, _| None).is_empty());
    }
}

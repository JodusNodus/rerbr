//! Hand edits (`--edits FILE`, `rbr_stage_edits`): props placed and generated objects dropped, both in map metres, the frame of
//! the trees, the route and `props::Spec`.
//!
//! A placed prop stands exactly at its `(e, n)`, settled on the ground, with no move off the paved strip (the editor's user
//! decides; [`warnings`] lists the ones within [`NEAR`] m of it). Its `yaw` is the compass heading in degrees clockwise from
//! north that its front faces, so `Spec::face` (the direction the front looks along, east and north) is `[sin yaw, cos yaw]`:
//!
//! - signs, chevron boards, marker posts, furniture: the plate or front looks along it (the driver sees it from that side);
//! - a lamp post: the arm and lamp head reach along it (towards the road);
//! - a log stack: its cut ends face that way, the stack runs across it;
//! - bales: a row lies across it, a pyramid's bales point along it.
use crate::osm::Furniture;
use crate::propmodel;
use crate::props::{self, Bales, Kind, Sign, Spec};
use crate::trees::{Kind as TreeKind, TreePlacement};
use rbr_stage_edits as ed;

/// A placed prop's footprint within this many metres of the paved strip (or on it) is reported.
pub const NEAR: f64 = 0.5;

/// The edits and what the build did with them, for the provenance.
pub struct Applied<'a> {
    pub edits: &'a ed::Edits,
    pub file: String,
    /// Trees and shrubs dropped by the discs (before the build).
    pub trees: usize,
    pub shrubs: usize,
}

/// The unit direction a front at compass `yaw` (degrees clockwise from north) looks along, as (east, north).
pub fn face(yaw: f64) -> [f64; 2] {
    let a = yaw.to_radians();
    [a.sin(), a.cos()]
}

/// The procedural prop an edit's kind draws as; `None` for a library model (`propmodel` draws those).
pub fn kind(k: &ed::Kind) -> Option<Kind> {
    use props::{Shape, Symbol, Tint, Wrap};
    Some(match *k {
        ed::Kind::Sign { shape, plate, symbol } => Kind::Sign(Sign {
            shape: match shape {
                ed::Shape::Warning => Shape::Triangle,
                ed::Shape::Diamond => Shape::Diamond,
                ed::Shape::Round => Shape::Round,
                ed::Shape::Rect => Shape::Rect,
            },
            tint: match plate {
                ed::Plate::White => Tint::White,
                ed::Plate::Blue => Tint::Blue,
                ed::Plate::Yellow => Tint::Yellow,
            },
            symbol: match symbol {
                ed::Symbol::Bar => Symbol::Bar,
                ed::Symbol::Bend => Symbol::Slash,
                ed::Symbol::None => Symbol::None,
            },
        }),
        ed::Kind::Chevron { right } => Kind::Chevron(right),
        ed::Kind::Marker => Kind::Marker,
        ed::Kind::Lamp => Kind::LampPost,
        ed::Kind::Logs { len } => Kind::Logs(len.clamp(1, 12)),
        ed::Kind::Bales { count, pyramid, wrap } => Kind::Bales(Bales {
            count: count.clamp(1, 40),
            pyramid,
            wrap: match wrap {
                ed::Wrap::White => Wrap::White,
                ed::Wrap::Green => Wrap::Green,
                ed::Wrap::Black => Wrap::Black,
                ed::Wrap::Straw => Wrap::Straw,
            },
        }),
        ed::Kind::Bench => Kind::Furniture(Furniture::Bench),
        ed::Kind::Bollard => Kind::Furniture(Furniture::Bollard),
        ed::Kind::PostBox => Kind::Furniture(Furniture::PostBox),
        ed::Kind::WasteBasket => Kind::Furniture(Furniture::WasteBasket),
        ed::Kind::Model { .. } => return None,
    })
}

/// The placed procedural props as specs that stand exactly where they are put (library models are not among them).
pub fn specs(edits: &ed::Edits) -> Vec<Spec> {
    edits
        .props
        .iter()
        .filter_map(|p| Some(Spec { kind: kind(&p.kind)?, e: p.e, n: p.n, face: Some(face(p.yaw)), exact: true }))
        .collect()
}

/// The placed library models (`propmodel` draws them, exactly where they are put).
pub fn models(edits: &ed::Edits) -> Vec<propmodel::Placed> {
    edits
        .props
        .iter()
        .filter_map(|p| match &p.kind {
            ed::Kind::Model { id, scale } => {
                Some(propmodel::Placed { id: id.clone(), e: p.e, n: p.n, yaw: p.yaw, scale: *scale })
            }
            _ => None,
        })
        .collect()
}

/// Drops the trees and the shrubs the discs cover; returns how many of each.
pub fn drop_trees(placements: &mut Vec<TreePlacement>, edits: &ed::Edits) -> (usize, usize) {
    let (mut trees, mut shrubs) = (0, 0);
    placements.retain(|t| {
        let shrub = t.kind == TreeKind::Shrub;
        let gone = edits.drops(if shrub { ed::Class::Shrubs } else { ed::Class::Trees }, t.e, t.n);
        if gone {
            *if shrub { &mut shrubs } else { &mut trees } += 1;
        }
        !gone
    });
    (trees, shrubs)
}

/// A line per placed prop whose footprint lies within [`NEAR`] m of the paved strip or on it, by `clear` (the distance
/// outside the strip).
pub fn warnings(specs: &[Spec], clear: &dyn Fn(f64, f64) -> f64) -> Vec<String> {
    specs
        .iter()
        .filter(|s| s.exact)
        .filter_map(|s| {
            let c = props::footprint(s).into_iter().map(|p| clear(p[0], p[1])).fold(f64::MAX, f64::min);
            (c < NEAR).then(|| {
                let name = props::name(s.kind);
                let at = format!("{:.1}, {:.1}", s.e, s.n);
                if c <= 0. {
                    format!("edits: {name} at {at} stands on the paved strip")
                } else {
                    format!("edits: {name} at {at} is {c:.2} m from the paved strip")
                }
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_is_a_compass_heading() {
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12;
        assert!(near(face(0.), [0., 1.]));
        assert!(near(face(90.), [1., 0.]));
        assert!(near(face(180.), [0., -1.]));
        assert!(near(face(-90.), [-1., 0.]));
    }

    #[test]
    fn kinds_map_to_the_props_of_the_hand_list() {
        let sign = ed::Kind::Sign { shape: ed::Shape::Warning, plate: ed::Plate::Yellow, symbol: ed::Symbol::Bend };
        assert_eq!(
            kind(&sign),
            Some(Kind::Sign(Sign {
                shape: props::Shape::Triangle,
                tint: props::Tint::Yellow,
                symbol: props::Symbol::Slash
            }))
        );
        assert_eq!(kind(&ed::Kind::Chevron { right: true }), Some(Kind::Chevron(true)));
        assert_eq!(kind(&ed::Kind::Lamp), Some(Kind::LampPost));
        assert_eq!(kind(&ed::Kind::Logs { len: 5 }), Some(Kind::Logs(5)));
        assert_eq!(kind(&ed::Kind::PostBox), Some(Kind::Furniture(Furniture::PostBox)));
        assert_eq!(kind(&ed::Kind::Model { id: "x".into(), scale: 1. }), None);
        let bales = ed::Kind::Bales { count: 6, pyramid: true, wrap: ed::Wrap::Straw };
        assert_eq!(kind(&bales), Some(Kind::Bales(Bales { count: 6, pyramid: true, wrap: props::Wrap::Straw })));
    }

    #[test]
    fn discs_drop_trees_and_shrubs_by_class() {
        let at = |e, n, kind| TreePlacement { e, n, ground_z: 0., height: 5., crown_radius: 1., kind, fill: false };
        let mut placements = vec![
            at(0., 0., TreeKind::Conifer),
            at(1., 0., TreeKind::Shrub),
            at(1., 1., TreeKind::Broadleaf),
            at(30., 0., TreeKind::Shrub),
        ];
        let mut edits = ed::Edits::new("TM_test");
        edits.remove.push(ed::Remove { e: 0., n: 0., r: 3., what: vec![ed::Class::Trees, ed::Class::Shrubs] });
        edits.remove.push(ed::Remove { e: 30., n: 0., r: 3., what: vec![ed::Class::Trees] });
        assert_eq!(drop_trees(&mut placements, &edits), (2, 1));
        assert_eq!(placements.len(), 1);
    }

    #[test]
    fn placed_props_are_exact_and_the_ones_near_the_strip_are_reported() {
        let mut edits = ed::Edits::new("TM_test");
        let mk = |e, n| ed::Prop { e, n, yaw: 90., kind: ed::Kind::Bollard };
        edits.props = vec![mk(0., 0.), mk(0., 0.3), mk(0., 5.)];
        let specs = specs(&edits);
        assert!(specs.iter().all(|s| s.exact && s.face == Some(face(90.))));
        // The strip's edge is at n = 0: the distance outside it is n.
        let w = warnings(&specs, &|_, n| n);
        assert_eq!(w.len(), 2);
        assert!(w[0].contains("on the paved strip") && w[1].contains("m from"));
    }

    #[test]
    fn library_models_go_to_propmodel_not_the_procedural_props() {
        let mut edits = ed::Edits::new("TM_test");
        edits.props.push(ed::Prop {
            e: 1.,
            n: 2.,
            yaw: 30.,
            kind: ed::Kind::Model { id: "polyhaven/x".into(), scale: 1.5 },
        });
        edits.props.push(ed::Prop { e: 0., n: 0., yaw: 0., kind: ed::Kind::Marker });
        assert_eq!(specs(&edits).len(), 1);
        assert_eq!(
            models(&edits),
            [propmodel::Placed { id: "polyhaven/x".into(), e: 1., n: 2., yaw: 30., scale: 1.5 }]
        );
    }
}

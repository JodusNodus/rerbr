//! The `Solid` name list of `Misc/prime.lsp` (`Root/misc.rbz`), so the physics
//! boots with no retail files: the scenery and car solids in file order and the
//! parsed-tree builder the boot reads in place of the file.
//!
//! Small functional game data, committed as a generated table (run
//! `python3 -I -B scripts/gen-prime-lsp.py` from the repo root to regenerate);
//! do not edit.

use crate::lsp::Node;

/// The scenery solids, in `prime.lsp` order.
pub const SCENERY: &[&str] = &[
    "GROUND",
    "GENERIC",
    "METAL_POST",
    "TREE_TRUNK",
    "HOUSE",
    "CONCRETE_PIG",
    "WOODEN_FENCE",
    "METAL_FENCE",
    "WIRE_FENCE",
    "CRASHED_CAR",
    "STREET_CAR",
    "VAN",
    "TRUCK",
    "STREET_SIGN",
    "PIG_AND_METAL_FENCE",
    "DUG_IN_METAL_FENCE",
    "BUSH",
    "THICK_BUSH",
    "BRANCH",
    "SNOWBANK",
    "HIGH_GRASS",
    "BANNER_FENCE",
    "MESH_FENCE",
    "WATERPUDDLE",
    "PIG",
    "TRAFFIC_CONE",
    "ROCK",
    "GRILL_FENCE",
    "LOG",
    "TYRE",
    "LOG_POLE",
    "WOODEN_FENCE_BAR",
    "WOODEN_FENCE_POLE",
];

/// The car solids, in `prime.lsp` order (`CAR_ROOT` last).
pub const CAR: &[&str] = &[
    "CAR_WHEEL_LF",
    "CAR_WHEEL_RF",
    "CAR_WHEEL_LB",
    "CAR_WHEEL_RB",
    "CAR_DOOR_L",
    "CAR_DOOR_R",
    "CAR_BODY",
    "CAR_BONNET",
    "CAR_BUMPER_B",
    "CAR_BUMPER_F",
    "CAR_WING",
    "CAR_EXHAUSTPIPE",
    "CAR_ANTENNA_B",
    "CAR_ANTENNA_F",
    "CAR_ANTENNA_M",
    "CAR_INTAKE",
    "CAR_ROOT",
];

/// The parsed file: identical to `lsp::parse` of the retail `Misc/prime.lsp`
/// (blank lines and the `NULL_PPTOKEN` separators carry no meaning past the
/// tokeniser; the order of every name does).
pub fn nodes() -> Vec<Node> {
    let solid = |name: &str| {
        Node::List(vec![Node::Quoted("Solid".to_owned()), Node::List(vec![Node::Quoted(name.to_owned())])])
    };
    // The definitions in their own list: `DefManager ( ...solids... Car )`.
    let mut inner: Vec<Node> = Vec::new();
    inner.extend(SCENERY.iter().map(|n| solid(n)));
    let mut rest = CAR.iter().peekable();
    while let Some(name) = rest.next() {
        if rest.peek().is_some() {
            inner.push(Node::Atom("NULL_PPTOKEN".to_owned()));
        }
        inner.push(solid(name));
    }
    // ("Car" ("CAR_ROOT" ("W1" ("W1")) NULL_PPTOKEN ... ("W16" ("W16")) NULL_PPTOKEN)):
    // no separator between `CAR_ROOT` and the first pair, one after every pair.
    let mut car: Vec<Node> = vec![Node::Quoted(CAR[CAR.len() - 1].to_owned())];
    for name in &CAR[..CAR.len() - 1] {
        car.push(Node::List(vec![
            Node::Quoted((*name).to_owned()),
            Node::List(vec![Node::Quoted((*name).to_owned())]),
        ]));
        car.push(Node::Atom("NULL_PPTOKEN".to_owned()));
    }
    inner.push(Node::List(vec![Node::Quoted("Car".to_owned()), Node::List(car)]));
    let items: Vec<Node> =
        vec![Node::Quoted("PhysicsEngine".to_owned()), Node::Atom("DefManager".to_owned()), Node::List(inner)];
    vec![Node::List(vec![Node::List(items)])]
}

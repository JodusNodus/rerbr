//! Roadside props a driver reads the road by, drawn as flat-colour parts (no textures): village name boards, give-way and stop
//! signs, benches, waste baskets, post boxes and bollards from OSM nodes (`osm::fetch_furniture`), red and white chevron boards
//! from a short list read off the onboard video (`--props`), and lamp heads on the LiDAR's poles inside villages.
//! Hand lists read off the video (`--props` file) add warning, regulatory and direction signs, marker posts, lamp posts and log stacks.
//! Round bales (silage in white, green or black wrap, or straw) stand in rows or pyramids; the video shows no anti-cut furniture,
//! so none is generated (`notes/track-maker.md`): a rally's own (people, boards, barriers) comes from the edits (`rally`).
//! A prop stands at least [`CLEARANCE`] m outside the paved strip (one mapped on the road is moved out, one deeper than 2 m
//! in is dropped); its post, bench, box or basket collides on the ground surface id, a board does not (it is above a bumper).
use crate::barriers::settle;
use crate::deck::{quad, P};
use crate::lines::tube;
use crate::osm::{Furniture, Node};
use crate::poles::Pole;
use crate::propmodel;
use crate::rally::Item;
use crate::signfaces::SignFaces;
use crate::wear;
use rbr_btb_writer::geometry::Triangle;

/// A prop stands at least this far (m) outside the paved strip.
pub const CLEARANCE: f64 = 1.0;
/// A pole is given a lamp when this many buildings stand within [`VILLAGE`] m of it.
const BUILDINGS: usize = 4;
const VILLAGE: f64 = 35.;
/// ... and it stands within this distance (m) of the road.
const LAMP_REACH: f64 = 15.;
const UV: [[f32; 2]; 4] = [[0.5, 0.5]; 4];
/// A round bale's diameter and length (m).
const BALE: f64 = 1.2;

/// A prop to place.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub kind: Kind,
    pub e: f64,
    pub n: f64,
    /// The direction the front looks along, else back along the road.
    pub face: Option<[f64; 2]>,
    /// Stands exactly at `(e, n)`, not moved off the paved strip nor dropped for being on it (a hand-placed prop, `edits`).
    pub exact: bool,
}

/// What `--props` asks for: the mapped nodes, the chevron boards as `(route distance m, the driver turns right)` and the
/// hand-listed items.
#[derive(Default)]
pub struct Input {
    pub nodes: Vec<Node>,
    pub chevrons: Vec<(f64, bool)>,
    pub listed: Vec<Listed>,
}

/// A hand-listed prop: at route distance `s` m, on the driver's right or left, `off` m beyond the paved strip (at least
/// [`CLEARANCE`]), facing the driver (a log stack faces the road).
#[derive(Clone, Copy, Debug)]
pub struct Listed {
    pub s: f64,
    pub right: bool,
    pub off: f64,
    pub kind: Kind,
}

/// Library models standing in for procedural parts when the props index has them (the opt-in): ids and the scale
/// a listed item takes.
pub mod library {
    /// Log stacks (the hand lists' `logs`).
    pub const LOGS: &str = "sketchfab/log_pile_game_ready_2k_pbr";
    /// The model's length (m), for the scale of a listed stack.
    pub const LOGS_LEN: f64 = 2.6;
    /// Marker posts (the hand lists' `markers`).
    pub const MARKER: &str = "sketchfab/traffic__delineator__post_02";
    /// The model is 1.55 m with its base: this scale makes a 1 m post.
    pub const MARKER_SCALE: f64 = 0.65;
    /// Wrapped round bales, standing on end and lying (ReRBR's own, `scripts/track-maker/bale-wrapped.py`).
    pub const WRAPPED_BALES: [&str; 6] = [
        "rerbr/bale_wrapped_white",
        "rerbr/bale_wrapped_white_lying",
        "rerbr/bale_wrapped_green",
        "rerbr/bale_wrapped_green_lying",
        "rerbr/bale_wrapped_black",
        "rerbr/bale_wrapped_black_lying",
    ];
    /// The models are 1.25 m across: this scale makes the 1.2 m bale the stacks are laid out for.
    pub const BALE_SCALE: f64 = 0.96;

    /// The model of a `wrap` bale, lying or on end; `None` for straw.
    pub fn wrapped_bale(wrap: super::Wrap, lying: bool) -> Option<&'static str> {
        let k = match wrap {
            super::Wrap::White => 0,
            super::Wrap::Green => 2,
            super::Wrap::Black => 4,
            super::Wrap::Straw => return None,
        };
        Some(WRAPPED_BALES[k + usize::from(lying)])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Triangle,
    Diamond,
    Round,
    Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    White,
    Blue,
    Yellow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    None,
    /// An upright bar and a dot (exclamation mark, a speed or weight figure).
    Bar,
    /// A diagonal stripe (a bend).
    Slash,
    /// No parking: a red rim and one red stripe from the top left to the bottom right (on a blue round plate).
    NoParking,
}

/// A Belgian sign face from `signs-be/` (`--sign-faces`): the SVG's code. The plate keeps its procedural shape and
/// gains the rasterised face in place of the flat colours; without the faces (or without a code) it stays flat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignCode {
    A1a,
    A1b,
    A3,
    A51,
    B1,
    B5,
    B9,
    C43_70,
}

impl SignCode {
    pub fn as_str(self) -> &'static str {
        match self {
            SignCode::A1a => "A1a",
            SignCode::A1b => "A1b",
            SignCode::A3 => "A3",
            SignCode::A51 => "A51",
            SignCode::B1 => "B1",
            SignCode::B5 => "B5",
            SignCode::B9 => "B9",
            SignCode::C43_70 => "C43_70",
        }
    }

    pub fn parse(text: &str) -> Option<SignCode> {
        Some(match text {
            "A1a" => SignCode::A1a,
            "A1b" => SignCode::A1b,
            "A3" => SignCode::A3,
            "A51" => SignCode::A51,
            "B1" => SignCode::B1,
            "B5" => SignCode::B5,
            "B9" => SignCode::B9,
            "C43_70" => SignCode::C43_70,
            _ => return None,
        })
    }
}

/// A sign plate on a post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sign {
    pub shape: Shape,
    pub tint: Tint,
    pub symbol: Symbol,
    pub code: Option<SignCode>,
}

fn item(v: &serde_json::Value, kind: Kind) -> Result<Listed, String> {
    let s = v["s"].as_f64().ok_or("--props: an item needs \"s\"")?;
    let right = match v["side"].as_str() {
        Some("right") => true,
        Some("left") => false,
        _ => return Err(format!("--props: the item at {s} needs \"side\": \"left\" or \"right\"")),
    };
    Ok(Listed { s, right, off: v["off"].as_f64().unwrap_or(CLEARANCE).max(CLEARANCE), kind })
}

/// The chevrons and the other hand-listed items of a `--props` file (no nodes): `chevrons` (`s`, `turn`), `signs` (`s`, `side`, `off`,
/// `kind` warning|diamond|round|rect, `plate` white|blue|yellow, `symbol` bend|bar|none), `markers` (`from`, `to`, `side`,
/// `spacing`, `off`), `lamps`, `logs` (`len` m along the road) and `bales` (`count`, `layout` row|pyramid, `wrap` white|green|black|straw).
/// An unknown sign `code` is not an error: the sign keeps its listed shape, plate and symbol without a face, and a
/// warning names the code and its `s` (an unknown code once failed the whole build).
pub fn parse(json: &serde_json::Value) -> Result<(Input, Vec<String>), String> {
    let list = |k: &str| json[k].as_array().into_iter().flatten();
    let mut warnings = Vec::new();
    let mut chevrons = Vec::new();
    for c in list("chevrons") {
        let s = c["s"].as_f64().ok_or("--props: a chevron needs \"s\"")?;
        chevrons.push((s, c["turn"].as_str() == Some("right")));
    }
    let mut out = Vec::new();
    for v in list("signs") {
        let shape = match v["kind"].as_str() {
            Some("warning") => Shape::Triangle,
            Some("diamond") => Shape::Diamond,
            Some("round") => Shape::Round,
            _ => Shape::Rect,
        };
        let tint = match v["plate"].as_str() {
            Some("blue") => Tint::Blue,
            Some("yellow") => Tint::Yellow,
            _ => Tint::White,
        };
        let symbol = match v["symbol"].as_str() {
            Some("bend") => Symbol::Slash,
            Some("none") => Symbol::None,
            Some(_) => Symbol::Bar,
            None if shape == Shape::Triangle || shape == Shape::Diamond => Symbol::Bar,
            None => Symbol::None,
        };
        let code = v["code"].as_str().and_then(SignCode::parse);
        if code.is_none() {
            if let Some(got) = v.get("code") {
                warnings.push(format!(
                    "--props: unknown sign code {got} at s {}, drawing its plain plate",
                    v["s"].as_f64().map_or("?".to_owned(), |s| format!("{s}"))
                ));
            }
        }
        out.push(item(v, Kind::Sign(Sign { shape, tint, symbol, code }))?);
    }
    for v in list("markers") {
        let (from, to) =
            (v["from"].as_f64().ok_or("--props: a marker run needs \"from\"")?, v["to"].as_f64().unwrap_or(0.));
        let step = v["spacing"].as_f64().unwrap_or(10.).max(2.);
        let mut s = from;
        while s <= to {
            out.push(item(&serde_json::json!({"s": s, "side": v["side"], "off": v["off"]}), Kind::Marker)?);
            s += step;
        }
    }
    for v in list("lamps") {
        out.push(item(v, Kind::LampPost)?);
    }
    for v in list("bales") {
        let wrap = match v["wrap"].as_str() {
            Some("green") => Wrap::Green,
            Some("black") => Wrap::Black,
            Some("straw") => Wrap::Straw,
            _ => Wrap::White,
        };
        let count = v["count"].as_f64().unwrap_or(1.).clamp(1., 40.) as u8;
        out.push(item(v, Kind::Bales(Bales { count, pyramid: v["layout"].as_str() == Some("pyramid"), wrap }))?);
    }
    for v in list("logs") {
        let len = v["len"].as_f64().unwrap_or(4.).clamp(1., 12.).round() as u8;
        out.push(item(v, Kind::Logs(len))?);
    }
    Ok((Input { nodes: Vec::new(), chevrons, listed: out }, warnings))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Furniture(Furniture),
    /// A chevron board whose arrow points to the driver's right (`true`) or left.
    Chevron(bool),
    Sign(Sign),
    /// A white marker post 1 m tall with a black band and a reflector.
    Marker,
    /// A slim 6 m pole with a lamp head reaching over the road.
    LampPost,
    /// A stack of logs of this length (m) along the road, its cut ends towards the road.
    Logs(u8),
    /// A stack of round bales.
    Bales(Bales),
    /// A rally's furniture or people (an edits model id under `rally/`).
    Rally(crate::rally::Item),
}

/// What wraps a round bale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    White,
    Green,
    Black,
    Straw,
}

/// A stack of 1.2 m round bales: `count` of them standing on end in a row along the road, or lying in a pyramid (rows of one fewer
/// each, axes towards the road).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bales {
    pub count: u8,
    pub pyramid: bool,
    pub wrap: Wrap,
}

/// The drawn faces by colour and the collision faces.
#[derive(Default)]
pub struct Drawn {
    pub white: Vec<Triangle>,
    pub red: Vec<Triangle>,
    pub black: Vec<Triangle>,
    pub steel: Vec<Triangle>,
    pub wood: Vec<Triangle>,
    pub blue: Vec<Triangle>,
    pub yellow: Vec<Triangle>,
    /// Log bark, and the cut ends.
    pub log: Vec<Triangle>,
    pub end: Vec<Triangle>,
    /// Bale wrap by [`Wrap`] (white, green, black, straw), and the darker end faces.
    pub bale: [Vec<Triangle>; 4],
    pub bale_end: [Vec<Triangle>; 4],
    /// Orange boards.
    pub orange: Vec<Triangle>,
    /// People, their UVs picking colours from [`crate::rally::PALETTE`].
    pub people: Vec<Triangle>,
    /// How many figures `people` holds.
    pub figures: usize,
    /// The people the renderer stands its figures in for (`crowd.json`).
    pub crowd: Vec<crate::rally::Figure>,
    pub collision: Vec<Triangle>,
    /// The props placed, and the lamps.
    pub placed: Vec<Kind>,
    /// The hand-placed ones among them ([`Spec::exact`]).
    pub placed_exact: Vec<Kind>,
    /// Whether each of [`Drawn::placed`] is hand-placed ([`Spec::exact`]), for the objects dump.
    pub exact: Vec<bool>,
    /// Where each of [`Drawn::placed`] stands (map e, n, after the move off the paved strip) and the compass heading
    /// its front faces, for the objects dump (the map reads them, an agent feeds them to an edit).
    pub placed_pos: Vec<[f64; 2]>,
    pub placed_yaw: Vec<f64>,
    pub lamps: usize,
    /// Where each lamp head stands (the pole's map e, n), for the dump.
    pub lamp_pos: Vec<[f64; 2]>,
    /// Generated props and lamp poles the edits' discs dropped.
    pub dropped: usize,
    /// The parked cars' middles, so the next keeps off them ([`crate::rally`]).
    pub parked: Vec<[f64; 2]>,
    /// Sign faces by code (`--sign-faces`): one textured piece each, drawn instead of the flat plate.
    pub pieces: Vec<propmodel::Piece>,
    /// Library models drawn in place of procedural parts ([`Context::wrapped_bales`]); their colliders stay here.
    pub models: Vec<propmodel::Placed>,
}

/// What the props stand on: `ground(e, n)` the height, `clear` the distance outside the paved strip, `reach` the distance to
/// the driveline, `travel` the unit direction of travel at a point, `wall` the collision surface id.
pub struct Context<'a> {
    pub ground: &'a dyn Fn(f64, f64) -> Option<f64>,
    pub clear: &'a dyn Fn(f64, f64) -> f64,
    pub reach: &'a dyn Fn(f64, f64) -> f64,
    pub travel: &'a dyn Fn(f64, f64) -> [f64; 2],
    pub wall: u32,
    /// Belgian sign faces (`--sign-faces`), `None` for flat plates.
    pub faces: Option<&'a SignFaces>,
    /// The lines of the edits' rally tapes and nets, which people stand behind.
    pub tapes: &'a [Vec<[f64; 2]>],
    /// Where nobody can stand: in a building, a hedge or shrub, against a tree's trunk.
    pub blocked: &'a dyn Fn(f64, f64) -> bool,
    /// The stage's own rally pictures (`--rally-art DIR`: `banner.png`, 4:1), `None` for the drawn ones.
    pub rally_art: Option<&'a std::path::Path>,
    /// Marshals, photographers and small crowds as the renderer's figures (`crowd.json`), not drawn
    /// ([`crate::rally::Item::figures`]; `--rally-people figures`).
    pub rally_figures: bool,
    /// The props library holds the wrapped round bales ([`library::wrapped_bale`]): wrapped bales are drawn as those
    /// models ([`Drawn::models`]), straw ones as before.
    pub wrapped_bales: bool,
}

/// Every drawn list of `d` (not the collision or the textured pieces): the flat-coloured props.
fn drawn_lists(d: &mut Drawn) -> Vec<&mut Vec<Triangle>> {
    let Drawn { white, red, black, steel, wood, blue, yellow, log, end, bale, bale_end, orange, .. } = d;
    let mut lists = vec![white, red, black, steel, wood, blue, yellow, log, end, orange];
    lists.extend(bale.iter_mut());
    lists.extend(bale_end.iter_mut());
    lists
}

/// The triangles of the textured piece `key`, made with `picture` at its first use.
pub(crate) fn textured<'a>(
    d: &'a mut Drawn,
    key: &str,
    picture: impl FnOnce() -> rbr_image::Image,
) -> &'a mut Vec<Triangle> {
    let at = d.pieces.iter().position(|q| q.key == key).unwrap_or_else(|| {
        d.pieces.push(propmodel::Piece {
            key: key.to_owned(),
            texture: picture(),
            alpha: false,
            triangles: Vec::new(),
        });
        d.pieces.len() - 1
    });
    &mut d.pieces[at].triangles
}

/// Wear for the prop just drawn (the triangles of each drawn list from `before`): tilted a little about its foot `p`,
/// sunk into the ground and given a tone, all from a hash of its place. The collision, drawn first and kept apart,
/// stays as it was; a prop that collides tilts at most 1.5 degrees and sinks at most 3 cm.
fn weather(d: &mut Drawn, before: &[usize], pieces: &[usize], p: P, near: bool) {
    let seed = wear::place_seed(p[0], p[1]);
    let deg = (0.3 + if near { 1.2 } else { 2.2 }) * wear::hash(seed, 31);
    let (theta, dir) = (deg.to_radians(), wear::hash(seed, 32) * std::f64::consts::TAU);
    let axis = [dir.cos(), dir.sin(), 0.];
    let (sin, cos) = theta.sin_cos();
    let sink = 0.03 * wear::hash(seed, 33);
    let tone = (wear::hash(seed, 34) * wear::JITTER_TONES as f64) as usize % wear::JITTER_TONES;
    let turn = |v: [f64; 3]| {
        // Rodrigues' rotation of `v` about the horizontal `axis` by `theta`.
        let dot = axis[0] * v[0] + axis[1] * v[1];
        let cross = [axis[1] * v[2], -axis[0] * v[2], axis[0] * v[1] - axis[1] * v[0]];
        [0, 1, 2].map(|k| v[k] * cos + cross[k] * sin + axis[k] * dot * (1. - cos))
    };
    let lean = |list: &mut [Triangle]| {
        for t in list {
            for q in &mut t.pos {
                let r = turn([q[0] - p[0], q[1] - p[1], q[2] - p[2]]);
                *q = [p[0] + r[0], p[1] + r[1], p[2] + r[2] - sink];
            }
            t.normal = t.normal.map(|n| turn(n.map(f64::from)).map(|v| v as f32));
        }
    };
    for (list, &from) in drawn_lists(d).into_iter().zip(before) {
        lean(&mut list[from..]);
        wear::retone(&mut list[from..], tone, wear::JITTER_TONES);
    }
    // Its pictures lean with it (a board's face stood upright in front of its leaning back: the back showed through,
    // Theux's start, the right board); they keep their own colours.
    for (k, piece) in d.pieces.iter_mut().enumerate() {
        lean(&mut piece.triangles[pieces.get(k).copied().unwrap_or(0)..]);
    }
}

/// The specs of the mapped nodes.
pub fn specs(nodes: &[Node]) -> Vec<Spec> {
    nodes.iter().map(|n| Spec { kind: Kind::Furniture(n.kind), e: n.e, n: n.n, face: None, exact: false }).collect()
}

pub(crate) fn lift(p: P, d: [f64; 2], k: f64, z: f64) -> P {
    [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + z]
}

/// A front-facing rectangle `x0..x1` (to the viewer's right) by `y0..y1` (up) over `foot`, `off` m towards the viewer.
pub(crate) fn board(out: &mut Vec<Triangle>, foot: P, r: [f64; 2], f: [f64; 2], x: [f64; 2], y: [f64; 2], off: f64) {
    poly(out, foot, r, f, &[[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]], off);
}

/// A convex polygon (viewer's right, up) over `foot`, fanned, its front towards `f`.
pub(crate) fn poly(out: &mut Vec<Triangle>, foot: P, r: [f64; 2], f: [f64; 2], pts: &[[f64; 2]], off: f64) {
    let at = |q: [f64; 2]| {
        let base = lift(foot, f, off, q[1]);
        [base[0] + r[0] * q[0], base[1] + r[1] * q[0], base[2]]
    };
    let normal = [f[0], f[1], 0.];
    for i in 1..pts.len() - 1 {
        let c = [at(pts[0]), at(pts[i]), at(pts[i + 1])];
        let flat = quad([c[0], c[1], c[2], c[2]], UV, normal, None)[0];
        out.push(flat);
    }
}

pub(crate) fn cuboid(
    out: &mut Vec<Triangle>,
    foot: P,
    r: [f64; 2],
    f: [f64; 2],
    half: [f64; 2],
    top: f64,
    material: Option<u32>,
) {
    let c = |sx: f64, sy: f64, z: f64| {
        [
            foot[0] + r[0] * half[0] * sx + f[0] * half[1] * sy,
            foot[1] + r[1] * half[0] * sx + f[1] * half[1] * sy,
            foot[2] + z,
        ]
    };
    let ring = |z: f64| [c(-1., -1., z), c(1., -1., z), c(1., 1., z), c(-1., 1., z)];
    let (lo, hi) = (ring(-0.1), ring(top));
    for i in 0..4 {
        let j = (i + 1) % 4;
        let mid = [(lo[i][0] + lo[j][0]) / 2. - foot[0], (lo[i][1] + lo[j][1]) / 2. - foot[1], 0.];
        out.extend(quad([lo[i], lo[j], hi[j], hi[i]], UV, mid, material));
    }
    out.extend(quad(hi, UV, [0., 0., 1.], material));
}

pub(crate) fn post(out: &mut Vec<Triangle>, foot: P, height: f64, radius: f64, material: Option<u32>) {
    tube(
        out,
        [foot[0], foot[1], foot[2] - 0.15],
        [foot[0], foot[1], foot[2] + height],
        radius,
        radius,
        4,
        material.is_some(),
        material,
    );
}

/// A regular polygon of `sides` and `radius` about `(0, 0)`, the first corner up.
fn ngon(sides: usize, radius: f64) -> Vec<[f64; 2]> {
    (0..sides)
        .map(|i| {
            let a = std::f64::consts::TAU * (i as f64 + 0.5) / sides as f64;
            [radius * a.sin(), radius * a.cos()]
        })
        .collect()
}

fn centre(pts: &[[f64; 2]], at: [f64; 2], scale: f64) -> Vec<[f64; 2]> {
    pts.iter().map(|p| [at[0] + p[0] * scale, at[1] + p[1] * scale]).collect()
}

/// A sign plate on a post `high` m tall: the caller draws the front; the back is grey steel of the front's `outline`
/// (viewer's right, up, as seen from the front). A square back behind a round or triangular plate read from behind as
/// a blank white board (Chevron route 1.5 km).
fn plate(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], outline: &[[f64; 2]], high: f64, collide: Option<u32>) {
    post(&mut d.steel, p, high, 0.035, None);
    if let Some(m) = collide {
        post(&mut d.collision, p, high, 0.06, Some(m));
    }
    let back = [-f[0], -f[1]];
    let ry = [-r[0], -r[1]];
    // Seen from behind the viewer's right is the front's left: mirrored, and reversed to keep the fan's turn.
    let mirrored: Vec<[f64; 2]> = outline.iter().rev().map(|q| [-q[0], q[1]]).collect();
    poly(&mut d.steel, p, ry, back, &mirrored, 0.045);
}

/// The rectangle `x` by `y` as an outline (viewer's right, up).
fn rect(x: [f64; 2], y: [f64; 2]) -> [[f64; 2]; 4] {
    [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]
}

fn furniture(d: &mut Drawn, kind: Furniture, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>, ctx: &Context) {
    match kind {
        Furniture::CityLimit => {
            let h = [0.45, 0.3];
            let y = [2.3 - 2. * h[1], 2.3];
            plate(d, p, r, f, &rect([-h[0], h[0]], y), 2.3, wall);
            board(&mut d.black, p, r, f, [-h[0], h[0]], y, 0.05);
            board(&mut d.white, p, r, f, [-h[0] + 0.04, h[0] - 0.04], [y[0] + 0.04, y[1] - 0.04], 0.055);
            // The name, as the dark lines of its letters (no font here): a long line over a shorter one, so the board
            // is not a blank white plate.
            let mid = y[0] + h[1];
            board(&mut d.black, p, r, f, [-0.3, 0.3], [mid + 0.02, mid + 0.14], 0.06);
            board(&mut d.black, p, r, f, [-0.2, 0.2], [mid - 0.14, mid - 0.04], 0.06);
        }
        Furniture::GiveWay => {
            let tri = |s: f64, y: f64| centre(&[[-0.5, 0.29], [0.5, 0.29], [0., -0.58]], [0., y], s);
            plate(d, p, r, f, &tri(0.9, 1.9), 2.2, wall);
            if let Some((code, texture)) = face_of(ctx, Some(SignCode::B1)) {
                face_poly(d, (code, &texture), p, r, f, &tri(0.9, 1.9), [-0.45, 1.378, 0.45, 2.161]);
            } else {
                poly(&mut d.red, p, r, f, &tri(0.9, 1.9), 0.05);
                poly(&mut d.white, p, r, f, &tri(0.5, 1.95), 0.055);
            }
        }
        Furniture::Stop => {
            let oct = ngon(8, 0.45);
            plate(d, p, r, f, &centre(&oct, [0., 1.8], 1.), 2.2, wall);
            if let Some((code, texture)) = face_of(ctx, Some(SignCode::B5)) {
                face_poly(d, (code, &texture), p, r, f, &centre(&oct, [0., 1.8], 1.), [-0.45, 1.35, 0.45, 2.25]);
            } else {
                poly(&mut d.red, p, r, f, &centre(&oct, [0., 1.8], 1.), 0.05);
                board(&mut d.white, p, r, f, [-0.28, 0.28], [1.75, 1.85], 0.055);
            }
        }
        Furniture::Bench => {
            cuboid(&mut d.wood, p, r, f, [0.8, 0.22], 0.45, None);
            cuboid(&mut d.wood, lift(p, f, -0.2, 0.), r, f, [0.8, 0.03], 0.9, None);
            if let Some(m) = wall {
                cuboid(&mut d.collision, p, r, f, [0.8, 0.25], 0.9, Some(m));
            }
        }
        Furniture::WasteBasket => {
            post(&mut d.steel, p, 0.9, 0.2, None);
            if let Some(m) = wall {
                post(&mut d.collision, p, 0.9, 0.2, Some(m));
            }
        }
        Furniture::PostBox => {
            cuboid(&mut d.red, p, r, f, [0.2, 0.2], 1.1, None);
            if let Some(m) = wall {
                cuboid(&mut d.collision, p, r, f, [0.2, 0.2], 1.1, Some(m));
            }
        }
        Furniture::Bollard => {
            post(&mut d.white, p, 0.9, 0.08, None);
            if let Some(m) = wall {
                post(&mut d.collision, p, 0.9, 0.08, Some(m));
            }
        }
    }
}

/// A chevron board on two posts: a red 0.8 x 0.5 m plate, a white arrow on it pointing to the viewer's right (or left).
fn chevron(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], right: bool, wall: Option<u32>) {
    for x in [-0.28, 0.28] {
        let foot = [p[0] + r[0] * x, p[1] + r[1] * x, p[2]];
        post(&mut d.steel, foot, 1.5, 0.03, None);
        if let Some(m) = wall {
            post(&mut d.collision, foot, 1.5, 0.05, Some(m));
        }
    }
    let (x, y) = ([-0.4, 0.4], [0.9, 1.4]);
    board(&mut d.white, p, r, f, [x[0] - 0.03, x[1] + 0.03], [y[0] - 0.03, y[1] + 0.03], 0.04);
    board(&mut d.red, p, r, f, x, y, 0.045);
    let s = if right { 1. } else { -1. };
    let (tip, back, mid, half) = (0.2 * s, -0.2 * s, 1.15, 0.2);
    let arm =
        |sy: f64| [[back, mid + sy * half], [tip, mid], [tip - 0.09 * s, mid], [back - 0.09 * s, mid + sy * half]];
    for sy in [1., -1.] {
        let mut a = arm(sy);
        if !right {
            a.reverse();
        }
        poly(&mut d.white, p, r, f, &a, 0.05);
    }
}

const PLATE_HIGH: f64 = 2.1;

/// The plate's textured face: `pts` (viewer right, up) with the rasterised SVG, `bbox` the plate's box mapping to the
/// face's square (u right, v = 0 at the top). The SVG carries its own rim and symbol, so the flat plate stays unpainted.
fn face_poly(
    d: &mut Drawn,
    face: (SignCode, &crate::signfaces::Face),
    p: P,
    r: [f64; 2],
    f: [f64; 2],
    pts: &[[f64; 2]],
    bbox: [f64; 4],
) {
    let (code, texture) = face;
    let key = format!("signface_{}", code.as_str());
    let piece = match d.pieces.iter_mut().find(|q| q.key == key) {
        Some(q) => q,
        None => {
            d.pieces.push(propmodel::Piece {
                key: key.clone(),
                texture: texture.clone(),
                alpha: true,
                triangles: Vec::new(),
            });
            d.pieces.last_mut().unwrap()
        }
    };
    let [x0, y0, x1, y1] = bbox;
    let at = |q: [f64; 2]| {
        let base = lift(p, f, 0.05, q[1]);
        let pos = [base[0] + r[0] * q[0], base[1] + r[1] * q[0], base[2]];
        let uv = [((q[0] - x0) / (x1 - x0)) as f32, ((y1 - q[1]) / (y1 - y0)) as f32];
        (pos, uv)
    };
    let normal = [f[0] as f32, f[1] as f32, 0.];
    for i in 1..pts.len() - 1 {
        let [(a, au), (b, bu), (c, cu)] = [at(pts[0]), at(pts[i]), at(pts[i + 1])];
        piece.triangles.push(Triangle { pos: [a, b, c], uv: [au, bu, cu], normal: [normal; 3], material: None });
    }
}

/// The face for `code` (`--sign-faces`), `None` without the flag or the file.
fn face_of(ctx: &Context, code: Option<SignCode>) -> Option<(SignCode, crate::signfaces::Face)> {
    let faces = ctx.faces?;
    let code = code?;
    Some((code, faces.get(code)?))
}

/// A sign plate: the front is a rimmed shape (red for a triangle or round plate, black otherwise) filled white or in the
/// plate's tint, with the symbol on it, over a grey back. With a `--sign-faces` face the plate keeps its back and post
/// and the shape carries the rasterised SVG instead.
fn sign(d: &mut Drawn, s: Sign, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>, ctx: &Context) {
    let c = [0., PLATE_HIGH - 0.45];
    let (half, red) = match s.shape {
        Shape::Triangle => ([0.45, 0.4], true),
        Shape::Diamond | Shape::Rect => ([0.4, 0.4], false),
        Shape::Round => ([0.32, 0.32], true),
    };
    let pts = |scale: f64| -> Vec<[f64; 2]> {
        match s.shape {
            Shape::Triangle => centre(&[[-0.5, -0.29], [0.5, -0.29], [0., 0.58]], c, 0.9 * scale),
            Shape::Diamond => centre(&[[0., 0.5], [0.5, 0.], [0., -0.5], [-0.5, 0.]], c, 0.85 * scale),
            Shape::Round => centre(&ngon(12, 0.32), c, scale),
            Shape::Rect => centre(&[[-0.35, -0.25], [0.35, -0.25], [0.35, 0.25], [-0.35, 0.25]], c, scale),
        }
    };
    plate(d, p, r, f, &pts(1.), PLATE_HIGH, wall);
    if let Some((code, texture)) = face_of(ctx, s.code) {
        let bbox = [-half[0], PLATE_HIGH - 2. * (half[1] + 0.05), half[0], PLATE_HIGH];
        face_poly(d, (code, &texture), p, r, f, &pts(1.), bbox);
        return;
    }
    let white_fill = s.shape == Shape::Triangle || (s.shape == Shape::Round && s.tint == Tint::White);
    // A blue round plate has a white rim, a no-parking plate a red one.
    let rim = if red && (white_fill || s.symbol == Symbol::NoParking) {
        &mut d.red
    } else if red {
        &mut d.white
    } else {
        &mut d.black
    };
    poly(rim, p, r, f, &pts(1.), 0.05);
    let tint = if white_fill { Tint::White } else { s.tint };
    let fill = match tint {
        Tint::White => &mut d.white,
        Tint::Blue => &mut d.blue,
        Tint::Yellow => &mut d.yellow,
    };
    poly(fill, p, r, f, &pts(if s.shape == Shape::Triangle { 0.62 } else { 0.8 }), 0.055);
    let q = if s.shape == Shape::Triangle { [0., c[1] - 0.04] } else { c };
    match s.symbol {
        Symbol::None => {}
        Symbol::Bar => {
            board(&mut d.black, p, r, f, [q[0] - 0.03, q[0] + 0.03], [q[1] - 0.02, q[1] + 0.16], 0.06);
            board(&mut d.black, p, r, f, [q[0] - 0.03, q[0] + 0.03], [q[1] - 0.11, q[1] - 0.05], 0.06);
        }
        Symbol::Slash => {
            let a = [
                [q[0] - 0.14, q[1] - 0.1],
                [q[0] - 0.07, q[1] - 0.12],
                [q[0] + 0.15, q[1] + 0.1],
                [q[0] + 0.08, q[1] + 0.12],
            ];
            poly(&mut d.black, p, r, f, &a, 0.06);
        }
        Symbol::NoParking => {
            // Across the plate's fill (radius 0.256 on a round plate), as seen from the front.
            let (e, w) = (0.17, 0.035);
            let a = [
                [q[0] - e - w, q[1] + e - w],
                [q[0] + e - w, q[1] - e - w],
                [q[0] + e + w, q[1] - e + w],
                [q[0] - e + w, q[1] + e + w],
            ];
            poly(&mut d.red, p, r, f, &a, 0.06);
        }
    }
}

fn marker(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>) {
    cuboid(&mut d.white, p, r, f, [0.06, 0.04], 1.0, None);
    board(&mut d.black, p, r, f, [-0.062, 0.062], [0.62, 0.76], 0.042);
    board(&mut d.red, p, r, f, [-0.03, 0.03], [0.66, 0.72], 0.044);
    if let Some(m) = wall {
        cuboid(&mut d.collision, p, r, f, [0.07, 0.05], 1.0, Some(m));
    }
}

/// A pole of 6 m with a 1.3 m arm towards `f` (the road) and a lamp head hanging at its end.
fn lamp_post(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>) {
    post(&mut d.steel, p, 6., 0.07, None);
    if let Some(m) = wall {
        post(&mut d.collision, p, 6., 0.1, Some(m));
    }
    let (a, b) = ([p[0], p[1], p[2] + 5.9], [p[0] + f[0] * 1.3, p[1] + f[1] * 1.3, p[2] + 6.05]);
    tube(&mut d.steel, a, b, 0.04, 0.03, 4, false, None);
    cuboid(&mut d.steel, [b[0], b[1], b[2] - 0.12], r, f, [0.13, 0.3], 0.1, None);
}

/// A log stack `len` m along the road, 2.5 m deep, 1.4 m high, its cut ends (rows of discs) on the face towards `f`.
fn logs(d: &mut Drawn, len: u8, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>) {
    let (half, depth) = (f64::from(len) / 2., 1.25);
    // `cuboid`'s second half-extent runs along `f`.
    cuboid(&mut d.log, p, r, f, [half, depth], 1.4, None);
    if let Some(m) = wall {
        cuboid(&mut d.collision, p, r, f, [half, depth], 1.4, Some(m));
    }
    let hex = ngon(6, 0.13);
    let cols = (f64::from(len) / 0.3).floor() as i32;
    for row in 0..4 {
        for col in 0..cols {
            let x = (f64::from(col) - f64::from(cols - 1) / 2.) * 0.3 + if row % 2 == 1 { 0.05 } else { -0.05 };
            poly(&mut d.end, p, r, f, &centre(&hex, [x, 0.17 + f64::from(row) * 0.33], 1.), depth + 0.01);
        }
    }
}

/// The `(along r, layer)` of each bale of a row, or a pyramid (base row `n` with `n(n+1)/2 >= count`, the top
/// rows filled last), with each one's layer.
fn bale_slots(b: Bales) -> Vec<(f64, usize)> {
    let count = usize::from(b.count);
    if !b.pyramid {
        return (0..count).map(|i| ((i as f64 - (count - 1) as f64 / 2.) * BALE, 0)).collect();
    }
    let base = (1..).find(|n| n * (n + 1) / 2 >= count).unwrap_or(1);
    let mut slots = Vec::new();
    for layer in 0..base {
        let n = base - layer;
        slots.extend((0..n).map(|i| ((i as f64 - (n - 1) as f64 / 2.) * BALE, layer)));
    }
    slots.truncate(count);
    slots
}

/// A stack of round bales around `p`, each settled on the ground under it (a bale on top rests on the row below). With
/// [`Context::wrapped_bales`] a wrapped bale is the library's model ([`Drawn::models`]), its collider still drawn here.
fn bales(d: &mut Drawn, b: Bales, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>, ctx: &Context) {
    let w = b.wrap as usize;
    // A pyramid's bales lie pointing at the road; a row's stand on their flat ends, as wrapped bales are set down in a
    // yard (lying in a row they read as rollers about to leave).
    let (axis, u, v) = if b.pyramid {
        ([f[0], f[1], 0.], [-f[1], f[0], 0.], [0., 0., 1.])
    } else {
        ([0., 0., 1.], [r[0], r[1], 0.], [f[0], f[1], 0.])
    };
    let model = library::wrapped_bale(b.wrap, b.pyramid).filter(|_| ctx.wrapped_bales);
    for (x, layer) in bale_slots(b) {
        let (e, n) = (p[0] + r[0] * x, p[1] + r[1] * x);
        // The layer above sits in the notch of the two below: 0.87 of a bale higher.
        let lift = layer as f64 * BALE * 0.866;
        let z = (ctx.ground)(e, n).unwrap_or(p[2]) - 0.05 + BALE / 2. + lift;
        let turn = wear::hash(wear::place_seed(e, n), 41);
        if let Some(id) = model {
            // A lying bale's axis points at the road; one on end is turned by its place, so no two show the same film.
            let yaw = f[0].atan2(f[1]).to_degrees() + if b.pyramid { 0. } else { 360. * turn };
            d.models.push(propmodel::Placed {
                lift,
                collides: false,
                ..propmodel::Placed::new(id, e, n, yaw, library::BALE_SCALE)
            });
        } else {
            let end = |k: f64| -> P { std::array::from_fn(|i| [e, n, z][i] + axis[i] * k * BALE / 2.) };
            let shape = crate::strawbale::round([e, n, z], axis, u, v, BALE / 2., BALE, turn);
            if b.wrap == Wrap::Straw {
                textured(d, "rally_straw_round", crate::rallyart::straw_round).extend(shape.side);
                textured(d, "rally_straw_end", crate::rallyart::straw_end).extend(shape.end);
            } else {
                // The film is one colour: the palette's texel, not the straw's picture.
                let flat = |t: Triangle| Triangle { uv: [UV[0]; 3], ..t };
                d.bale[w].extend(shape.side.into_iter().map(flat));
                d.bale_end[w].extend(shape.end.into_iter().map(flat));
                // The film's band seams: two thin rings in the end faces' darker tone, proud of the bale's bulges.
                for k in [-0.4, 0.4] {
                    let (a, c) = (end(k - 0.025), end(k + 0.025));
                    tube(&mut d.bale_end[w], a, c, BALE / 2. + 0.03, BALE / 2. + 0.03, 12, false, None);
                }
            }
        }
        if let Some(m) = wall {
            cuboid(&mut d.collision, [e, n, z - BALE / 2.], r, f, [BALE / 2., BALE / 2.], BALE, Some(m));
        }
    }
}

/// Half extents (across the front, along it) of a prop's footprint on the ground, metres.
fn half_extent(kind: Kind) -> [f64; 2] {
    match kind {
        Kind::Furniture(Furniture::Bench) => [0.8, 0.25],
        Kind::Furniture(Furniture::WasteBasket | Furniture::PostBox) => [0.2, 0.2],
        Kind::Furniture(Furniture::Bollard) => [0.08, 0.08],
        Kind::Furniture(_) | Kind::Sign(_) | Kind::LampPost => [0.1, 0.1],
        Kind::Chevron(_) => [0.4, 0.1],
        Kind::Marker => [0.07, 0.05],
        Kind::Logs(len) => [f64::from(len) / 2., 1.25],
        Kind::Rally(item) => item.half_extent(),
        Kind::Bales(b) => {
            let across = bale_slots(b).iter().map(|s| s.0.abs()).fold(0., f64::max);
            [across + BALE / 2., BALE / 2.]
        }
    }
}

/// The centre, corners and edge middles of a spec's footprint (its front towards `face`, else east).
pub fn footprint(s: &Spec) -> Vec<[f64; 2]> {
    let f = s.face.unwrap_or([1., 0.]);
    let r = [-f[1], f[0]];
    let h = half_extent(s.kind);
    let mut out = Vec::with_capacity(9);
    for sx in [-1., 0., 1.] {
        for sy in [-1., 0., 1.] {
            out.push([s.e + r[0] * h[0] * sx + f[0] * h[1] * sy, s.n + r[1] * h[0] * sx + f[1] * h[1] * sy]);
        }
    }
    out
}

/// A short name of a prop's kind, for messages.
pub fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Furniture(Furniture::CityLimit) => "village board",
        Kind::Furniture(Furniture::GiveWay) => "give way sign",
        Kind::Furniture(Furniture::Stop) => "stop sign",
        Kind::Furniture(Furniture::Bench) => "bench",
        Kind::Furniture(Furniture::WasteBasket) => "waste basket",
        Kind::Furniture(Furniture::PostBox) => "post box",
        Kind::Furniture(Furniture::Bollard) => "bollard",
        Kind::Chevron(_) => "chevron",
        Kind::Sign(_) => "sign",
        Kind::Marker => "marker post",
        Kind::LampPost => "lamp post",
        Kind::Logs(_) => "log stack",
        Kind::Bales(_) => "bale stack",
        Kind::Rally(item) => item.name(),
    }
}

/// `p` moved out of the paved strip to [`CLEARANCE`] m (the distance field is not a true one: a few steps), `None` when it
/// is too deep in or does not get there.
fn out_of_road(mut p: [f64; 2], clear: &dyn Fn(f64, f64) -> f64) -> Option<[f64; 2]> {
    for _ in 0..8 {
        if clear(p[0], p[1]) >= CLEARANCE - 0.05 {
            return Some(p);
        }
        p = settle(p, clear, CLEARANCE)?;
    }
    (clear(p[0], p[1]) >= CLEARANCE - 0.05).then_some(p)
}

/// The props of `specs` and the lamps on `poles` among `footprints` (building outlines).
pub fn build(specs: &[Spec], poles: &[Pole], footprints: &[Vec<[f64; 2]>], ctx: &Context) -> Drawn {
    let mut d = Drawn::default();
    for s in specs {
        let Some(q) = (if s.exact { Some([s.e, s.n]) } else { out_of_road([s.e, s.n], ctx.clear) }) else { continue };
        let Some(z) = (ctx.ground)(q[0], q[1]) else { continue };
        // The front looks at the driver; the viewer's right is then the driver's right.
        let f = s.face.unwrap_or_else(|| {
            let t = (ctx.travel)(q[0], q[1]);
            [-t[0], -t[1]]
        });
        let r = [-f[1], f[0]];
        let p = [q[0], q[1], z];
        let wall = ((ctx.reach)(q[0], q[1]) <= crate::lines::COLLIDE_REACH).then_some(ctx.wall);
        d.placed.push(s.kind);
        d.placed_pos.push([q[0], q[1]]);
        d.placed_yaw.push(f[0].atan2(f[1]).to_degrees());
        if s.exact {
            d.placed_exact.push(s.kind);
        }
        d.exact.push(s.exact);
        let before: Vec<usize> = drawn_lists(&mut d).iter().map(|l| l.len()).collect();
        let pieces: Vec<usize> = d.pieces.iter().map(|q| q.triangles.len()).collect();
        match s.kind {
            Kind::Furniture(k) => furniture(&mut d, k, p, r, f, wall, ctx),
            Kind::Chevron(right) => chevron(&mut d, p, r, f, right, wall),
            Kind::Sign(s) => sign(&mut d, s, p, r, f, wall, ctx),
            Kind::Marker => marker(&mut d, p, r, f, wall),
            Kind::LampPost => lamp_post(&mut d, p, r, f, wall),
            Kind::Logs(len) => logs(&mut d, len, p, r, f, wall),
            Kind::Bales(b) => bales(&mut d, b, p, r, f, wall, ctx),
            Kind::Rally(item) => {
                // Boards, posts and people never collide.
                let wall = wall.filter(|_| matches!(item, Item::WaterBarrier { .. } | Item::SquareBale | Item::Car));
                d.figures += crate::rally::draw(&mut d, item, p, r, f, wall, ctx);
                if item.people() || item == Item::Car {
                    // Each figure stands on its own ground, a car on the ground's slope: no tilt of the group.
                    continue;
                }
            }
        }
        weather(&mut d, &before, &pieces, p, wall.is_some());
    }
    let centroids: Vec<[f64; 2]> = footprints
        .iter()
        .filter(|f| !f.is_empty())
        .map(|f| {
            let k = f.len() as f64;
            [f.iter().map(|p| p[0]).sum::<f64>() / k, f.iter().map(|p| p[1]).sum::<f64>() / k]
        })
        .collect();
    for pole in poles.iter().filter(|p| (ctx.reach)(p.e, p.n) <= LAMP_REACH) {
        let houses = centroids.iter().filter(|c| (c[0] - pole.e).hypot(c[1] - pole.n) <= VILLAGE).count();
        let Some(z) = (ctx.ground)(pole.e, pole.n) else { continue };
        if houses < BUILDINGS || (ctx.clear)(pole.e, pole.n) < 0.5 {
            continue;
        }
        lamp_head(&mut d, pole, z, ctx);
    }
    d
}

/// The edits' lamps: a head on each of `poles` off the paved strip, wherever it stands.
pub fn hand_lamps(d: &mut Drawn, poles: &[Pole], ctx: &Context) {
    for pole in poles.iter().filter(|p| (ctx.clear)(p.e, p.n) >= 0.5) {
        if let Some(z) = (ctx.ground)(pole.e, pole.n) {
            lamp_head(d, pole, z, ctx);
        }
    }
}

/// An arm of 1.3 m from the top of `pole` (its foot at `z`) towards the road, a lamp box hanging at its end.
fn lamp_head(d: &mut Drawn, pole: &Pole, z: f64, ctx: &Context) {
    let t = (ctx.travel)(pole.e, pole.n);
    let side = {
        let g = [
            (ctx.clear)(pole.e + 0.5, pole.n) - (ctx.clear)(pole.e - 0.5, pole.n),
            (ctx.clear)(pole.e, pole.n + 0.5) - (ctx.clear)(pole.e, pole.n - 0.5),
        ];
        let l = g[0].hypot(g[1]).max(1e-9);
        [-g[0] / l, -g[1] / l]
    };
    let top = z + pole.height + 0.2 - 0.35;
    let (a, b) = ([pole.e, pole.n, top], [pole.e + side[0] * 1.3, pole.n + side[1] * 1.3, top + 0.15]);
    d.lamps += 1;
    d.lamp_pos.push([pole.e, pole.n]);
    tube(&mut d.steel, a, b, 0.04, 0.03, 4, false, None);
    cuboid(&mut d.steel, [b[0], b[1], b[2] - 0.12], [t[1], -t[0]], [-t[0], -t[1]], [0.14, 0.3], 0.1, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_: f64, _: f64) -> Option<f64> {
        Some(10.)
    }

    fn context<'a>(clear: &'a dyn Fn(f64, f64) -> f64, reach: &'a dyn Fn(f64, f64) -> f64) -> Context<'a> {
        Context {
            ground: &flat,
            clear,
            reach,
            travel: &|_, _| [1., 0.],
            wall: 7,
            faces: None,
            tapes: &[],
            blocked: &|_, _| false,
            rally_art: None,
            rally_figures: false,
            wrapped_bales: false,
        }
    }

    fn spec(kind: Furniture, e: f64, n: f64) -> Spec {
        Spec { kind: Kind::Furniture(kind), e, n, face: None, exact: false }
    }

    #[test]
    fn a_sign_on_the_road_is_moved_out_and_one_deep_in_is_left_out() {
        // The paved strip covers |n| < 3.
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let near = |_: f64, n: f64| n.abs();
        let ctx = context(&clear, &near);
        let kept = build(&[spec(Furniture::GiveWay, 0., 2.)], &[], &[], &ctx);
        assert!(!kept.red.is_empty() && !kept.collision.is_empty());
        assert!(kept.collision.iter().all(|t| t.pos.iter().all(|p| p[1].abs() >= 3.9)));
        let dropped = build(&[spec(Furniture::GiveWay, 0., 0.)], &[], &[], &ctx);
        assert!(dropped.red.is_empty() && dropped.collision.is_empty());
    }

    #[test]
    fn boards_do_not_collide_far_from_the_road_and_posts_do_near_it() {
        let clear = |_: f64, n: f64| n - 3.;
        let (near, far) = (|_: f64, n: f64| n, |_: f64, _: f64| 50.);
        let spec = [spec(Furniture::CityLimit, 0., 6.)];
        assert!(!build(&spec, &[], &[], &context(&clear, &near)).collision.is_empty());
        assert!(build(&spec, &[], &[], &context(&clear, &far)).collision.is_empty());
    }

    #[test]
    fn a_round_signs_back_is_a_round_steel_disc_facing_away() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let sign = Sign { shape: Shape::Round, tint: Tint::White, symbol: Symbol::None, code: None };
        let spec = Spec { kind: Kind::Sign(sign), e: 0., n: 8., face: Some([0., -1.]), exact: true };
        let d = build(&[spec], &[], &[], &context(&clear, &near));
        // The front looks south: the back is the steel facing north, a 12-gon fanned into 10 triangles.
        let back: Vec<&Triangle> = d.steel.iter().filter(|t| t.normal[0][1] > 0.9).collect();
        assert_eq!(back.len(), 10, "{}", back.len());
        let pts: Vec<[f64; 3]> = back.iter().flat_map(|t| t.pos).collect();
        // (the box's middle: the fan repeats its first corner)
        let mid = [0, 2].map(|k| {
            let (lo, hi) = pts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k])));
            (lo + hi) / 2.
        });
        // No corner of a square board (0.37 out at half 0.37): every point on the plate's rim of 0.32 m or inside.
        assert!(pts.iter().all(|p| (p[0] - mid[0]).hypot(p[2] - mid[1]) < 0.33));
        assert!(pts.iter().all(|p| p[1] > 8.));
    }

    #[test]
    fn a_no_parking_sign_is_blue_in_a_red_rim_with_a_red_stripe_down_to_the_right() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let sign = Sign { shape: Shape::Round, tint: Tint::Blue, symbol: Symbol::NoParking, code: None };
        // The front looks south at the driver: the viewer's right is east.
        let spec = Spec { kind: Kind::Sign(sign), e: 0., n: 8., face: Some([0., -1.]), exact: true };
        let d = build(&[spec], &[], &[], &context(&clear, &near));
        assert!(d.white.is_empty() && !d.blue.is_empty());
        // The rim (12 triangles) and the stripe (2) are red; the stripe falls to the east.
        assert_eq!(d.red.len(), 12, "{}", d.red.len());
        let stripe: Vec<[f64; 3]> = d.red[10..].iter().flat_map(|t| t.pos).collect();
        let (west, east) = stripe.iter().partition::<Vec<_>, _>(|p| p[0] < 0.);
        let mean = |v: &[&[f64; 3]]| v.iter().map(|p| p[2]).sum::<f64>() / v.len() as f64;
        assert!(mean(&west) > mean(&east));
    }

    #[test]
    fn lamps_go_on_poles_among_houses_only() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let ctx = context(&clear, &near);
        let pole = Pole::new(0., 6., 8.);
        let houses: Vec<Vec<[f64; 2]>> = (0..BUILDINGS).map(|i| vec![[i as f64 * 5., 20.]]).collect();
        assert!(!build(&[], &[pole], &houses, &ctx).steel.is_empty());
        assert!(build(&[], &[pole], &houses[..BUILDINGS - 1], &ctx).steel.is_empty());
        // A hand lamp needs no houses, only to stand off the paved strip.
        let mut d = Drawn::default();
        hand_lamps(&mut d, &[pole, Pole::new(0., 0., 8.)], &ctx);
        assert!(!d.steel.is_empty() && d.lamps == 1);
    }

    #[test]
    fn the_hand_list_is_parsed_and_its_props_drawn() {
        let json = serde_json::json!({
            "chevrons": [{"s": 5., "turn": "right"}],
            "signs": [{"s": 1., "side": "right", "kind": "warning", "symbol": "bend"}, {"s": 2., "side": "left", "kind": "round", "plate": "blue"}],
            "markers": [{"from": 0., "to": 20., "side": "left", "spacing": 10.}],
            "lamps": [{"s": 3., "side": "right", "off": 4.}],
            "logs": [{"s": 4., "side": "left", "off": 8., "len": 5.}],
            "bales": [{"s": 6., "side": "left", "off": 8., "count": 6, "layout": "pyramid", "wrap": "green"}, {"s": 7., "side": "right"}]
        });
        let input = parse(&json).unwrap().0;
        assert_eq!((input.chevrons.len(), input.listed.len()), (1, 2 + 3 + 1 + 1 + 2));
        assert!(parse(&serde_json::json!({"lamps": [{"s": 1.}]})).is_err());
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let specs: Vec<Spec> = input
            .listed
            .iter()
            .map(|l| Spec { kind: l.kind, e: 0., n: 8., face: Some([0., -1.]), exact: false })
            .collect();
        let d = build(&specs, &[], &[], &context(&clear, &near));
        assert!(!d.red.is_empty() && !d.blue.is_empty() && !d.black.is_empty() && !d.end.is_empty());
        assert!(!d.log.is_empty() && !d.collision.is_empty());
        assert!(d.collision.iter().all(|t| t.pos.iter().all(|p| p[1] >= 3.9)));
        // A pyramid of 6 (rows of 3, 2, 1) in green, a lone bale in white: 96 triangles round each, 32 on its ends and two
        // wrap seams of 24, a box (5 faces) each on the road side.
        assert_eq!((d.bale[1].len(), d.bale_end[1].len()), (6 * 96, 6 * (32 + 48)));
        assert_eq!((d.bale[0].len(), d.bale_end[0].len()), (96, 32 + 48));
        let top = d.bale[1].iter().flat_map(|t| t.pos).map(|p| p[2]).fold(0., f64::max);
        // Tilted a degree or two and sunk a few centimetres by `weather`.
        assert!((top - (10. + 0.6 + 2. * 1.2 * 0.866 + 0.6 - 0.05)).abs() < 0.25, "{top}");
    }

    #[test]
    fn an_unknown_sign_code_warns_and_draws_its_plain_plate() {
        let json = serde_json::json!({
            "signs": [
                {"s": 13340., "side": "right", "kind": "rect", "plate": "white", "symbol": "bend", "code": "E9b"},
                {"s": 100., "side": "left", "kind": "warning", "code": "A1a"},
            ]
        });
        let (input, warnings) = parse(&json).unwrap();
        assert_eq!(input.listed.len(), 2);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("E9b"), "{}", warnings[0]);
        assert!(warnings[0].contains("13340"), "{}", warnings[0]);
        let kinds: Vec<Kind> = input.listed.iter().map(|l| l.kind).collect();
        assert!(matches!(kinds[0], Kind::Sign(Sign { code: None, shape: Shape::Rect, .. })));
        assert!(matches!(kinds[1], Kind::Sign(Sign { code: Some(SignCode::A1a), .. })));
    }

    #[test]
    fn a_chevron_has_two_posts_a_plate_and_an_arrow() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let d = build(
            &[Spec { kind: Kind::Chevron(true), e: 0., n: 5., face: None, exact: false }],
            &[],
            &[],
            &context(&clear, &near),
        );
        assert_eq!(d.red.len(), 2);
        assert_eq!(d.white.len(), 2 + 2 * 2);
        assert!(!d.collision.is_empty());
    }

    #[test]
    fn a_wrapped_bale_shows_two_band_seams_and_straw_none() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let ends = |wrap: Wrap| {
            let kind = Kind::Bales(Bales { count: 1, pyramid: false, wrap });
            let d = build(&[Spec { kind, e: 0., n: 6., face: None, exact: true }], &[], &[], &context(&clear, &near));
            d.bale_end[wrap as usize].len()
        };
        // Two end discs of 16 triangles; a seam is a ring of 12 quads. Straw is its own pictures' pieces.
        assert_eq!(ends(Wrap::Straw), 0);
        assert_eq!(ends(Wrap::White), 32 + 2 * 24);
        assert_eq!(ends(Wrap::Green), 32 + 2 * 24);
        let kind = Kind::Bales(Bales { count: 2, pyramid: false, wrap: Wrap::Straw });
        let d = build(&[Spec { kind, e: 0., n: 6., face: None, exact: true }], &[], &[], &context(&clear, &near));
        let piece = |key: &str| d.pieces.iter().find(|p| p.key == key).map_or(0, |p| p.triangles.len());
        assert_eq!((piece("rally_straw_round"), piece("rally_straw_end")), (2 * 96, 2 * 32));
    }

    #[test]
    fn with_the_library_wrapped_bales_are_its_models_and_keep_their_colliders() {
        let clear = |_: f64, n: f64| n - 3.;
        let near = |_: f64, n: f64| n;
        let ctx = Context { wrapped_bales: true, ..context(&clear, &near) };
        let stack = |count, pyramid, wrap| {
            let kind = Kind::Bales(Bales { count, pyramid, wrap });
            build(&[Spec { kind, e: 0., n: 6., face: None, exact: true }], &[], &[], &ctx)
        };
        // A pyramid of three black: two lying on the ground, one a layer up; none drawn here, each still colliding.
        let d = stack(3, true, Wrap::Black);
        assert!(d.bale.iter().chain(&d.bale_end).all(Vec::is_empty));
        assert_eq!(d.models.len(), 3);
        assert!(d.models.iter().all(|m| m.id == "rerbr/bale_wrapped_black_lying" && !m.collides));
        let lifts: Vec<f64> = d.models.iter().map(|m| m.lift).collect();
        assert_eq!(lifts.iter().filter(|&&l| l == 0.).count(), 2);
        assert!(lifts.iter().any(|&l| (l - 1.2 * 0.866).abs() < 1e-9), "{lifts:?}");
        assert!(!d.collision.is_empty());
        // One white on end; straw stays drawn.
        assert_eq!(stack(1, false, Wrap::White).models[0].id, "rerbr/bale_wrapped_white");
        let straw = stack(1, false, Wrap::Straw);
        assert!(straw.models.is_empty() && !straw.pieces.is_empty());
    }
}

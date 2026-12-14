//! A rally's own furniture (`notes/track-maker.md`, "Rally furniture"): spectators and marshals, junction arrow and
//! caution boards, anti-cut boards and posts, water barriers and square bales, placed by the edits as library model props
//! whose id starts `rally/` ([`Item::parse`]) and drawn here in code (no file, no props index entry). Two files beside the
//! stage's hand its parts to the renderer: the edits' `rally_tape` and `net` fences as cloth lines in [`FNC_FILE`]
//! ([`fnc`]), and the people near the road (marshals, photographers, groups of up to [`FIGURES_MAX`]) as figures in
//! [`CROWD_FILE`] ([`crowd_json`]).
//!
//! Bigger crowds are low-poly figures (about 100 triangles each) in flat colours from [`PALETTE`]: no free photo cut-outs of
//! people are CC0, and the CC0 3D people found weigh about 13k triangles each (`/tmp/spa26/rallygen/DESIGN.md`). A group
//! stands in loose clumps of 2 to 5, each figure on its own ground, facing the group's front within 40 degrees, the same
//! at each build from the entry's place. People, boards and posts never collide; water barriers and square bales do.
use crate::deck::{quad, P};
use crate::lines::tube;
use crate::props::{board, cuboid, lift, poly, post, Context, Drawn};
use crate::rallyart::Face;
use crate::wear::{self, hash, place_seed};
use rbr_btb_writer::geometry::Triangle;

/// The prefix of the edits' model ids drawn here.
pub const PREFIX: &str = "rally/";
/// A crowd spreads over this many metres a person across its front.
pub const CROWD_SPREAD: f64 = 0.5;
/// A crowd stands at most this deep (m) behind its point.
pub const CROWD_DEPTH: f64 = 3.;
/// Most people in one crowd entry.
pub const CROWD_MAX: u8 = 200;
/// A figure keeps at least this far (m) behind a rally tape or net within [`TAPE_NEAR`] m of it.
pub const TAPE_BEHIND: f64 = 1.;
pub const TAPE_NEAR: f64 = 3.;
/// A figure is left out within this distance (m) outside the paved strip (or on it).
pub const ROAD_KEEP: f64 = 0.8;
/// Groups of up to this many people go to [`CROWD_FILE`] as figures; bigger ones are drawn.
pub const FIGURES_MAX: u8 = 5;
/// The stage's fence lines, which the renderer and the prepared stage read (`<folder>/track-1_M.fnc`).
pub const FNC_FILE: &str = rbr_btb::stage::OWN_FENCES;
/// The people the renderer stands its figures in for ([`crowd_json`]).
pub const CROWD_FILE: &str = "crowd.json";

/// A junction arrow board's direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    Straight,
    /// The caution board's "!".
    Caution,
}

/// One rally item (an edits model id under [`PREFIX`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// `crowd_N`: a group of N people.
    Crowd(u8),
    /// `marshal[_yellow][_pair]`: one marshal or two in an orange (yellow) vest.
    Marshal { yellow: bool, pair: bool },
    /// `photographer`: one, for the renderer's figures only.
    Photographer,
    /// `arrow_left|right|straight[_orange]`, `caution[_orange]`: a 0.6 x 0.4 m board on a stake, yellow or orange.
    Board { arrow: Arrow, orange: bool },
    /// `anticut_board`: a 1.0 x 0.5 m board in red and white diagonal bands on two stakes.
    AntiCutBoard,
    /// `anticut_post`: a slim 1 m round post in four red and white bands on a white foot (Spa Rally 2023's photos).
    AntiCutPost,
    /// `anticut_beacon`: an upright 0.25 x 1.0 m panel in red and white diagonal bands on a black foot.
    AntiCutBeacon,
    /// `water_barrier_red|white`: a 1.0 x 0.45 x 0.8 m plastic block.
    WaterBarrier { red: bool },
    /// `bale_square`: a 2.4 x 1.2 x 0.9 m block of straw.
    SquareBale,
    /// `tc_start|finish|stop[_warning]`, `tc_zone_end`: a time control's 0.7 m board on a 2 m post, yellow at the
    /// zone's beginning (`warning`) and red at the control.
    Control { face: Face, warning: bool },
    /// `banner_start|finish`: a 4 x 1 m cloth between two posts, read from both sides.
    Banner { finish: bool },
    /// `gazebo`: the marshals' 3 x 3 m tent with a table under it.
    Gazebo,
    /// `arch_N`: an inflatable arch over the road, N decimetres between its legs, the event's picture on its beam.
    Arch(u8),
    /// `feather_flag`: a 3.6 m feather flag on a cross foot.
    FeatherFlag,
    /// `starter`: the marshal at the start line, at the car's door: he stands where he is put, before the tapes.
    Starter,
    /// `start_lights`: the start's countdown lights, a black box of five lamps on a tripod.
    StartLights,
    /// `timing_beam`: a timing beam's yellow box on a low tripod, its eye across the road.
    TimingBeam,
    /// `car`: a spectator's parked hatchback ([`crate::parkedcar`]), its bonnet to the front, the paint by its place.
    Car,
}

impl Item {
    /// The item an edits model id names, `None` for any other id (a library model).
    pub fn parse(id: &str) -> Option<Item> {
        let name = id.strip_prefix(PREFIX)?;
        if let Some(n) = name.strip_prefix("crowd_") {
            return n.parse::<u8>().ok().filter(|n| (1..=CROWD_MAX).contains(n)).map(Item::Crowd);
        }
        if let Some(n) = name.strip_prefix("arch_") {
            return n.parse::<u8>().ok().filter(|n| *n >= 30).map(Item::Arch);
        }
        if let Some(rest) = name.strip_prefix("marshal") {
            let words: Vec<&str> = rest.split('_').filter(|w| !w.is_empty()).collect();
            let ok = words.iter().all(|w| matches!(*w, "yellow" | "pair"));
            let has = |w: &str| words.contains(&w);
            return ok.then(|| Item::Marshal { yellow: has("yellow"), pair: has("pair") });
        }
        let (base, orange) = match name.strip_suffix("_orange") {
            Some(base) => (base, true),
            None => (name, false),
        };
        let arrow = match base {
            "arrow_left" => Some(Arrow::Left),
            "arrow_right" => Some(Arrow::Right),
            "arrow_straight" => Some(Arrow::Straight),
            "caution" => Some(Arrow::Caution),
            _ => None,
        };
        if let Some(arrow) = arrow {
            return Some(Item::Board { arrow, orange });
        }
        Some(match name {
            "tc_start" => Item::Control { face: Face::Start, warning: false },
            "tc_start_warning" => Item::Control { face: Face::Start, warning: true },
            "tc_finish" => Item::Control { face: Face::Finish, warning: false },
            "tc_finish_warning" => Item::Control { face: Face::Finish, warning: true },
            "tc_stop" => Item::Control { face: Face::Stop, warning: false },
            "tc_stop_warning" => Item::Control { face: Face::Stop, warning: true },
            "tc_zone_end" => Item::Control { face: Face::ZoneEnd, warning: false },
            "tc_radio" => Item::Control { face: Face::Radio, warning: false },
            "tc_radio_warning" => Item::Control { face: Face::Radio, warning: true },
            "start_lights" => Item::StartLights,
            "timing_beam" => Item::TimingBeam,
            "banner_start" => Item::Banner { finish: false },
            "banner_finish" => Item::Banner { finish: true },
            "gazebo" => Item::Gazebo,
            "starter" => Item::Starter,
            "feather_flag" => Item::FeatherFlag,
            "anticut_board" => Item::AntiCutBoard,
            "anticut_post" => Item::AntiCutPost,
            "anticut_beacon" => Item::AntiCutBeacon,
            "water_barrier_red" => Item::WaterBarrier { red: true },
            "water_barrier_white" => Item::WaterBarrier { red: false },
            "bale_square" => Item::SquareBale,
            "photographer" => Item::Photographer,
            "car" => Item::Car,
            _ => return None,
        })
    }

    /// Whether it is people (each figure settles on its own ground, no wear tilt).
    pub fn people(self) -> bool {
        matches!(self, Item::Crowd(_) | Item::Marshal { .. } | Item::Photographer | Item::Starter)
    }

    /// Whether its people go to [`CROWD_FILE`] as the renderer's figures instead of being drawn.
    pub fn figures(self) -> bool {
        matches!(self, Item::Crowd(n) if n <= FIGURES_MAX) || matches!(self, Item::Marshal { .. } | Item::Photographer)
    }

    /// Half extents (across the front, along it) of its footprint, metres.
    pub fn half_extent(self) -> [f64; 2] {
        match self {
            Item::Crowd(n) => [(f64::from(n) * CROWD_SPREAD / 2.).max(0.75), CROWD_DEPTH / 2.],
            Item::Marshal { pair, .. } => [if pair { 0.9 } else { 0.3 }, 0.3],
            Item::Photographer => [0.3, 0.3],
            Item::Board { .. } => [0.3, 0.05],
            Item::AntiCutBoard => [0.5, 0.05],
            Item::AntiCutPost => [0.06, 0.06],
            Item::AntiCutBeacon => [0.2, 0.2],
            Item::WaterBarrier { .. } => [0.5, 0.23],
            Item::SquareBale => [1.2, 0.6],
            Item::Control { .. } => [0.35, 0.05],
            Item::Banner { .. } => [2.1, 0.05],
            Item::Gazebo => [1.5, 1.5],
            Item::Arch(span) => [f64::from(span) / 20. + 0.9, 0.5],
            Item::Starter => [0.3, 0.3],
            Item::FeatherFlag => [0.4, 0.4],
            Item::StartLights | Item::TimingBeam => [0.3, 0.3],
            Item::Car => [0.9, 2.1],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Item::Crowd(_) => "crowd",
            Item::Marshal { .. } => "marshal",
            Item::Photographer => "photographer",
            Item::Board { arrow: Arrow::Caution, .. } => "caution board",
            Item::Board { .. } => "arrow board",
            Item::AntiCutBoard => "anti-cut board",
            Item::AntiCutPost => "anti-cut post",
            Item::AntiCutBeacon => "anti-cut beacon",
            Item::WaterBarrier { .. } => "water barrier",
            Item::SquareBale => "square bale",
            Item::Control { .. } => "control board",
            Item::Banner { .. } => "banner",
            Item::Gazebo => "gazebo",
            Item::Arch(_) => "arch",
            Item::Starter => "starter",
            Item::FeatherFlag => "feather flag",
            Item::StartLights => "start lights",
            Item::TimingBeam => "timing beam",
            Item::Car => "car",
        }
    }
}

/// A person the renderer stands a figure in for: `kind` `spectator`, `marshal` or `photographer`, its feet `at` (e, n,
/// ground) and the compass heading (degrees clockwise from north) it faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub kind: &'static str,
    pub at: P,
    pub yaw: f64,
}

/// `[e, n, height]` in the stage's axes (y up, as the `.lbs` and `.fnc`): `[e - origin e, height, n - origin n]`.
fn stage_axes(p: P, origin: [f64; 2]) -> [f32; 3] {
    [(p[0] - origin[0]) as f32, p[2] as f32, (p[1] - origin[1]) as f32]
}

/// The `.fnc` of a rally's tapes and nets ([`FNC_FILE`]): a line per run of stakes, the retail tape (fence type 0, post
/// type 4) in Belgian red and white (`fence_tile02`) and net (type 2, post type 5) in orange (`fence_tile01`) on wooden
/// posts (`mb_fencestolpe`); the renderer makes its textures from those names.
pub fn fnc(lines: &[crate::barriers::RallyLine], origin: [f64; 2]) -> Vec<u8> {
    use rbr_btb_writer::fnc;
    let groups = lines
        .iter()
        .map(|l| {
            let feet: Vec<[f32; 3]> = l.feet.iter().map(|&p| stage_axes(p, origin)).collect();
            // [fence type, post type, its texture, the post's texture]
            fnc::line(if l.net { [2, 5, 2, 0] } else { [0, 4, 1, 0] }, &feet)
        })
        .collect();
    let textures = ["mb_fencestolpe", "fence_tile02", "fence_tile01"].map(fnc::name).to_vec();
    fnc::write(&fnc::FncFile { groups, textures, ignored_tail: Vec::new() })
}

/// [`CROWD_FILE`]: a JSON array, one person a line, `{"kind": "marshal", "at": [x, y, z], "yaw": 271.5}`, `at` the feet in
/// the stage's axes ([`stage_axes`]: metres east of the origin, height, metres north) and `yaw` the compass heading it
/// faces (degrees clockwise from north, as the edits' yaw).
pub fn crowd_json(figures: &[Figure], origin: [f64; 2]) -> Vec<u8> {
    let rows: Vec<String> = figures
        .iter()
        .map(|f| {
            let [x, y, z] = stage_axes(f.at, origin);
            format!(r#"  {{"kind": "{}", "at": [{x:.2}, {y:.2}, {z:.2}], "yaw": {:.1}}}"#, f.kind, f.yaw)
        })
        .collect();
    format!("[\n{}\n]\n", rows.join(",\n")).into_bytes()
}

/// The figures' colours (sRGB, 0 to 1): skins, hair, trousers, muted November jackets, bright jackets, vests, chairs.
pub const PALETTE: [[f32; 3]; 27] = [
    [0.80, 0.62, 0.52],
    [0.66, 0.48, 0.38],
    [0.38, 0.26, 0.20],
    [0.12, 0.09, 0.07],
    // Trousers (4-7), dark: black, dark denim, charcoal, dark brown.
    [0.05, 0.05, 0.06],
    [0.08, 0.10, 0.15],
    [0.11, 0.11, 0.12],
    [0.12, 0.10, 0.07],
    // Muted jackets (8-16): a first build drew them pastel at 15 m (the grade lifts them), so they are kept dark.
    [0.06, 0.06, 0.07],
    [0.07, 0.09, 0.16],
    [0.16, 0.17, 0.11],
    [0.17, 0.17, 0.18],
    [0.21, 0.15, 0.10],
    [0.07, 0.14, 0.10],
    [0.23, 0.06, 0.08],
    [0.20, 0.24, 0.30],
    [0.36, 0.32, 0.26],
    // Bright jackets (17-20).
    [0.70, 0.10, 0.08],
    [0.10, 0.25, 0.65],
    [0.85, 0.68, 0.10],
    [0.05, 0.42, 0.44],
    // Vests: orange, yellow (21, 22).
    [0.98, 0.42, 0.05],
    [0.84, 0.92, 0.12],
    // Shoes and phones, chair frames, chair cloth (23-25), white (26).
    [0.05, 0.05, 0.05],
    [0.36, 0.36, 0.37],
    [0.12, 0.20, 0.40],
    [0.85, 0.85, 0.82],
];
const SKINS: [usize; 3] = [0, 1, 2];
const HAIR: usize = 3;
const TROUSERS: [usize; 4] = [4, 5, 6, 7];
const MUTED: [usize; 9] = [8, 9, 10, 11, 12, 13, 14, 15, 16];
const BRIGHT: [usize; 4] = [17, 18, 19, 20];
const VESTS: [usize; 2] = [21, 22];
const DARK: usize = 23;
const FRAME: usize = 24;
const CLOTH: usize = 25;

fn tone(k: usize) -> [f32; 2] {
    wear::strip_uv(k, PALETTE.len())
}

fn pick<T: Copy>(all: &[T], h: f64) -> T {
    all[((h * all.len() as f64) as usize).min(all.len() - 1)]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arms {
    Down,
    Pockets,
    Crossed,
    Phone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Head {
    Bare,
    Hood,
    Beanie,
    Bobble,
    Cap,
}

/// How one figure looks.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// Height to the crown (m), the build (shoulder width over the mean) and the stance.
    height: f64,
    build: f64,
    arms: Arms,
    seated: bool,
    head: Head,
    skin: usize,
    jacket: usize,
    trousers: usize,
    hat: usize,
    vest: Option<usize>,
    /// An umbrella's colour: one in nine of those standing holds one up (the Spa Rally runs in November rain).
    umbrella: Option<usize>,
}

impl Look {
    /// A spectator from hash `seed`: heights 1.1-1.9 m (one in twelve a child), muted jackets with one in seven bright.
    fn spectator(seed: u64) -> Look {
        let h = |k: u64| hash(seed, k);
        let child = h(1) < 0.08;
        let height = if child { 1.1 + 0.3 * h(2) } else { 1.55 + 0.35 * (h(2) + h(3)) / 2. };
        let bright = h(4) < 0.14;
        let jacket = if bright { pick(&BRIGHT, h(5)) } else { pick(&MUTED, h(5)) };
        let arms = pick(&[Arms::Down, Arms::Down, Arms::Pockets, Arms::Pockets, Arms::Crossed, Arms::Phone], h(6));
        let head = pick(&[Head::Bare, Head::Bare, Head::Hood, Head::Beanie, Head::Bobble, Head::Cap], h(7));
        let hat = if h(8) < 0.4 { pick(&BRIGHT, h(9)) } else { pick(&MUTED, h(9)) };
        Look {
            height,
            build: 0.88 + 0.26 * h(10),
            arms,
            seated: !child && h(11) < 0.07,
            head,
            skin: pick(&SKINS, h(12) * h(12)),
            jacket,
            trousers: pick(&TROUSERS, h(13)),
            hat,
            vest: None,
            umbrella: (!child && h(11) >= 0.07 && h(14) < 0.11).then(|| pick(&[9, 18, 20, 8, 14], h(15))),
        }
    }

    fn marshal(seed: u64, yellow: bool) -> Look {
        let base = Look::spectator(seed);
        let arms = if hash(seed, 20) < 0.5 { Arms::Down } else { Arms::Crossed };
        let height = 1.62 + 0.25 * hash(seed, 21);
        Look { height, arms, seated: false, vest: Some(VESTS[usize::from(yellow)]), umbrella: None, ..base }
    }
}

/// A figure's frame: `foot` on the ground, `r` to its right, `f` the way it faces.
struct Frame {
    foot: P,
    r: [f64; 2],
    f: [f64; 2],
}

impl Frame {
    fn at(&self, x: f64, y: f64, z: f64) -> P {
        [self.foot[0] + self.r[0] * x + self.f[0] * y, self.foot[1] + self.r[1] * x + self.f[1] * y, self.foot[2] + z]
    }
}

/// A limb from `a` to `b` (frame metres) of `sides`, its section `[half width, half depth]` at each end (the width along
/// the figure's right), coloured `k`, its far end closed with `cap`.
#[allow(clippy::too_many_arguments)]
fn limb(
    out: &mut Vec<Triangle>,
    fr: &Frame,
    a: P,
    b: P,
    ra: [f64; 2],
    rb: [f64; 2],
    sides: usize,
    k: usize,
    cap: bool,
) {
    let uv = [tone(k); 4];
    // An upright limb's section lies level, its width along the figure's right; a limb lying flat (a thigh, a forearm
    // across the chest) takes its section upright, its width up and its depth level across it.
    let axis = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let level = axis[0].hypot(axis[1]);
    let (u, v) = if axis[2].abs() >= 0.5 * level {
        ([1., 0., 0.], [0., 1., 0.])
    } else {
        ([0., 0., 1.], [-axis[1] / level, axis[0] / level, 0.])
    };
    let ring = |c: P, rad: [f64; 2]| -> Vec<P> {
        (0..sides)
            .map(|i| {
                let t = std::f64::consts::TAU * (i as f64 + 0.5) / sides as f64;
                let (cu, cv) = (rad[0] * t.cos(), rad[1] * t.sin());
                fr.at(c[0] + u[0] * cu + v[0] * cv, c[1] + u[1] * cu + v[1] * cv, c[2] + u[2] * cu + v[2] * cv)
            })
            .collect()
    };
    let (lo, hi) = (ring(a, ra), ring(b, rb));
    let (ca, cb) = (fr.at(a[0], a[1], a[2]), fr.at(b[0], b[1], b[2]));
    let mid = [(ca[0] + cb[0]) / 2., (ca[1] + cb[1]) / 2., (ca[2] + cb[2]) / 2.];
    // Each corner's normal points out from its ring's middle, leaning along the limb as it tapers (a cone's slope), so
    // a limb is lit round, not in flats.
    let along = [cb[0] - ca[0], cb[1] - ca[1], cb[2] - ca[2]];
    let taper = ((ra[0] + ra[1]) - (rb[0] + rb[1]))
        / 2.
        / (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).max(1e-9);
    let round = |t: Triangle| {
        let normal = t.pos.map(|q| {
            let c = if lo.contains(&q) { ca } else { cb };
            let n = [q[0] - c[0], q[1] - c[1], q[2] - c[2]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            let n: P = std::array::from_fn(|k| n[k] / l + along[k] * taper);
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            [(n[0] / l) as f32, (n[1] / l) as f32, (n[2] / l) as f32]
        });
        Triangle { normal, ..t }
    };
    for i in 0..sides {
        let j = (i + 1) % sides;
        let c = [lo[i], lo[j], hi[j], hi[i]];
        let centre = [(c[0][0] + c[2][0]) / 2., (c[0][1] + c[2][1]) / 2., (c[0][2] + c[2][2]) / 2.];
        out.extend(quad(c, uv, [centre[0] - mid[0], centre[1] - mid[1], centre[2] - mid[2]], None).map(round));
    }
    if cap {
        let out_dir = [cb[0] - ca[0], cb[1] - ca[1], cb[2] - ca[2]];
        for i in 0..sides {
            let j = (i + 1) % sides;
            out.push(quad([cb, hi[i], hi[j], hi[j]], uv, out_dir, None)[0]);
        }
    }
}

/// One figure standing (or seated on a folding chair) at `fr`, about 90-130 triangles.
fn figure(out: &mut Vec<Triangle>, fr: &Frame, look: &Look) {
    let h = look.height;
    // A seated figure's chair stands back so its feet are on the spot.
    let back = Frame { foot: fr.at(0., -0.25 * h, 0.), r: fr.r, f: fr.f };
    let fr = if look.seated { &back } else { fr };
    let w = h * look.build;
    let (hip, shoulder) = (0.52 * h, 0.82 * h);
    // A seated figure's body sits on the seat: its hips at 0.46 m, its upper body 0.52 h - 0.46 lower.
    let drop = if look.seated { hip - 0.46 } else { 0. };
    let t = look.trousers;
    if look.seated {
        // The chair: a seat, four legs and a back of cloth on a grey frame.
        let seat = 0.44;
        limb(out, fr, [0., 0.02, seat - 0.03], [0., 0.02, seat], [0.24, 0.22], [0.24, 0.22], 4, CLOTH, true);
        for (x, y) in [(-0.2, -0.17), (0.2, -0.17), (-0.2, 0.2), (0.2, 0.2)] {
            limb(out, fr, [x, y, 0.], [x * 0.9, y * 0.9, seat], [0.012; 2], [0.012; 2], 3, FRAME, false);
        }
        limb(out, fr, [0., -0.2, seat + 0.05], [0., -0.23, seat + 0.45], [0.22, 0.015], [0.22, 0.015], 4, CLOTH, true);
        // Thighs forward, shins down.
        for s in [-1., 1.] {
            let (hp, knee, ankle) =
                ([s * 0.06 * w, 0., 0.47], [s * 0.08 * w, 0.24 * h, 0.5], [s * 0.08 * w, 0.28 * h, 0.03]);
            limb(out, fr, hp, knee, [0.06 * h, 0.06 * h], [0.048 * h, 0.045 * h], 5, t, false);
            limb(out, fr, knee, ankle, [0.045 * h, 0.045 * h], [0.04 * h, 0.04 * h], 4, t, false);
        }
    } else {
        let stance = 0.04 * h + 0.03 * (look.build - 0.88);
        for s in [-1., 1.] {
            let foot = [s * stance, 0., 0.];
            // Thigh and shin, the knee a little forward; the shoe longer than the ankle is deep.
            let knee = [s * (0.03 * w + 0.5 * stance), 0.012 * h, 0.275 * h];
            let section = [0.044 * h, 0.047 * h];
            limb(out, fr, [s * 0.055 * w, 0., hip], knee, [0.06 * w, 0.055 * h], section, 6, t, false);
            limb(out, fr, knee, [foot[0], 0., 0.03], section, [0.034 * h, 0.038 * h], 6, t, false);
            limb(
                out,
                fr,
                [foot[0], -0.05, 0.035],
                [foot[0], 0.15, 0.03],
                [0.042, 0.035],
                [0.036, 0.028],
                4,
                DARK,
                true,
            );
        }
    }
    // The jacket from just under the hips to the shoulders, a little deeper than wide at the chest.
    let z = |v: f64| v - drop;
    let jacket = look.jacket;
    // The hem a little wide, the waist in, the chest out, then the shoulders' slope up to the collar.
    let (hem, waist, chest, collar) =
        ([0.112 * w, 0.08 * h], [0.102 * w, 0.07 * h], [0.128 * w, 0.072 * h], [0.05 * w, 0.045 * h]);
    limb(out, fr, [0., 0., z(hip - 0.04 * h)], [0., 0., z(0.64 * h)], hem, waist, 8, jacket, false);
    limb(out, fr, [0., 0., z(0.64 * h)], [0., 0., z(shoulder - 0.035 * h)], waist, chest, 8, jacket, false);
    limb(out, fr, [0., 0., z(shoulder - 0.035 * h)], [0., 0., z(shoulder + 0.03 * h)], chest, collar, 8, jacket, true);
    if let Some(vest) = look.vest {
        let (a, b) = ([0.112 * w, 0.082 * h], [0.13 * w, 0.077 * h]);
        limb(out, fr, [0., 0., z(hip + 0.06 * h)], [0., 0., z(shoulder - 0.03 * h)], a, b, 8, vest, false);
    }
    // Neck and head: the jaw, the face and the crown in bands of eight, a little deeper than wide, the crown closed.
    let head = |out: &mut Vec<Triangle>, k_low: usize, k_top: usize, y: f64, grow: f64| {
        let at = |v: f64| [0., y, z(v * h)];
        let g = h * (1. + grow * 4.);
        let (neck, jaw, brow, top) =
            ([0.034 * g, 0.036 * g], [0.052 * g, 0.058 * g], [0.058 * g, 0.066 * g], [0.034 * g, 0.04 * g]);
        limb(out, fr, at(0.865), at(0.9), neck, jaw, 8, k_low, false);
        limb(out, fr, at(0.9), at(0.955), jaw, brow, 8, k_low, false);
        // The crown rounds over in two bands: a point reads as a cone.
        let dome = [0.05 * g, 0.057 * g];
        limb(out, fr, at(0.955), at(0.985), brow, dome, 8, k_top, false);
        limb(out, fr, at(0.985), [0., y, z(1.0 * h + grow * 0.5)], dome, [top[0] * 0.6, top[1] * 0.6], 8, k_top, true);
    };
    let skin = look.skin;
    match look.head {
        Head::Bare => head(out, skin, HAIR, 0., 0.),
        Head::Hood => {
            head(out, skin, skin, 0., 0.);
            // The hood: a shell a little larger, set back so the face shows.
            head(out, jacket, jacket, -0.03 * h, 0.012 * h);
        }
        Head::Beanie | Head::Bobble | Head::Cap => {
            head(out, skin, look.hat, 0., 0.);
            if look.head == Head::Bobble {
                let top = z(1.0 * h);
                limb(out, fr, [0., 0., top], [0., 0., top + 0.07], [0.035; 2], [0.02; 2], 4, look.hat, true);
            }
            if look.head == Head::Cap {
                let y = z(0.955 * h);
                let uv = [tone(look.hat); 4];
                let c = [
                    fr.at(-0.05, 0.03, y),
                    fr.at(0.05, 0.03, y),
                    fr.at(0.06, 0.13, y - 0.01),
                    fr.at(-0.06, 0.13, y - 0.01),
                ];
                out.extend(quad(c, uv, [0., 0., 1.], None));
                out.extend(quad(c, uv, [0., 0., -1.], None));
            }
        }
    }
    // Arms: upper arm and forearm, the hands bare where they show.
    let sh = |s: f64| [s * 0.125 * w, 0., z(shoulder - 0.025 * h)];
    let (ru, rf) = ([0.036 * h, 0.036 * h], [0.03 * h, 0.03 * h]);
    for s in [-1., 1.] {
        let arms = if look.arms == Arms::Phone && s < 0. { Arms::Down } else { look.arms };
        let arms = if look.seated && arms == Arms::Pockets { Arms::Down } else { arms };
        // The right hand holds the umbrella up, as it would a phone.
        let holds = look.umbrella.is_some() && s > 0.;
        let arms = if holds { Arms::Phone } else { arms };
        let (elbow, hand, bare) = match arms {
            Arms::Down => ([s * 0.145 * w, -0.01, z(0.63 * h)], [s * 0.14 * w, 0.03 * h, z(0.47 * h)], true),
            Arms::Pockets => ([s * 0.165 * w, -0.02, z(0.64 * h)], [s * 0.115 * w, 0.04 * h, z(0.52 * h)], false),
            Arms::Crossed => {
                ([s * 0.14 * w, 0.03 * h, z(0.63 * h)], [-s * 0.09 * w, 0.085 * h, z((0.665 + 0.02 * s) * h)], false)
            }
            Arms::Phone => ([s * 0.14 * w, 0.07 * h, z(0.68 * h)], [s * 0.05 * w, 0.15 * h, z(0.88 * h)], true),
        };
        limb(out, fr, sh(s), elbow, ru, rf, 4, jacket, false);
        limb(out, fr, elbow, hand, rf, [0.027 * h; 2], 4, jacket, !bare);
        if bare {
            let d = [hand[0] - elbow[0], hand[1] - elbow[1], hand[2] - elbow[2]];
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
            let tip = [hand[0] + d[0] / l * 0.08, hand[1] + d[1] / l * 0.08, hand[2] + d[2] / l * 0.08];
            limb(out, fr, hand, tip, [0.024 * h; 2], [0.02 * h; 2], 3, skin, true);
            if let Some(cloth) = look.umbrella.filter(|_| holds) {
                // Its shaft from the hand to over the head, its canopy a shallow cone a metre across, closed under.
                let (top, rim) = ([tip[0], tip[1] - 0.04 * h, z(h) + 0.34], [tip[0], tip[1] - 0.04 * h, z(h) + 0.14]);
                limb(out, fr, tip, top, [0.008; 2], [0.008; 2], 3, DARK, false);
                limb(out, fr, top, rim, [0.02; 2], [0.5; 2], 8, cloth, true);
            } else if arms == Arms::Phone {
                let p = [tip[0], tip[1] + 0.02, tip[2] + 0.02];
                limb(out, fr, p, [p[0], p[1], p[2] + 0.14], [0.035, 0.006], [0.035, 0.006], 4, DARK, true);
            }
        }
    }
}

/// Where a crowd of `n` stands about its point (frame metres: `x` across the front, `y` towards it, `<= 0`) and the
/// angle (degrees, to its right) each figure turns from the front: clumps of 2 to 5 with gaps, spread over `n` *
/// [`CROWD_SPREAD`] m and up to [`CROWD_DEPTH`] m deep, people 0.45 m apart at least.
pub fn crowd_layout(n: usize, seed: u64) -> Vec<([f64; 2], f64)> {
    let width = (n as f64 * CROWD_SPREAD).max(1.5);
    // Deeper for larger crowds: one row for 5, about three for 60.
    let depth = (0.4 + n as f64 / 25.).min(CROWD_DEPTH - 0.3);
    let mut out: Vec<([f64; 2], f64)> = Vec::with_capacity(n);
    let (mut x, mut k) = (0., 0u64);
    while out.len() < n {
        let size = (2 + (hash(seed, 100 + k) * 4.) as usize).min(n - out.len());
        let radius = 0.35 * (size as f64).sqrt();
        let centre = [x + radius, -0.3 - hash(seed, 200 + k) * depth];
        // People in a clump turn a little towards its middle.
        for m in 0..size as u64 {
            let mut p = centre;
            for tries in 0..12u64 {
                let a = std::f64::consts::TAU * hash(seed, 1000 + k * 64 + m * 12 + tries);
                let d = radius * hash(seed, 2000 + k * 64 + m * 12 + tries).sqrt();
                p = [centre[0] + d * a.cos(), (centre[1] + 0.6 * d * a.sin()).clamp(-CROWD_DEPTH, 0.)];
                if out.iter().all(|(q, _)| (q[0] - p[0]).hypot(q[1] - p[1]) >= 0.45) {
                    break;
                }
            }
            let inward = ((centre[0] - p[0]) * 25.).clamp(-15., 15.);
            let turn = (inward + 50. * (hash(seed, 3000 + k * 8 + m) - 0.5)).clamp(-40., 40.);
            out.push((p, turn));
        }
        x += 2. * radius + 0.3 + 1.5 * hash(seed, 300 + k);
        k += 1;
    }
    // Spread across the width, the middle on the point.
    let (lo, hi) = out.iter().fold((f64::MAX, f64::MIN), |(lo, hi), (p, _)| (lo.min(p[0]), hi.max(p[0])));
    let k = if hi > lo { width / (hi - lo) } else { 1. };
    let k = k.min(1.6);
    let mid = (lo + hi) / 2.;
    out.iter().map(|(p, t)| ([(p[0] - mid) * k, p[1]], *t)).collect()
}

/// The steps a figure tries along its facing (m, towards the road positive) to stand free ([`Context::blocked`]).
const STEPS: [f64; 7] = [0., 1., 2., 3., -1.5, -3., -4.5];

/// `p` moved to [`TAPE_BEHIND`] m behind (away from the road) any tape or net segment of `tapes` within [`TAPE_NEAR`] m.
pub fn behind_tapes(p: [f64; 2], tapes: &[Vec<[f64; 2]>], clear: &dyn Fn(f64, f64) -> f64) -> [f64; 2] {
    let mut p = p;
    for seg in tapes.iter().flat_map(|l| l.windows(2)) {
        let (a, b) = (seg[0], seg[1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        if l2 < 1e-9 {
            continue;
        }
        let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0., 1.);
        let q = [a[0] + d[0] * t, a[1] + d[1] * t];
        if (p[0] - q[0]).hypot(p[1] - q[1]) > TAPE_NEAR {
            continue;
        }
        let l = l2.sqrt();
        let mut nrm = [-d[1] / l, d[0] / l];
        if clear(q[0] + nrm[0], q[1] + nrm[1]) < clear(q[0] - nrm[0], q[1] - nrm[1]) {
            nrm = [-nrm[0], -nrm[1]];
        }
        let s = (p[0] - q[0]) * nrm[0] + (p[1] - q[1]) * nrm[1];
        if s < TAPE_BEHIND {
            p = [p[0] + nrm[0] * (TAPE_BEHIND - s), p[1] + nrm[1] * (TAPE_BEHIND - s)];
        }
    }
    p
}

/// Turns `f` by `deg` degrees to its right (clockwise seen from above).
fn turned(f: [f64; 2], deg: f64) -> [f64; 2] {
    let (s, c) = deg.to_radians().sin_cos();
    [f[0] * c + f[1] * s, -f[0] * s + f[1] * c]
}

/// People at `p` (a crowd, marshals or a photographer), each on its own ground, none within [`ROAD_KEEP`] m of the paved
/// strip: drawn, or as the renderer's figures in `d.crowd` ([`Item::figures`]); the figures drawn. Main's animated figures
/// can take over the drawn ones here.
fn people(d: &mut Drawn, item: Item, p: P, r: [f64; 2], f: [f64; 2], ctx: &Context) -> usize {
    let seed = place_seed(p[0], p[1]);
    let (spots, looks): (Vec<([f64; 2], f64)>, Vec<Look>) = match item {
        Item::Crowd(n) => {
            let spots = crowd_layout(usize::from(n), seed);
            let looks = (0..spots.len() as u64).map(|k| Look::spectator(seed ^ (k + 1).wrapping_mul(0x9E37))).collect();
            (spots, looks)
        }
        Item::Marshal { yellow, pair } => {
            let spots = if pair {
                let half = 0.5 + 0.2 * hash(seed, 1);
                vec![([-half, 0.], 15. * hash(seed, 2)), ([half, -0.2 * hash(seed, 3)], -15. * hash(seed, 4))]
            } else {
                vec![([0., 0.], 20. * (hash(seed, 2) - 0.5))]
            };
            let looks =
                (0..spots.len() as u64).map(|k| Look::marshal(seed ^ (k + 7).wrapping_mul(0x51ED), yellow)).collect();
            (spots, looks)
        }
        Item::Photographer => (vec![([0., 0.], 0.)], vec![Look::spectator(seed)]),
        Item::Starter => (vec![([0., 0.], 0.)], vec![Look::marshal(seed, true)]),
        _ => return 0,
    };
    let kind = match item {
        Item::Marshal { .. } | Item::Starter => "marshal",
        Item::Photographer => "photographer",
        _ => "spectator",
    };
    let mut drawn = 0;
    for ((at, turn), look) in spots.into_iter().zip(looks) {
        let q = [p[0] + r[0] * at[0] + f[0] * at[1], p[1] + r[1] * at[0] + f[1] * at[1]];
        if item == Item::Starter {
            let Some(z) = (ctx.ground)(q[0], q[1]) else { continue };
            figure(&mut d.people, &Frame { foot: [q[0], q[1], z - 0.02], r: [-f[1], f[0]], f }, &look);
            drawn += 1;
            continue;
        }
        let at_tape = behind_tapes(q, ctx.tapes, ctx.clear);
        if (ctx.clear)(at_tape[0], at_tape[1]) < ROAD_KEEP {
            continue;
        }
        // Out of a hedge, a trunk or a wall: a step or two towards the road first (people stand before a hedge), then
        // back from it; nobody where none of them is free.
        let free = STEPS.iter().find_map(|k| {
            let q = behind_tapes([q[0] + f[0] * k, q[1] + f[1] * k], ctx.tapes, ctx.clear);
            ((ctx.clear)(q[0], q[1]) >= ROAD_KEEP && !(ctx.blocked)(q[0], q[1])).then_some(q)
        });
        let Some(q) = free else { continue };
        let Some(z) = (ctx.ground)(q[0], q[1]) else { continue };
        let face = turned(f, turn);
        if ctx.rally_figures && item.figures() {
            let yaw = face[0].atan2(face[1]).to_degrees().rem_euclid(360.);
            d.crowd.push(Figure { kind, at: [q[0], q[1], z], yaw });
            continue;
        }
        let fr = Frame { foot: [q[0], q[1], z - 0.02], r: [-face[1], face[0]], f: face };
        figure(&mut d.people, &fr, &look);
        drawn += 1;
    }
    drawn
}

/// A board 0.6 x 0.4 m on a 1.3 m wooden stake: yellow (orange) with a black arrow or "!".
fn arrow_board(d: &mut Drawn, arrow: Arrow, orange: bool, p: P, r: [f64; 2], f: [f64; 2]) {
    post(&mut d.wood, p, 1.3, 0.03, None);
    let face = if orange { &mut d.orange } else { &mut d.yellow };
    let (x, y) = ([-0.3, 0.3], [0.85, 1.25]);
    board(face, p, r, f, x, y, 0.04);
    board(&mut d.wood, p, [-r[0], -r[1]], [-f[0], -f[1]], x, y, -0.035);
    let ink = &mut d.black;
    match arrow {
        Arrow::Right | Arrow::Left => {
            let s = if arrow == Arrow::Right { 1. } else { -1. };
            let shaft = [[-0.2 * s, 1.025], [0.06 * s, 1.025], [0.06 * s, 1.075], [-0.2 * s, 1.075]];
            poly(ink, p, r, f, &shaft, 0.045);
            poly(ink, p, r, f, &[[0.04 * s, 0.94], [0.23 * s, 1.05], [0.04 * s, 1.16]], 0.045);
        }
        Arrow::Straight => {
            poly(ink, p, r, f, &[[-0.03, 0.9], [0.03, 0.9], [0.03, 1.1], [-0.03, 1.1]], 0.045);
            poly(ink, p, r, f, &[[-0.1, 1.09], [0.1, 1.09], [0., 1.22]], 0.045);
        }
        Arrow::Caution => {
            poly(ink, p, r, f, &[[-0.035, 1.0], [0.035, 1.0], [0.025, 1.21], [-0.025, 1.21]], 0.045);
            poly(ink, p, r, f, &[[-0.03, 0.9], [0.03, 0.9], [0.03, 0.96], [-0.03, 0.96]], 0.045);
        }
    }
}

/// The part of the convex polygon `pts` where `lo <= x + y <= hi` (two half-planes, Sutherland-Hodgman).
fn diagonal_band(pts: &[[f64; 2]], lo: f64, hi: f64) -> Vec<[f64; 2]> {
    let clip = |pts: Vec<[f64; 2]>, keep: &dyn Fn([f64; 2]) -> f64| -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (ka, kb) = (keep(a), keep(b));
            if ka >= 0. {
                out.push(a);
            }
            if (ka >= 0.) != (kb >= 0.) {
                let t = ka / (ka - kb);
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
        out
    };
    let pts = clip(pts.to_vec(), &|q| q[0] + q[1] - lo);
    clip(pts, &|q| hi - q[0] - q[1])
}

/// White board `x` by `y` (viewer right, up) facing `f`, `off` m towards it, with red bands on the diagonal 0.4 m apart in
/// x + y (0.28 m across them, half red).
fn striped(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], (x, y): ([f64; 2], [f64; 2]), off: f64) {
    board(&mut d.white, p, r, f, x, y, off);
    let rect = [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]];
    for k in -6..8 {
        let lo = f64::from(k) * 0.4 - 0.9;
        let band = diagonal_band(&rect, lo, lo + 0.2);
        if band.len() >= 3 {
            poly(&mut d.red, p, r, f, &band, off + 0.005);
        }
    }
}

/// An anti-cut board: 1.0 x 0.5 m, white with red diagonal bands, on two stakes 0.75 m high.
fn anticut_board(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2]) {
    for x in [-0.4, 0.4] {
        post(&mut d.wood, [p[0] + r[0] * x, p[1] + r[1] * x, p[2]], 0.75, 0.03, None);
    }
    let xy = ([-0.5, 0.5], [0.22, 0.72]);
    striped(d, p, r, f, xy, 0.04);
    board(&mut d.wood, p, [-r[0], -r[1]], [-f[0], -f[1]], xy.0, xy.1, -0.035);
}

/// A roadworks beacon (the boards at Theux s6967-6978, video t745): an upright 0.25 x 1.0 m panel striped on both faces,
/// on a black foot.
fn anticut_beacon(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2]) {
    cuboid(&mut d.black, p, r, f, [0.2, 0.2], 0.08, None);
    let xy = ([-0.125, 0.125], [0.1, 1.1]);
    striped(d, p, r, f, xy, 0.01);
    striped(d, p, [-r[0], -r[1]], [-f[0], -f[1]], xy, 0.01);
}

/// An anti-cut post: 1 m, 6 cm round, in four bands from a red foot.
fn anticut_post(d: &mut Drawn, p: P) {
    for k in 0..4 {
        let (a, b) = (if k == 0 { -0.15 } else { 0.25 * f64::from(k) }, 0.25 * f64::from(k + 1));
        let out = if k % 2 == 0 { &mut d.red } else { &mut d.white };
        tube(out, [p[0], p[1], p[2] + a], [p[0], p[1], p[2] + b], 0.04, 0.04, 8, k == 3, None);
    }
    // The foot: a low white cone, 0.36 m across on the ground.
    tube(&mut d.white, [p[0], p[1], p[2] - 0.05], [p[0], p[1], p[2] + 0.07], 0.18, 0.07, 10, true, None);
}

/// The picture `key` over `x` by `y` (viewer right, up) facing `f`, `off` m towards it.
fn picture(
    d: &mut Drawn,
    (key, image): (&str, impl FnOnce() -> rbr_image::Image),
    p: P,
    r: [f64; 2],
    f: [f64; 2],
    (x, y): ([f64; 2], [f64; 2]),
    off: f64,
) {
    let at = |x: f64, y: f64| {
        let base = lift(p, f, off, y);
        [base[0] + r[0] * x, base[1] + r[1] * x, base[2]]
    };
    let corners = [at(x[0], y[0]), at(x[1], y[0]), at(x[1], y[1]), at(x[0], y[1])];
    let uv = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]];
    crate::props::textured(d, key, image).extend(quad(corners, uv, [f[0], f[1], 0.], None));
}

/// A time control's board: 0.7 m square on a 2 m steel post, its back plain.
fn control_board(d: &mut Drawn, face: Face, warning: bool, p: P, r: [f64; 2], f: [f64; 2]) {
    post(&mut d.steel, p, 2.0, 0.03, None);
    let xy = ([-0.35, 0.35], [1.3, 2.0]);
    let key = format!("rally_tc_{face:?}{}", if warning { "_warning" } else { "" }).to_lowercase();
    picture(d, (&key, || crate::rallyart::board(face, warning)), p, r, f, xy, 0.04);
    board(&mut d.white, p, [-r[0], -r[1]], [-f[0], -f[1]], xy.0, xy.1, -0.035);
}

/// A banner: its cloth 4 x 1 m from 1.2 m up between two 2.4 m posts, the word readable from both sides.
/// A picture of the stage's rally art (`--rally-art DIR`, `DIR/<name>.png`), else `drawn`.
fn art(ctx: &Context, name: &str, drawn: impl FnOnce() -> rbr_image::Image) -> rbr_image::Image {
    let file = ctx.rally_art.map(|dir| dir.join(format!("{name}.png")));
    file.and_then(|f| std::fs::read(f).ok()).and_then(|bytes| rbr_image::decode(&bytes)).unwrap_or_else(drawn)
}

/// An inflatable arch over the road at `p` (the road's middle), `span` m between its legs, as Spa Rally's: black,
/// its corners chamfered, a flat beam 4.3 m up, the event's picture (`arch.png`, 4:1; else START on red) in the
/// beam's middle on both faces. Each leg stands on its own ground in a ring of ballast.
fn arch(d: &mut Drawn, span: f64, p: P, r: [f64; 2], f: [f64; 2], ctx: &Context) {
    let (leg, knee, top, cut) = (0.42, 3., 4.3, 1.3);
    let reach = span / 2. + leg;
    let at = |x: f64, z: f64| [p[0] + r[0] * x, p[1] + r[1] * x, p[2] + z];
    let foot = |s: f64| {
        let q = at(reach * s, 0.);
        [q[0], q[1], (ctx.ground)(q[0], q[1]).unwrap_or(p[2])]
    };
    let mut path = vec![foot(-1.)];
    path[0][2] -= 0.3;
    path.extend([at(-reach, knee), at(-reach + cut, top), at(reach - cut, top), at(reach, knee), foot(1.)]);
    path[5][2] -= 0.3;
    for w in path.windows(2) {
        // Each length runs a little into the next, so the bends close.
        let d3 = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
        let l = (d3[0] * d3[0] + d3[1] * d3[1] + d3[2] * d3[2]).sqrt().max(1e-6);
        let over = |q: P, k: f64| [q[0] + d3[0] / l * k, q[1] + d3[1] / l * k, q[2] + d3[2] / l * k];
        tube(&mut d.black, over(w[0], -0.15), over(w[1], 0.15), leg, leg, 8, true, None);
    }
    for s in [-1., 1.] {
        let q = foot(s);
        tube(&mut d.steel, [q[0], q[1], q[2] - 0.05], [q[0], q[1], q[2] + 0.2], leg + 0.14, leg + 0.08, 8, true, None);
    }
    // The badge stands a little over the beam, as on the photo.
    let wide = (span - 2. * cut + 0.4).clamp(1.6, 4.2);
    let xy = ([-wide / 2., wide / 2.], [top - wide / 8., top + wide / 8.]);
    let drawn = || crate::rallyart::banner("START");
    picture(d, ("rally_arch", || art(ctx, "arch", drawn)), p, r, f, xy, leg + 0.02);
    picture(d, ("rally_arch", || art(ctx, "arch", drawn)), p, [-r[0], -r[1]], [-f[0], -f[1]], xy, leg + 0.02);
}

/// A feather flag: a 3.6 m pole on a cross foot, its cloth 0.7 m wide from 0.7 m up, rounding over to the pole's tip
/// (`flag.png`, 1:4; else white over red), seen from both sides.
fn feather_flag(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], ctx: &Context) {
    post(&mut d.black, p, 3.6, 0.015, None);
    cuboid(&mut d.black, p, r, f, [0.35, 0.02], 0.03, None);
    cuboid(&mut d.black, p, r, f, [0.02, 0.35], 0.03, None);
    // The cloth's outer edge by height: full width, then a quarter round to the tip.
    let (low, high, wide) = (0.7, 3.6, 0.7);
    let edge: Vec<[f64; 2]> = (0..=8)
        .map(|k| {
            let t = f64::from(k) / 8.;
            if k <= 3 {
                [wide, low + (high - wide - low) * t * 8. / 3.]
            } else {
                let a = std::f64::consts::FRAC_PI_2 * (t * 8. - 3.) / 5.;
                [wide * a.cos(), high - wide + wide * a.sin()]
            }
        })
        .collect();
    let drawn = || {
        let mut image = crate::rallyart::banner("");
        let (w, h) = (image.0 as usize, image.1 as usize);
        for px in image.2.chunks_exact_mut(4).take(w * h * 4 / 5) {
            px[..3].copy_from_slice(&[240, 240, 236]);
        }
        image
    };
    for side in [1., -1.] {
        let (r, f) = ([r[0] * side, r[1] * side], [f[0] * side, f[1] * side]);
        let at =
            |x: f64, z: f64| [p[0] + r[0] * x * side + f[0] * 0.012, p[1] + r[1] * x * side + f[1] * 0.012, p[2] + z];
        let uv = |x: f64, z: f64| [(x / wide) as f32, ((high - z) / (high - low)) as f32];
        let cloth = crate::props::textured(d, "rally_flag", || art(ctx, "flag", drawn));
        for w in edge.windows(2) {
            let corners = [at(0., w[0][1]), at(w[0][0], w[0][1]), at(w[1][0], w[1][1]), at(0., w[1][1])];
            let uvs = [uv(0., w[0][1]), uv(w[0][0], w[0][1]), uv(w[1][0], w[1][1]), uv(0., w[1][1])];
            cloth.extend(quad(corners, uvs, [f[0], f[1], 0.], None));
        }
    }
}

/// The event's cloth banner, four times as long as high: `banner.png` of the rally art, else `word` drawn on red.
fn event_banner(ctx: &Context, word: &str) -> rbr_image::Image {
    art(ctx, "banner", || crate::rallyart::banner(word))
}

fn banner(d: &mut Drawn, finish: bool, p: P, r: [f64; 2], f: [f64; 2], ctx: &Context) {
    for x in [-2.05, 2.05] {
        post(&mut d.steel, [p[0] + r[0] * x, p[1] + r[1] * x, p[2]], 2.4, 0.03, None);
    }
    let (key, word) = if finish { ("rally_banner_finish", "FINISH") } else { ("rally_banner_start", "START") };
    // With the stage's rally art both cloths carry the event's banner.
    let key = if ctx.rally_art.is_some() { "rally_event_banner" } else { key };
    let xy = ([-2., 2.], [1.2, 2.2]);
    picture(d, (key, || event_banner(ctx, word)), p, r, f, xy, 0.01);
    picture(d, (key, || event_banner(ctx, word)), p, [-r[0], -r[1]], [-f[0], -f[1]], xy, 0.01);
}

/// The marshals' tent: four legs 3 m apart, a white canopy from 2 m to its peak at 3 m, a table under it.
fn gazebo(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2]) {
    let at = |x: f64, y: f64, z: f64| [p[0] + r[0] * x + f[0] * y, p[1] + r[1] * x + f[1] * y, p[2] + z];
    let corners = [[-1.5, -1.5], [1.5, -1.5], [1.5, 1.5], [-1.5, 1.5]];
    for c in corners {
        post(&mut d.steel, at(c[0], c[1], 0.), 2.05, 0.025, None);
    }
    // The valance, then the roof's four slopes.
    cuboid(&mut d.white, at(0., 0., 2.1), r, f, [1.55, 1.55], 0.15, None);
    let peak = at(0., 0., 3.);
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let (a, b) = (at(a[0] * 1.03, a[1] * 1.03, 2.25), at(b[0] * 1.03, b[1] * 1.03, 2.25));
        let out = [(a[0] + b[0]) / 2. - p[0], (a[1] + b[1]) / 2. - p[1], 3.];
        d.white.push(quad([a, b, peak, peak], [[0.5; 2]; 4], out, None)[0]);
    }
    // A folding table with the clock's box on it.
    cuboid(&mut d.white, at(0., 0.6, 0.72), r, f, [0.9, 0.35], 0.04, None);
    for (x, y) in [(-0.8, 0.35), (0.8, 0.35), (-0.8, 0.85), (0.8, 0.85)] {
        post(&mut d.steel, at(x, y, 0.), 0.7, 0.015, None);
    }
    cuboid(&mut d.yellow, at(0.3, 0.6, 0.86), r, f, [0.15, 0.1], 0.2, None);
}

/// Three legs from the ground to `top` m over `p`, 0.3 m out at their feet.
fn tripod(d: &mut Drawn, p: P, top: f64) {
    for k in 0..3 {
        let a = std::f64::consts::TAU * (f64::from(k) / 3. + 0.08);
        tube(
            &mut d.black,
            [p[0] + 0.3 * a.cos(), p[1] + 0.3 * a.sin(), p[2] - 0.03],
            [p[0], p[1], p[2] + top],
            0.012,
            0.012,
            4,
            false,
            None,
        );
    }
}

/// The start's lights: a black box 0.25 x 0.6 m on a tripod at eye height, five lamps down its face, the lowest
/// green (the others red).
fn start_lights(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2]) {
    tripod(d, p, 1.25);
    cuboid(&mut d.black, [p[0], p[1], p[2] + 1.3], r, f, [0.125, 0.06], 0.6, None);
    for k in 0..5 {
        let y = 1.28 + 0.115 * f64::from(k);
        let lamp = if k == 0 { &mut d.bale[1] } else { &mut d.red };
        board(lamp, p, r, f, [-0.045, 0.045], [y, y + 0.085], 0.065);
    }
}

/// A timing beam: a yellow box 0.15 m across on a tripod 0.6 m high, its dark eye towards `f` (across the road).
fn timing_beam(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2]) {
    tripod(d, p, 0.6);
    cuboid(&mut d.yellow, [p[0], p[1], p[2] + 0.65], r, f, [0.075, 0.075], 0.12, None);
    board(&mut d.black, p, r, f, [-0.03, 0.03], [0.58, 0.64], 0.08);
}

/// A spectator's car on `p`, its bonnet towards `f`, on the ground's slope; left out where it would stand in a hedge,
/// a house, against a trunk, on the paved strip or on ground too steep to park on.
fn parked_car(d: &mut Drawn, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>, ctx: &Context) {
    // The car's ground about `q`: its middle's height (settled so no wheel floats) and the slope along and across, per
    // metre; `None` where it cannot stand.
    let stand = |q: [f64; 2]| -> Option<(f64, [f64; 2])> {
        let at = |x: f64, y: f64| [q[0] + f[0] * x + r[0] * y, q[1] + f[1] * x + r[1] * y];
        let probe = [at(0., 0.), at(2.1, 0.9), at(2.1, -0.9), at(-2.1, 0.9), at(-2.1, -0.9)];
        if probe.iter().any(|c| (ctx.blocked)(c[0], c[1]) || (ctx.clear)(c[0], c[1]) < 0.5) {
            return None;
        }
        let z = probe.iter().map(|c| (ctx.ground)(c[0], c[1])).collect::<Option<Vec<f64>>>()?;
        let tilt = [((z[1] + z[2]) - (z[3] + z[4])) / 2. / 4.2, ((z[1] + z[3]) - (z[2] + z[4])) / 2. / 1.8];
        if tilt[0].abs() > 0.2 || tilt[1].abs() > 0.15 {
            return None;
        }
        let low = z
            .iter()
            .skip(1)
            .zip([[2.1, 0.9], [2.1, -0.9], [-2.1, 0.9], [-2.1, -0.9]])
            .map(|(h, c)| h - (z[0] + tilt[0] * c[0] + tilt[1] * c[1]))
            .fold(0., f64::min);
        Some((z[0] + low, tilt))
    };
    // Where it is put, else moved back up to 6 m (1.5 m on at most: a car facing the road keeps off the people at its
    // tape) and a little across to stand free.
    // Not on another car: no middle within a car's length along this one and its width and a gap across.
    let parked = &d.parked;
    let clear_of_cars = |q: [f64; 2]| {
        parked.iter().all(|c| {
            let v = [c[0] - q[0], c[1] - q[1]];
            (v[0] * f[0] + v[1] * f[1]).abs() >= 4.6 || (v[0] * r[0] + v[1] * r[1]).abs() >= 2.2
        })
    };
    let tries = [0., -1.5, 1.5, -3., -4.5, -6.].into_iter().flat_map(|x| [0., 0.6, -0.6].map(|y| (x, y)));
    let Some((q, (z, tilt))) = tries
        .map(|(x, y)| [p[0] + f[0] * x + r[0] * y, p[1] + f[1] * x + r[1] * y])
        .filter(|&q| clear_of_cars(q))
        .find_map(|q| stand(q).map(|g| (q, g)))
    else {
        return;
    };
    d.parked.push(q);
    let p = [q[0], q[1], z];
    let mut car = crate::parkedcar::car(p, r, f, tilt);
    // The flat colours' own swatch (a corner's would bleed the next colour in), a tone of their jitter by place.
    let tone = (hash(place_seed(p[0], p[1]), 82) * wear::JITTER_TONES as f64) as usize % wear::JITTER_TONES;
    for list in [&mut car.body, &mut car.dark, &mut car.hub, &mut car.front_lamps, &mut car.rear_lamps] {
        wear::retone(list, tone, wear::JITTER_TONES);
    }
    // The paint: white and grey most, then blue, red and black.
    let paint = match (hash(place_seed(p[0], p[1]), 81) * 7.) as usize {
        0 | 1 => &mut d.white,
        2 | 3 => &mut d.steel,
        4 => &mut d.blue,
        5 => &mut d.red,
        _ => &mut d.black,
    };
    paint.extend(car.body);
    d.black.extend(car.dark);
    d.steel.extend(car.hub);
    d.white.extend(car.front_lamps);
    d.red.extend(car.rear_lamps);
    if let Some(m) = wall {
        cuboid(&mut d.collision, p, f, r, [2.1, 0.9], 1.4, Some(m));
    }
}

/// Draws `item` at `p` facing `f`; `wall` is the collision surface (water barriers and square bales). Returns the
/// people drawn.
pub fn draw(d: &mut Drawn, item: Item, p: P, r: [f64; 2], f: [f64; 2], wall: Option<u32>, ctx: &Context) -> usize {
    match item {
        Item::Crowd(_) | Item::Marshal { .. } | Item::Photographer | Item::Starter => {
            return people(d, item, p, r, f, ctx)
        }
        Item::Arch(span) => arch(d, f64::from(span) / 10., p, r, f, ctx),
        Item::FeatherFlag => feather_flag(d, p, r, f, ctx),
        Item::Board { arrow, orange } => arrow_board(d, arrow, orange, p, r, f),
        Item::AntiCutBoard => anticut_board(d, p, r, f),
        Item::AntiCutPost => anticut_post(d, p),
        Item::AntiCutBeacon => anticut_beacon(d, p, r, f),
        Item::Control { face, warning } => control_board(d, face, warning, p, r, f),
        Item::Banner { finish } => banner(d, finish, p, r, f, ctx),
        // No tent in a hedge, a house or the road: it moves up to 10 m along the road to stand free, or is left out.
        Item::Gazebo => {
            let free = |q: [f64; 2]| {
                let at = |x: f64, y: f64| [q[0] + r[0] * x + f[0] * y, q[1] + r[1] * x + f[1] * y];
                [at(0., 0.), at(-1.5, -1.5), at(1.5, -1.5), at(1.5, 1.5), at(-1.5, 1.5)]
                    .iter()
                    .all(|c| !(ctx.blocked)(c[0], c[1]) && (ctx.clear)(c[0], c[1]) >= 0.3)
            };
            let spot = [0., 5., -5., 10., -10.].iter().map(|k| [p[0] + r[0] * k, p[1] + r[1] * k]).find(|&q| free(q));
            if let Some((q, z)) = spot.and_then(|q| Some((q, (ctx.ground)(q[0], q[1])?))) {
                gazebo(d, [q[0], q[1], z], r, f);
            }
        }
        Item::StartLights => start_lights(d, p, r, f),
        Item::TimingBeam => timing_beam(d, p, r, f),
        Item::Car => parked_car(d, p, r, f, wall, ctx),
        Item::WaterBarrier { red } => {
            let out = if red { &mut d.red } else { &mut d.white };
            cuboid(out, p, r, f, [0.5, 0.225], 0.5, None);
            cuboid(out, [p[0], p[1], p[2] + 0.5], r, f, [0.48, 0.14], 0.3, None);
            if let Some(m) = wall {
                cuboid(&mut d.collision, p, r, f, [0.5, 0.225], 0.8, Some(m));
            }
        }
        Item::SquareBale => {
            // No bale in a hedge, a house or against a trunk: it is left out.
            let at = |x: f64, y: f64| [p[0] + r[0] * x + f[0] * y, p[1] + r[1] * x + f[1] * y];
            if [at(0., 0.), at(-1.2, -0.6), at(1.2, -0.6), at(1.2, 0.6), at(-1.2, 0.6)]
                .iter()
                .any(|c| (ctx.blocked)(c[0], c[1]))
            {
                return 0;
            }
            let shape = crate::strawbale::square(p, r, f, [1.2, 0.6], 0.9);
            crate::props::textured(d, "rally_straw_square", crate::rallyart::straw_square).extend(shape.side);
            crate::props::textured(d, "rally_straw_cut", crate::rallyart::straw_cut).extend(shape.end);
            if let Some(m) = wall {
                cuboid(&mut d.collision, p, r, f, [1.2, 0.6], 0.9, Some(m));
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::{build, Kind, Spec};

    fn flat(_: f64, _: f64) -> Option<f64> {
        Some(10.)
    }

    /// The road runs along n = 0, its paved strip |n| < 3; a rally tape at n = 6 if `tapes`. Small groups as figures.
    fn drawn(item: Item, n: f64, tapes: &[Vec<[f64; 2]>]) -> Drawn {
        drawn_as(item, n, tapes, true)
    }

    fn drawn_as(item: Item, n: f64, tapes: &[Vec<[f64; 2]>], rally_figures: bool) -> Drawn {
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let reach = |_: f64, n: f64| n.abs();
        let ctx = Context {
            ground: &flat,
            clear: &clear,
            reach: &reach,
            travel: &|_, _| [1., 0.],
            wall: 7,
            faces: None,
            tapes,
            // A hedge 2.5 m deep along the road, 20 m out.
            blocked: &|_, n| (20. ..22.5).contains(&n),
            rally_art: None,
            rally_figures,
            wrapped_bales: false,
        };
        // Facing the road (south).
        build(&[Spec { kind: Kind::Rally(item), e: 0., n, face: Some([0., -1.]), exact: true }], &[], &[], &ctx)
    }

    #[test]
    fn ids_parse_to_items_and_others_do_not() {
        assert_eq!(Item::parse("rally/crowd_60"), Some(Item::Crowd(60)));
        assert_eq!(Item::parse("rally/crowd_0"), None);
        assert_eq!(Item::parse("rally/crowd_201"), None);
        assert_eq!(Item::parse("rally/marshal"), Some(Item::Marshal { yellow: false, pair: false }));
        assert_eq!(Item::parse("rally/marshal_yellow_pair"), Some(Item::Marshal { yellow: true, pair: true }));
        assert_eq!(Item::parse("rally/marshal_red"), None);
        assert_eq!(Item::parse("rally/arrow_right_orange"), Some(Item::Board { arrow: Arrow::Right, orange: true }));
        assert_eq!(Item::parse("rally/caution"), Some(Item::Board { arrow: Arrow::Caution, orange: false }));
        assert_eq!(Item::parse("rally/anticut_board"), Some(Item::AntiCutBoard));
        assert_eq!(Item::parse("rally/anticut_beacon"), Some(Item::AntiCutBeacon));
        assert_eq!(Item::parse("rally/water_barrier_white"), Some(Item::WaterBarrier { red: false }));
        assert_eq!(Item::parse("rally/bale_square"), Some(Item::SquareBale));
        assert_eq!(Item::parse("rally/tc_finish_warning"), Some(Item::Control { face: Face::Finish, warning: true }));
        assert_eq!(Item::parse("rally/tc_zone_end"), Some(Item::Control { face: Face::ZoneEnd, warning: false }));
        assert_eq!(Item::parse("rally/banner_finish"), Some(Item::Banner { finish: true }));
        assert_eq!(Item::parse("rally/gazebo"), Some(Item::Gazebo));
        assert_eq!(Item::parse("rally/arch_78"), Some(Item::Arch(78)));
        assert_eq!(Item::parse("rally/arch_5"), None);
        assert_eq!(Item::parse("rally/starter"), Some(Item::Starter));
        assert_eq!(Item::parse("rally/tc_radio"), Some(Item::Control { face: Face::Radio, warning: false }));
        assert_eq!(Item::parse("rally/start_lights"), Some(Item::StartLights));
        assert_eq!(Item::parse("rally/timing_beam"), Some(Item::TimingBeam));
        assert_eq!(Item::parse("polyhaven/bale_square"), None);
        assert_eq!(Item::parse("rally/bale_square_orange"), None);
    }

    #[test]
    fn a_crowd_stands_in_loose_clumps_over_its_footprint() {
        for n in [5usize, 20, 60] {
            let spots = crowd_layout(n, 42);
            assert_eq!(spots.len(), n);
            assert_eq!(spots, crowd_layout(n, 42), "the same each build");
            let xs: Vec<f64> = spots.iter().map(|s| s.0[0]).collect();
            let span = xs.iter().fold(f64::MIN, |a, &b| a.max(b)) - xs.iter().fold(f64::MAX, |a, &b| a.min(b));
            assert!(
                span <= (n as f64 * CROWD_SPREAD).max(1.5) + 1e-9 && span > 0.4 * n as f64 * CROWD_SPREAD,
                "{n}: {span}"
            );
            assert!(spots.iter().all(|(p, turn)| (-CROWD_DEPTH..=0.).contains(&p[1]) && turn.abs() <= 40.));
            // Not a ruler line: the depths differ.
            let deep = spots.iter().map(|s| s.0[1]).fold(f64::MAX, f64::min);
            assert!(deep < -0.5, "{n}: {deep}");
            // Gaps: somewhere two neighbours across the front stand over a metre apart.
            let mut sorted = xs.clone();
            sorted.sort_by(f64::total_cmp);
            assert!(sorted.windows(2).any(|w| w[1] - w[0] > 0.6), "{n}");
        }
    }

    #[test]
    fn people_are_cheap_stand_on_their_ground_off_the_road_and_never_collide() {
        let d = drawn(Item::Crowd(20), 8., &[]);
        assert_eq!(d.figures, 20);
        let per = d.people.len() / d.figures;
        assert!((90..=300).contains(&per), "{per} triangles a figure");
        assert!(d.collision.is_empty());
        let zs: Vec<f64> = d.people.iter().flat_map(|t| t.pos).map(|p| p[2]).collect();
        let (lo, hi) = zs.iter().fold((f64::MAX, f64::MIN), |(a, b), &z| (a.min(z), b.max(z)));
        // (an umbrella reaches a third of a metre over its holder)
        assert!(lo >= 10. - 0.2 && hi <= 10. + 2.3, "{lo} {hi}");
        // UVs pick colours of the palette strip.
        assert!(d.people.iter().all(|t| t.uv[0][1] == 0.5 && t.uv[0][0] > 0. && t.uv[0][0] < 1.));
        // A crowd on the edge of the road loses those within reach of the paved strip.
        let edge = drawn(Item::Crowd(20), 3.2, &[]);
        assert!(edge.figures < 20);
        // (an umbrella's rim reaches further from its holder's feet than an arm)
        assert!(edge.people.iter().flat_map(|t| t.pos).all(|p| p[1] > 3. + ROAD_KEEP - 0.8));
    }

    #[test]
    fn people_stand_a_metre_behind_a_tape_near_them() {
        let tape = vec![vec![[-20., 6.], [20., 6.]]];
        let d = drawn(Item::Crowd(20), 5.5, &tape);
        assert_eq!(d.figures, 20);
        // Every figure's feet stand at n >= 7 (people are at most about 0.5 m wide about their foot).
        let feet = d.people.iter().flat_map(|t| t.pos).filter(|p| p[2] < 10.05).map(|p| p[1]);
        let front = feet.fold(f64::MAX, f64::min);
        assert!(front > 7. - 0.3, "{front}");
        let clear = |_: f64, n: f64| n.abs() - 3.;
        assert_eq!(behind_tapes([0., 9.], &tape, &clear), [0., 9.]);
        assert_eq!(behind_tapes([0., 5.], &tape, &clear), [0., 7.]);
    }

    #[test]
    fn nobody_stands_in_a_hedge_and_no_tent() {
        let d = drawn_as(Item::Crowd(12), 21., &[], false);
        assert!(d.figures >= 10, "{}", d.figures);
        let feet = d.people.iter().flat_map(|t| t.pos).filter(|p| p[2] < 10.05).map(|p| p[1]);
        assert!(feet.clone().all(|n| !(20.4..22.1).contains(&n)), "feet in the hedge");
        // Most step towards the road, before the hedge.
        assert!(feet.clone().filter(|&n| n < 20.4).count() > feet.count() / 2);
        assert!(drawn_as(Item::Gazebo, 21., &[], false).white.is_empty());
        assert!(!drawn_as(Item::Gazebo, 12., &[], false).white.is_empty());
    }

    #[test]
    fn an_arch_spans_the_road_and_the_starter_stands_before_the_tape() {
        // The paved strip is |n| < 3: an arch of 7.8 m at the road's middle leaves the asphalt free under 4 m.
        let d = drawn_as(Item::Arch(78), 0., &[], false);
        let all = || d.black.iter().chain(&d.steel).flat_map(|t| t.pos);
        assert!(all().filter(|p| p[2] < 10. + 2.9).all(|p| p[0].abs() > 3.3), "a leg over the asphalt");
        // Over the asphalt nothing hangs under 3.4 m.
        assert!(all().filter(|p| p[0].abs() < 3.).all(|p| p[2] > 10. + 3.4));
        let high = all().map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((14.6..14.9).contains(&high), "{high}");
        let cloth = d.pieces.iter().find(|q| q.key == "rally_arch").expect("the arch's picture");
        assert_eq!(cloth.triangles.len(), 2 * 2);
        let flag = drawn_as(Item::FeatherFlag, 5., &[], false);
        let cloth = flag.pieces.iter().find(|q| q.key == "rally_flag").expect("the flag's cloth");
        let tip = cloth.triangles.iter().flat_map(|t| t.pos).map(|p| p[2]).fold(f64::MIN, f64::max);
        // (a standing prop leans a little: `props::weather`)
        assert!((tip - 13.6).abs() < 0.06, "{tip}");
        assert!(cloth.triangles.iter().flat_map(|t| t.uv).all(|uv| uv.iter().all(|v| (-1e-4..=1.0001).contains(v))));
        // A tape at n = 6: a marshal at 4.2 is moved behind it, the starter is not.
        let tape = vec![vec![[-20., 6.], [20., 6.]]];
        let feet = |d: &Drawn| d.people.iter().flat_map(|t| t.pos).map(|p| p[1]).fold(f64::MAX, f64::min);
        assert!(feet(&drawn_as(Item::Marshal { yellow: true, pair: false }, 4.2, &tape, false)) > 6.5);
        assert!(feet(&drawn_as(Item::Starter, 4.2, &tape, false)) < 4.8);
    }

    #[test]
    fn boards_and_posts_do_not_collide_and_barriers_and_square_bales_do() {
        for item in [
            Item::Board { arrow: Arrow::Left, orange: false },
            Item::Board { arrow: Arrow::Caution, orange: true },
            Item::AntiCutBoard,
            Item::AntiCutPost,
            Item::AntiCutBeacon,
        ] {
            let d = drawn(item, 5., &[]);
            assert!(d.collision.is_empty(), "{item:?}");
            assert!(!d.black.is_empty() || !d.red.is_empty(), "{item:?}");
        }
        assert!(!drawn(Item::Board { arrow: Arrow::Right, orange: true }, 5., &[]).orange.is_empty());
        let board = drawn(Item::AntiCutBoard, 5., &[]);
        // The red bands cover about half the 1.0 x 0.5 m board.
        let area: f64 = board
            .red
            .iter()
            .map(|t| {
                let [a, b, c] = t.pos;
                ((b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])).abs() / 2.
            })
            .sum();
        assert!((area - 0.25).abs() < 0.06, "{area}");
        for item in [Item::WaterBarrier { red: true }, Item::SquareBale] {
            let d = drawn(item, 5., &[]);
            assert!(!d.collision.is_empty() && d.collision.iter().all(|t| t.material == Some(7)), "{item:?}");
        }
        // A car in the hedge moves along its length out of it, one on the paved strip off it.
        let car = drawn(Item::Car, 21., &[]);
        let ns: Vec<f64> = car.black.iter().chain(&car.white).flat_map(|t| t.pos).map(|p| p[1]).collect();
        assert!(car.black.iter().all(|t| t.uv.iter().all(|uv| uv[1] == 0.5)), "on a swatch's middle");
        assert!(!ns.is_empty() && ns.iter().all(|n| !(20. ..22.5).contains(n)), "{ns:?}");
        let off = drawn(Item::Car, 1., &[]);
        assert!(off.black.iter().flat_map(|t| t.pos).all(|p| p[1].abs() > 3.4), "moved off the paved strip");
        // Two cars put on one place: the second moves off the first.
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let ctx = Context {
            ground: &flat,
            clear: &clear,
            reach: &|_, n| n.abs(),
            travel: &|_, _| [1., 0.],
            wall: 7,
            faces: None,
            tapes: &[],
            blocked: &|_, _| false,
            rally_art: None,
            rally_figures: true,
            wrapped_bales: false,
        };
        let two: Vec<Spec> = (0..2)
            .map(|_| Spec { kind: Kind::Rally(Item::Car), e: 0., n: 10., face: Some([0., -1.]), exact: true })
            .collect();
        let d = build(&two, &[], &[], &ctx);
        assert_eq!(d.parked.len(), 2);
        assert!((d.parked[0][1] - d.parked[1][1]).abs() >= 4.6, "{:?}", d.parked);
        // A bale in the hedge is left out, one with a corner in it too.
        for n in [21., 19.6] {
            let d = drawn(Item::SquareBale, n, &[]);
            assert!(d.collision.is_empty() && d.pieces.is_empty(), "{n}");
        }
    }

    #[test]
    fn marshals_photographers_and_small_groups_are_the_renderers_figures() {
        let pair = drawn(Item::Marshal { yellow: false, pair: true }, 6., &[]);
        assert!(pair.people.is_empty() && pair.figures == 0);
        assert_eq!(pair.crowd.iter().map(|f| f.kind).collect::<Vec<_>>(), ["marshal"; 2]);
        // Facing the road (south) within 15 degrees, on the ground.
        assert!(pair.crowd.iter().all(|f| (f.yaw - 180.).abs() <= 15. && f.at[2] == 10.), "{:?}", pair.crowd);
        assert_eq!(drawn(Item::Photographer, 6., &[]).crowd[0].kind, "photographer");
        let five = drawn(Item::Crowd(FIGURES_MAX), 8., &[]);
        assert!(five.people.is_empty() && five.crowd.len() == 5 && five.crowd.iter().all(|f| f.kind == "spectator"));
        assert!(drawn(Item::Crowd(FIGURES_MAX + 1), 8., &[]).crowd.is_empty());
        // `--rally-people mesh` (the default) draws them all, in vests.
        let mesh = drawn_as(Item::Marshal { yellow: true, pair: true }, 6., &[], false);
        assert!(mesh.crowd.is_empty() && mesh.figures == 2 && mesh.people.iter().any(|t| t.uv[0] == tone(VESTS[1])));
        let json = String::from_utf8(crowd_json(&pair.crowd[..1], [-100., 50.])).unwrap();
        let rows: serde_json::Value = serde_json::from_str(&json).unwrap();
        let at = &rows[0]["at"];
        assert_eq!(rows[0]["kind"], "marshal");
        // Stage axes: east of the origin, height, north of it.
        assert!((at[0].as_f64().unwrap() - (pair.crowd[0].at[0] + 100.)).abs() < 0.01);
        assert_eq!(at[1], 10.);
        assert!((at[2].as_f64().unwrap() - (pair.crowd[0].at[1] - 50.)).abs() < 0.01);
    }

    #[test]
    fn tapes_and_nets_are_fnc_lines_in_stage_axes() {
        use crate::barriers::RallyLine;
        let lines = [
            RallyLine { net: false, feet: vec![[105., 52., 10.], [110., 52., 10.5]] },
            RallyLine { net: true, feet: vec![[100., 60., 9.], [100., 62.5, 9.]] },
        ];
        let file = rbr_formats::fnc::parse(&fnc(&lines, [100., 50.])).unwrap();
        let words = |g: &rbr_formats::fnc::FncGroup| [g.fence_type, g.post_type, g.material, g.rail_material];
        assert_eq!(file.groups.iter().map(words).collect::<Vec<_>>(), [[0, 4, 1, 0], [2, 5, 2, 0]]);
        assert_eq!(file.groups[0].posts[1].position, [10., 10.5, 2.]);
        let name = |t: &Vec<u8>| String::from_utf8_lossy(t).trim_end_matches('\0').to_string();
        assert_eq!(
            file.textures.iter().map(name).collect::<Vec<_>>(),
            ["mb_fencestolpe", "fence_tile02", "fence_tile01"]
        );
    }
}

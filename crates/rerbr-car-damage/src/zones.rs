//! Which part of the car a contact hit: the zone and functor table the car model's collision body gives.
//!
//! The game finds them by a probe (`CCar::Collide6000` 0x4e6000): the segment from the point 10 m out along the contact
//! point's body-frame position to the body-frame point (0, 0, 0.35), against the front faces of the model's `c_e_body` mesh (the
//! mesh NGP builds its body grid from). A face has a sample coordinate at each corner; the hit's interpolated
//! coordinate indexes two byte maps the model carries (`.sgc`'s body maps), whose bytes are the functor table (the first
//! map) and the zone (the second). Every car's model has them, retail, pack or converted, so a car's zones come from its
//! own model with no table of ours; the probe misses (both 0, no zone) where the mesh has no face on the line.
//! [`ZoneMap::probe`] is that probe on values; `tests/port.rs` runs it against the port's face sweep.

/// The body's collision mesh as the car loader emits it (`rbr_math::car_grids::CarMesh`, body id 1): the vertices in the
/// physics body frame (x left, y back, z up), the faces (three vertex indices, 0, three sample indices), the samples
/// (a coordinate pair per vertex, bytes) and the two maps (a size and size x size bytes each).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoneMap {
    pub vertices: Vec<[f32; 3]>,
    pub faces: Vec<[u8; 7]>,
    pub samples: Vec<[u8; 2]>,
    pub map_a: (u16, Vec<u8>),
    pub map_b: (u16, Vec<u8>),
}

/// The game's probe: its inner end in the body frame, and its segment's length, m (`Collide6000`).
const ORIGIN: [f32; 3] = [0.0, 0.0, 0.35];
const REACH: f32 = 10.0;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[2] * b[2] + a[1] * b[1]) + a[0] * b[0]
}

/// The segment from `start` along `delta` against the triangle's front face (`triangle::segment_triangle`): the
/// parameter along the segment and the barycentric weights of the second and third corners.
fn segment_triangle(start: [f32; 3], delta: [f32; 3], v: [[f32; 3]; 3]) -> Option<(f32, f32, f32)> {
    let (d1, d2) = (sub(v[1], v[0]), sub(v[2], v[0]));
    let n1 = cross(delta, d2);
    let f2 = dot(n1, d1);
    if !(1.0e-6 <= f2) {
        return None;
    }
    let t1 = sub(start, v[0]);
    let f1 = dot(t1, n1);
    if !(0.0 <= f1 && f1 <= f2) {
        return None;
    }
    let n2 = cross(t1, d1);
    let f1_next = dot(delta, n2);
    if !(0.0 <= f1_next && f1_next + f1 <= f2) {
        return None;
    }
    let w = 1.0 / f2;
    Some((dot(n2, d2) * w, w * f1, f1_next * w))
}

/// A map's byte at the row-major index, 0 outside the map.
fn map_byte(map: &(u16, Vec<u8>), index: i32) -> u8 {
    usize::try_from(index).ok().and_then(|i| map.1.get(i)).copied().unwrap_or(0)
}

/// The index of the point (x, y) in a map of side `size` (truncated, row-major).
fn table_index(size: u16, x: f32, y: f32) -> i32 {
    (y as i32).wrapping_mul(i32::from(size)).wrapping_add(x as i32)
}

impl ZoneMap {
    /// Whether the mesh carries zone maps (a model without them gives no zones).
    pub fn has_maps(&self) -> bool {
        !self.map_a.1.is_empty() && !self.map_b.1.is_empty() && !self.samples.is_empty()
    }

    /// The probe towards `point`, a position in the body frame: (functor table, zone), (0, 0) on a miss.
    pub fn probe(&self, point: [f32; 3]) -> (u8, u8) {
        let len = dot(point, point).max(0.0).sqrt();
        let scaled = if len <= 0.001 { [0.0; 3] } else { point.map(|x| x * (REACH / len)) };
        // `Collide6000` hands `EdgeEdge` the scaled direction first and the origin second: the segment runs inwards.
        let delta = sub(ORIGIN, scaled);
        for face in &self.faces {
            if face[3] == 0xFF {
                continue;
            }
            let vertex = |k: usize| self.vertices.get(usize::from(face[k])).copied();
            let (Some(a), Some(b), Some(c)) = (vertex(0), vertex(1), vertex(2)) else { continue };
            let Some((t, u, v)) = segment_triangle(scaled, delta, [a, b, c]) else { continue };
            if !(t > 1.0e-5 && t < 1.01) {
                continue;
            }
            let sample = |k: usize| self.samples.get(usize::from(face[4 + k])).copied().unwrap_or([0, 0]);
            let (r0, r1, r2) = (sample(0), sample(1), sample(2));
            let w = 1.0 - (v + u);
            let x = (((f32::from(r1[0]) * u) + (f32::from(r2[0]) * v)) + (f32::from(r0[0]) * w)) * (1.0 / 256.0);
            let y = (((f32::from(r0[1]) * w) + (f32::from(r1[1]) * u)) + (f32::from(r2[1]) * v)) * (1.0 / 256.0);
            let (wa, wb) = (f32::from(self.map_a.0), f32::from(self.map_b.0));
            let first = table_index(self.map_a.0, wa * x, wa * y);
            let second = table_index(self.map_b.0, wb * x, wb * y);
            return (map_byte(&self.map_a, first), map_byte(&self.map_b, second));
        }
        (0, 0)
    }
}

/// The zone of each octant of a hull ([`octant`]), by `(x > 0) << 2 | (y > 0) << 1 | (z > 0)` of the point from the hull's
/// centre in the body frame (x left, y back, z up: the nose is y < 0).
///
/// Ours (G), for a car whose model gives no zone maps. Which zones a hit near each corner raises is read off the
/// Fiesta Rally2's and the C2 S1600's maps (the area-weighted most common zone of each octant of their collision body,
/// `physics::crash_runs::zone_scan`), then made to agree with the zones' links: the nose's two zones are the ones whose
/// links run the radiator, the lamps and the engine bay (1 right, 7 left; 11 and 9 for the bonnet and wings above), the
/// rear's those the maps give (3 and 30 below, 17 and 21 above). The hit's functor table is 0 (a facet's property).
const OCTANTS: [u8; 8] = [
    1,  // right, nose, low
    11, // right, nose, high
    3,  // right, tail, low
    17, // right, tail, high
    7,  // left, nose, low
    9,  // left, nose, high
    30, // left, tail, low
    21, // left, tail, high
];

/// (functor table, zone) of the point `p`, a body-frame position from the hull's centre, for a car whose model has no zone
/// maps: the octant's zone ([`OCTANTS`], G), table 0.
pub fn octant(p: [f32; 3]) -> (u8, u8) {
    let index = usize::from(p[0] > 0.0) << 2 | usize::from(p[1] > 0.0) << 1 | usize::from(p[2] > 0.0);
    (0, OCTANTS[index])
}

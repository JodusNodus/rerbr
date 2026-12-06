//! The world-space dust trail (ours): density blobs (ellipsoids) fed from the wheel spray's dry-dust emission
//! ([`WheelSpray`](crate::particles::wheel_spray::WheelSpray)), with long lifetimes (tens of seconds) so the dust
//! hangs along the road and in earlier hairpins. Each blob grows, drifts with a simple constant wind plus a slight
//! settling, and fades. Capped at [`MAX_BLOBS`](super::MAX_BLOBS) in one storage buffer.

use super::{TILES, TILE_BLOBS, WIND};
use glam::{Mat4, Vec3, Vec4Swizzles};

/// A newborn dust blob from one dry-dust particle the wheel spray threw: its place and the particle's velocity.
/// Sparse (about one in sixteen of the plume's particles): the rate already carries the slip, the speed and the
/// ground, and a blob stands for the dust of many particles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DustBirth {
    pub centre: Vec3,
    pub velocity: Vec3,
}

/// How many of the dry-dust particles leave a blob ([`DustBirth`]).
pub(crate) const BIRTH_SHARE: f32 = 1.0 / 16.0;
/// A blob's life, seconds (tens of seconds, so the dust hangs), and its radii, metres, fresh and grown.
const LIFE: [f32; 2] = [12.0, 25.0];
const RADIUS: [f32; 2] = [0.6, 3.2];
/// How fast a blob takes up the wind, per second, and how fast its birth velocity dies.
const DRAG: f32 = 0.5;
/// One dust blob: where it is, how big, how old and how long it lives.
#[derive(Debug, Clone, Copy)]
struct Blob {
    centre: Vec3,
    velocity: Vec3,
    radius: f32,
    grown: f32,
    age: f32,
    life: f32,
}

/// The dust trail: the live blobs, oldest first.
#[derive(Debug, Default)]
pub(crate) struct DustTrail {
    blobs: Vec<Blob>,
}

impl DustTrail {
    pub(crate) fn new() -> DustTrail {
        DustTrail::default()
    }

    /// How many blobs are alive.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.blobs.len()
    }

    /// Adds `births` to the trail, dropping the oldest past [`MAX_BLOBS`](super::MAX_BLOBS).
    pub(crate) fn push(&mut self, births: Vec<DustBirth>) {
        self.blobs.reserve(births.len());
        for (n, birth) in births.into_iter().enumerate() {
            let count = self.blobs.len() as u32;
            self.blobs.push(Blob {
                centre: birth.centre,
                velocity: birth.velocity,
                radius: RADIUS[0],
                grown: RADIUS[0] + (RADIUS[1] - RADIUS[0]) * hash(n as u32, count),
                age: 0.0,
                life: LIFE[0] + (LIFE[1] - LIFE[0]) * hash(n as u32 ^ 0x9e37, count),
            });
        }
        let over = self.blobs.len().saturating_sub(super::MAX_BLOBS);
        self.blobs.drain(..over);
    }

    /// Ages the trail by `dt` seconds: blobs drift with the wind, settle slightly, grow and fade; the dead leave.
    pub(crate) fn update(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let wind = Vec3::from(WIND);
        for blob in &mut self.blobs {
            blob.age += dt;
            let drag = (-DRAG * dt).exp();
            blob.velocity = blob.velocity * drag + wind * (1.0 - drag);
            blob.centre += blob.velocity * dt;
            let grown = (blob.age / blob.life).clamp(0.0, 1.0);
            blob.radius = RADIUS[0] + (blob.grown - RADIUS[0]) * grown;
        }
        self.blobs.retain(|blob| blob.age < blob.life);
    }

    /// A blob's fade at `age` of `life` seconds: in over its first seconds, out over its last 40% (the shader's
    /// `dust_fade` copies this). The volume carries the lingering trail; the sprites carry the fresh dust at the
    /// wheels, so the fade-in keeps the young dense core out of the chase camera's face.
    fn fade(age: f32, life: f32) -> f32 {
        (age / 4.0).clamp(0.0, 1.0) * ((life - age) / (0.4 * life)).clamp(0.0, 1.0)
    }

    /// The blobs' density at `world`: each blob a smooth ellipsoid times its fade, thinned as it grows (the CPU
    /// twin of the light pass's `dust_at`, for the tests). A blob keeps its dust as it grows from [`RADIUS`]`[0]`:
    /// the peak falls with the volume, so the aged trail along the road stays a veil, not a wall. The extinction
    /// rides the light pass's uniform, so the two cannot drift apart.
    /// Where the summed density soft-caps: overlapping blobs shadow each other, so the tile's eight do not stack
    /// eight deep in the dense core (`DUST_CAP` in `volume.wgsl`). Only the dense core feels it: a lone blob peaks
    /// near 1, the aged veil far below.
    #[cfg(test)]
    pub(crate) const CAPPED: f32 = 0.3;

    #[cfg(test)]
    pub(crate) fn density_at(&self, world: Vec3) -> f32 {
        let mut density = 0.0;
        for blob in &self.blobs {
            let d2 = (world - blob.centre).length_squared() / (blob.radius * blob.radius).max(1e-6);
            if d2 >= 1.0 {
                continue;
            }
            let fall = 1.0 - d2;
            let thin = RADIUS[0] / blob.radius.max(1e-3);
            density += fall * fall * Self::fade(blob.age, blob.life) * thin * thin * thin;
        }
        Self::CAPPED * (1.0 - (-density / Self::CAPPED).exp())
    }

    /// Bins the blobs into screen tiles for the light pass: the tile buffer's counts, then each tile's blob indices
    /// (at most [`TILE_BLOBS`], nearest first). `eye` and `view_projection` are the frame's.
    pub(crate) fn bin(&self, eye: Vec3, view_projection: Mat4) -> Vec<u32> {
        let (tx, ty) = TILES;
        let mut counts = vec![0u32; tx * ty];
        let mut lists = vec![0u32; tx * ty * TILE_BLOBS];
        // Projected once, binned by tile; the light pass tests the blobs of its tile only. A blob joins every
        // tile its sphere touches, so no hard edge shows where its tile's list ends (the lists still hold the
        // nearest few: sorted by distance below). Fully faded blobs hold no tile.
        let mut order: Vec<(f32, usize, usize)> = Vec::with_capacity(self.blobs.len());
        for (n, blob) in self.blobs.iter().enumerate() {
            if Self::fade(blob.age, blob.life) <= 0.0 {
                continue;
            }
            let Some(ndc) = project(view_projection, blob.centre) else { continue };
            if ndc.x.abs() > 1.2 || ndc.y.abs() > 1.2 {
                continue;
            }
            // The sphere's NDC radius from the projection's scales and the view depth.
            let w = (view_projection * blob.centre.extend(1.0)).w.max(1e-3);
            let rx = blob.radius * view_projection.x_axis.x / w;
            let ry = blob.radius * view_projection.y_axis.y / w;
            let fx0 = ((ndc.x - rx) * 0.5 + 0.5) * tx as f32;
            let fx1 = ((ndc.x + rx) * 0.5 + 0.5) * tx as f32;
            // Rows count down from the top, as the light pass's froxels do (`froxel_ray`).
            let fy0 = (0.5 - (ndc.y + ry) * 0.5) * ty as f32;
            let fy1 = (0.5 - (ndc.y - ry) * 0.5) * ty as f32;
            if fx1 < 0.0 || fx0 >= tx as f32 || fy1 < 0.0 || fy0 >= ty as f32 {
                continue;
            }
            let at = blob.centre.distance_squared(eye);
            for y in (fy0 as usize).min(ty - 1)..=(fy1 as usize).min(ty - 1) {
                for x in (fx0 as usize).min(tx - 1)..=(fx1 as usize).min(tx - 1) {
                    order.push((at, y * tx + x, n));
                }
            }
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, tile, n) in order {
            let count = &mut counts[tile];
            if (*count as usize) < TILE_BLOBS {
                lists[tile * TILE_BLOBS + *count as usize] = n as u32;
                *count += 1;
            }
        }
        counts.extend(lists);
        counts
    }

    /// The blobs' attributes for the light pass: each blob its centre and radius, then its age and life (the shader's
    /// `dust_at` reads them through the tile lists).
    pub(crate) fn attributes(&self) -> Vec<[f32; 4]> {
        let mut out = Vec::with_capacity(2 * super::MAX_BLOBS);
        for blob in &self.blobs {
            out.push([blob.centre.x, blob.centre.y, blob.centre.z, blob.radius]);
            out.push([blob.age, blob.life, 0.0, 0.0]);
        }
        out.resize(2 * super::MAX_BLOBS, [0.0; 4]);
        out
    }
}

/// Projects `world` to normalized device coordinates (`None` behind the eye).
fn project(view_projection: Mat4, world: Vec3) -> Option<Vec3> {
    let clip = view_projection * world.extend(1.0);
    (clip.w > 0.0).then(|| clip.xyz() / clip.w)
}

/// A deterministic hash of two words, 0 to 1 (the blobs' sizes and lives vary but screenshots repeat).
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x85eb_ca6b) ^ b.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffffff) as f32 / 0x1000000 as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn birth(at: [f32; 3]) -> DustBirth {
        DustBirth { centre: Vec3::from(at), velocity: Vec3::ZERO }
    }

    #[test]
    fn blobs_grow_drift_settle_and_fade() {
        let mut trail = DustTrail::new();
        trail.push(vec![birth([0.0, 1.0, 0.0])]);
        assert_eq!(trail.len(), 1);
        // Fresh blobs fade in from nothing.
        assert_eq!(trail.density_at(Vec3::new(0.0, 1.0, 0.0)), 0.0);
        trail.update(2.0);
        let grown = trail.density_at(Vec3::new(0.3, 1.0, 0.1));
        assert!(grown > 0.0, "{grown}");
        // The wind carries the blob and it settles slightly; its radius grows towards its grown size.
        let at = trail.blobs[0].centre;
        assert!(at.x > 0.3 && at.y < 1.0, "{at:?}");
        let blob = trail.blobs[0];
        let want = RADIUS[0] + (blob.grown - RADIUS[0]) * (2.0 / blob.life);
        assert!((blob.radius - want).abs() < 1e-6 && blob.radius >= RADIUS[0]);
        // Past its life it leaves.
        trail.update(LIFE[1]);
        assert_eq!(trail.len(), 0);
        assert_eq!(trail.density_at(Vec3::new(10.0, 10.0, 10.0)), 0.0);
    }

    #[test]
    fn capped_like_the_shader() {
        assert_eq!(crate::shader_check::wgsl_const(super::super::SHADER, "DUST_CAP"), DustTrail::CAPPED as f64);
    }

    #[test]
    fn the_trail_dilutes_as_it_grows() {
        assert_eq!(crate::shader_check::wgsl_const(super::super::SHADER, "DUST_R0"), RADIUS[0] as f64);
        let mut trail = DustTrail::new();
        trail.push(vec![birth([0.0, 1.0, 0.0])]);
        trail.update(5.0);
        // Past its fade-in, the fresh blob is dense at its centre (soft-capped).
        trail.blobs[0].radius = RADIUS[0];
        let young = trail.density_at(trail.blobs[0].centre);
        let capped = DustTrail::CAPPED;
        assert!((young - capped * (1.0 - (-1.0 / capped).exp())).abs() < 1e-6, "{young}");
        // Grown to its full size, the same dust is a thin veil: the peak falls with the volume.
        trail.blobs[0].radius = RADIUS[1];
        let old = trail.density_at(trail.blobs[0].centre);
        let thin = RADIUS[0] / RADIUS[1];
        assert!((old - thin * thin * thin).abs() < 1e-4, "{old}");
        assert!(old < young / 30.0, "{old} {young}");
    }

    #[test]
    fn the_trail_is_capped_oldest_first() {
        let mut trail = DustTrail::new();
        for k in 0..super::super::MAX_BLOBS + 100 {
            trail.push(vec![birth([k as f32, 0.0, 0.0])]);
        }
        assert_eq!(trail.len(), super::super::MAX_BLOBS);
        assert_eq!(trail.blobs[0].centre.x, 100.0);
    }

    #[test]
    fn binning_holds_the_nearest_blobs_of_each_tile() {
        let eye = Vec3::new(0.0, 2.0, -10.0);
        let view_projection =
            crate::coords::perspective(1.2, 16.0 / 9.0, 0.1) * crate::coords::view_matrix(eye, Vec3::Z);
        let mut trail = DustTrail::new();
        for k in 0..20 {
            trail.push(vec![birth([0.0, 2.0, k as f32 * 5.0])]);
        }
        // Behind the eye: no tile.
        trail.push(vec![birth([0.0, 2.0, -20.0])]);
        // Fresh blobs fade in from nothing, so they hold no tile until they age.
        trail.update(2.0);
        let binned = trail.bin(eye, view_projection);
        let (tx, ty) = TILES;
        let (counts, lists) = binned.split_at(tx * ty);
        assert!(counts.iter().sum::<u32>() > 0);
        assert!(counts.iter().all(|&c| c <= TILE_BLOBS as u32));
        // The nearest blob of the middle tile comes first.
        let middle = (ty / 2 * tx + tx / 2) * TILE_BLOBS;
        assert_eq!(lists[middle], 0);
    }

    #[test]
    fn rows_count_down_from_the_top_as_the_froxels_do() {
        let eye = Vec3::new(0.0, 2.0, -10.0);
        let view_projection =
            crate::coords::perspective(1.2, 16.0 / 9.0, 0.1) * crate::coords::view_matrix(eye, Vec3::Z);
        let mut trail = DustTrail::new();
        // Low on the screen: under the eye's height, ahead.
        trail.push(vec![birth([0.0, -1.0, 0.0])]);
        trail.update(2.0);
        let binned = trail.bin(eye, view_projection);
        let (tx, ty) = TILES;
        let rows: Vec<usize> = (0..tx * ty).filter(|&t| binned[t] > 0).map(|t| t / tx).collect();
        assert!(!rows.is_empty() && rows.iter().all(|&row| row > ty / 2), "{rows:?}");
    }
}

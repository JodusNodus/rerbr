//! The froxel grid's shape and the slice-to-depth mapping, shared by the CPU and the shaders (`volume.wgsl`'s
//! `slice_depth` and `slice_span` copy these; [`crate::shader_check::wgsl_const`] ties the range to this module).

/// The volume's range, metres: from beside the eye out to where the analytic fog takes over. 800 m covers the dust
/// hanging along the road and in earlier hairpins, the sun's shafts through trees (the glow reads 350 m out) and the
/// fog rolling in, while the far land and the sky stay analytic. Beyond it the height fog's far part continues, so
/// there is no seam (the near part is cut in `height_fogged` when the volume runs; `notes/renderer.md`).
///
/// `NEAR` and the mapping below are the CPU twins of the shader's (`volume.wgsl`, `sky_lut.wgsl`), kept for the
/// tests: the GPU runs them, the CPU only checks their pairing ([`the_range_matches_the_shader`],
/// [`the_partition_at_the_range_has_no_seam`]).
#[cfg(test)]
pub(crate) const NEAR: f32 = 0.5;
pub(crate) const FAR: f32 = 800.0;
/// The slices over the range, exponential so the near froxels holding the dust are thin and the far ones cover the
/// fog's approach.
pub(crate) const SLICES: u32 = 64;
/// The froxels per render pixel: 160x90 at 1080p (the brief's suggested start), scaling with the render size.
const DIVISOR: u32 = 12;
/// The divisor on [`crate::renderer::Detail::Low`]: half the froxels each side (80x45 at 1080p, 107x60 at 1440p;
/// four times fewer light-pass threads).
const LOW_DIVISOR: u32 = 24;
/// The grid's bounds, froxels: below 80x45 the dust blobs alias, above 256x144 the light pass costs more than its
/// millisecond at 1440p (not measured: no GPU capture exists yet).
const MIN: (u32, u32) = (80, 45);
const MAX: (u32, u32) = (256, 144);

/// The grid for frames of `size` (the frame's render size) at `detail`: `(nx, ny)`, [`SLICES`] deep.
pub(crate) fn size((width, height): (u32, u32), low: bool) -> (u32, u32) {
    let divisor = if low { LOW_DIVISOR } else { DIVISOR };
    (width.div_ceil(divisor).clamp(MIN.0, MAX.0), height.div_ceil(divisor).clamp(MIN.1, MAX.1))
}

/// The light pass's workgroups for `grid` at 4x4x4 threads a group.
pub(crate) fn dispatch((nx, ny): (u32, u32)) -> (u32, u32, u32) {
    (nx.div_ceil(4), ny.div_ceil(4), SLICES.div_ceil(4))
}

/// The sub-slice jitter of `frame` (0 to 1): the slices step one eighth of a slice a frame, so the banding the
/// exponential slices would print on smooth fog averages out in the history. Deterministic, so screenshots repeat.
pub(crate) fn jitter(frame: u32) -> f32 {
    (frame % 8) as f32 / 8.0
}

/// The view distance, metres, of the middle of slice `i` (0-based) with `jitter` ([`jitter`]).
#[cfg(test)]
pub(crate) fn slice_depth(i: u32, jitter: f32) -> f32 {
    let t = (i as f32 + 0.5 + jitter - 0.5) / SLICES as f32;
    NEAR * (FAR / NEAR).powf(t)
}

/// The view distance of the boundary past slice `i` (`i` 0-based, `SLICES` the far plane): slice `i` spans
/// `boundary(i)` to `boundary(i + 1)`.
#[cfg(test)]
pub(crate) fn boundary(i: u32) -> f32 {
    NEAR * (FAR / NEAR).powf(i as f32 / SLICES as f32)
}

/// The length of slice `i` along the view ray, metres (unjittered edges; the jitter moves the sample, not the span).
#[cfg(test)]
pub(crate) fn slice_span(i: u32) -> f32 {
    boundary(i + 1) - boundary(i)
}

/// The optical depth of the height fog's medium from the eye to the view distance `d` along a ray whose heights over
/// the mist's base run from `h0` to `h1` (eye to `d`), with the mist's base density `density` per metre: the analytic
/// twin of `height_fog_cover_at` in `sky_lut.wgsl` (cover there is `1 - exp(-tau)`), so the tests hold the partition
/// at [`FAR`] to no seam: the volume integrates `tau(near..FAR)` numerically, the shader keeps `tau(FAR..d)`.
#[cfg(test)]
pub(crate) fn tau(density: f32, h0: f32, h1: f32, d: f32) -> f32 {
    let mean = if (h1 - h0).abs() < 1e-3 { 0.5 * (h0.exp() + h1.exp()) } else { (h0.exp() - h1.exp()) / (h1 - h0) };
    density * d * mean
}

/// How much of the mist covers the path past the volume's range: with the volume's transmittance to [`FAR`], the far
/// land fades exactly as the analytic fog alone did.
#[cfg(test)]
pub(crate) fn cover_beyond(density: f32, h0: f32, h_far: f32, h1: f32, d: f32) -> f32 {
    if d <= FAR {
        return 0.0;
    }
    // The segment's depth is the difference of the wholes (clamped as one: clamping each side first would erase an
    // opaque segment), and the cover is one minus its transmittance.
    let segment = (tau(density, h0, h1, d) - tau(density, h0, h_far, FAR)).clamp(0.0, 9.0);
    1.0 - (-segment).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_scales_with_the_render_size() {
        assert_eq!(size((1920, 1080), false), (160, 90));
        assert_eq!(size((2560, 1440), false), (214, 120));
        assert_eq!(size((1280, 720), false), (107, 60));
        // Clamped, so a small preview and 4K stay usable.
        assert_eq!(size((640, 360), false), (80, 45));
        assert_eq!(size((3840, 2160), false), (256, 144));
        // On Low detail the grid halves each side, still floored at MIN.
        assert_eq!(size((1920, 1080), true), (80, 45));
        assert_eq!(size((2560, 1440), true), (107, 60));
        assert_eq!(size((3840, 2160), true), (160, 90));
    }

    #[test]
    fn the_slices_run_exponentially_from_near_to_far() {
        assert!((boundary(0) - NEAR).abs() < 1e-6);
        assert!((boundary(SLICES) - FAR).abs() < 1e-3);
        // Thin beside the eye (the dust's froxels), deep at the range (the fog's approach).
        assert!(slice_span(0) < 0.1 && slice_span(SLICES - 1) > 40.0);
        let d0 = slice_depth(0, 0.5);
        assert!(d0 > boundary(0) && d0 < boundary(1));
        // The jitter moves the sample within the slice (its real range: frame 0 to frame 7).
        let (lo, hi) = (slice_depth(10, jitter(0)), slice_depth(10, jitter(7)));
        assert!(lo >= boundary(10) && hi <= boundary(11) && lo < hi);
    }

    #[test]
    fn the_partition_at_the_range_has_no_seam() {
        // A ray through uniform mist (eye at the base): the volume's share times the far share is the whole.
        let (density, h0, d) = (0.004, 0.0, 1500.0);
        let h1 = 0.0;
        let all = tau(density, h0, h1, d);
        let near = tau(density, h0, h0, FAR);
        let far = all - near;
        assert!(((-near).exp() * (-far).exp() - (-all).exp()).abs() < 1e-6);
        // The shader's far cover matches the optical depth past the range.
        let cover = cover_beyond(density, h0, h0, h1, d);
        assert!((cover - (1.0 - (-far).exp())).abs() < 1e-6);
        // Within the range the shader keeps nothing: the volume holds it all.
        assert_eq!(cover_beyond(density, h0, h0, h1, FAR), 0.0);
        assert_eq!(cover_beyond(density, h0, h0, h1, 100.0), 0.0);
        // Opaque mist clamps instead of overflowing.
        assert!((cover_beyond(0.05, h0, h0, h1, 2000.0) - (1.0 - (-9.0f32).exp())).abs() < 1e-6);
    }

    #[test]
    fn the_range_matches_the_shader() {
        assert_eq!(crate::shader_check::wgsl_const(super::super::SHADER, "VOLUME_FAR"), FAR as f64);
        assert_eq!(crate::shader_check::wgsl_const(super::super::SHADER, "VOLUME_NEAR"), NEAR as f64);
        assert_eq!(crate::shader_check::wgsl_const(super::super::SHADER, "VOLUME_SLICES"), SLICES as f64);
        // The storage holds every blob; the tiles only index the nearest few of each tile.
        assert!(super::super::TILES.0 * super::super::TILES.1 * super::super::TILE_BLOBS <= super::super::MAX_BLOBS);
        // The soft particles and the composite march the same slices.
        assert_eq!(crate::shader_check::wgsl_const(crate::effects::HEADER, "VOLUME_FAR"), FAR as f64);
        assert_eq!(crate::shader_check::wgsl_const(crate::effects::HEADER, "VOLUME_NEAR"), NEAR as f64);
        assert_eq!(crate::shader_check::wgsl_const(crate::effects::HEADER, "VOLUME_SLICES"), SLICES as f64);
        assert_eq!(crate::shader_check::wgsl_const(crate::post::SHADER, "VOLUME_FAR"), FAR as f64);
        assert_eq!(crate::shader_check::wgsl_const(crate::post::SHADER, "VOLUME_NEAR"), NEAR as f64);
        assert_eq!(crate::shader_check::wgsl_const(crate::post::SHADER, "VOLUME_SLICES"), SLICES as f64);
        // The shader keeps the analytic fog past the same range.
        assert_eq!(crate::shader_check::wgsl_const(crate::renderer::SHADER, "VOLUME_FAR"), FAR as f64);
    }
}

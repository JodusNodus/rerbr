// The froxel volume's grid, for the passes that fill it and those that march it (`volumetrics::grid`;
// `grid::the_range_matches_the_shader` holds the pairing): exponential depth slices over a range in metres.
const VOLUME_NEAR: f32 = 0.5;
const VOLUME_FAR: f32 = 800.0;
const VOLUME_SLICES: u32 = 64u;

// The slice coordinate (0 to 1 over the slices) of a view distance `d`: the jittered middle the light pass sampled,
// unjittered here (the jitter averages out in the history and is below the fog's frequency).
fn volume_slice(d: f32) -> f32 {
    let span = log(VOLUME_FAR / VOLUME_NEAR);
    return clamp(log(max(d, VOLUME_NEAR) / VOLUME_NEAR) / span, 0.0, 1.0);
}

// The lit map's depth coordinate of the slice coordinate `s`: the map stacks the air's slices (`own` false) under the
// dust's and the lamps' (`own` true), each held to its own half so the filtering never blends the two. Both hold linear
// light; they stay apart because a sky pixel takes the second alone (`volume_march` in `post.wgsl`: the sky carries its
// own mist).
fn volume_half(s: f32, own: bool) -> f32 {
    let c = clamp(s * f32(VOLUME_SLICES), 0.5, f32(VOLUME_SLICES) - 0.5) / f32(VOLUME_SLICES);
    return 0.5 * (c + select(0.0, 1.0, own));
}

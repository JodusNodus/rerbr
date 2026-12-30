// Unlit stage drawing. Texture 0 times vertex colour; with `second_texture` the second texture blends in by
// its alpha and the vertex alpha (`RLDoubleTexture`, `notes/formats.md` "Shaders and vertex layouts"). On the lit car draws the second
// texture is the scrape texture, blended in after the light by the vertex alpha, the scrape amount (`CarPaint1.pso`). The alpha test drops texels
// with alpha at or below `alpha_ref`. Textures 0 and 1 are sampled with the mip LOD bias `mip_bias` (D3D9
// `D3DSAMP_MIPMAPLODBIAS`: 0 or `stage::MIP_MAP_BIAS`). The matrix is the view-projection from `coords`
// (left-handed, depth 0 to 1); no axis is flipped here.

// The haze and the sky are renderer choices from the stage's `TrackSettings.ini` section (`atmosphere.rs`): linear
// fog by the distance to the eye, and a sky from the fog colour at the horizon to `zenith` overhead.
struct Frame {
    view_projection: mat4x4<f32>,
    inverse_view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    // rgb, and w the most the fog covers (0: not fogged).
    fog_color: vec4<f32>,
    // x start, y end (metres); z unused; w the depth scale of the physically based sky's haze (`sky_seen`:
    // `Superbowl_Scale` for the backdrop, else 1).
    fog_range: vec4<f32>,
    // x 1 when the sky's draw lays the volumetric clouds' image over the sky (`cloud_volume_over`, the main view), 2
    // their dome (`cloud_dome_over`, the reflections and mirrors); y 1 for the cubes the car mirrors, whose sky shows no
    // stars (`starry`), 2 for the probes, whose sky shows neither those nor the sun's and moon's discs (`sky`); z the
    // textures' mip bias when the temporal anti-aliasing upscales the frame (`Renderer::upscale_bias`);
    // w for the backdrop, how near the eye it is drawn at the least (`BACKDROP_NEAR`), else 0.
    haze: vec4<f32>,
    zenith: vec4<f32>,
    // The direction the sunlight travels; w = 1 to draw the sun's glow.
    sun: vec4<f32>,
    // The lit draws' ambient and sun colours (`Ambient*` times `Car_Ambient_Lighting`, `Diffuse*` times
    // `Car_Diffuse_Lighting`).
    ambient: vec4<f32>,
    diffuse: vec4<f32>,
    // The car's sun shadow map (renderer choice, `renderer::SHADOW_SIZE`): stage space to its clip space; x how much
    // the shadow darkens the stage (`Car_Shadow_Alpha`), y 1 when the map holds the car, z one filter step in map uv.
    shadow_matrix: mat4x4<f32>,
    shadow: vec4<f32>,
    // The contact shadow layer (`renderer::GROUND_REACH`): stage space to its clip space; x how much it darkens the
    // stage, y one filter step in map uv, z and w the near and far reach in map depth.
    ground_matrix: mat4x4<f32>,
    ground: vec4<f32>,
    // The uv rectangles (low xy, high xy) of the shadow map and the contact layer outside which their filters read no
    // car (`renderer::map_box`).
    shadow_box: vec4<f32>,
    ground_box: vec4<f32>,
    // x 1 when the reflection cube holds the stage around the car (`renderer::REFLECTION_SIZE`), else the sky is
    // reflected; y 1 in the in-car view (`renderer::Renderer::set_outside_view`); z 1 when the reflection probes are
    // baked (`surrounding`); w 1 when the surroundings cube holds the stage around the car (`paint_mirrored`).
    reflection: vec4<f32>,
    // x wetness (0 dry, 0.5 damp, 1 wet), y dirt level, z sun through the cabin windows,
    // w 1 for drizzle on damp ground (`puddled`).
    wetness: vec4<f32>,
    // xy the flowing water detail fade in metres (`renderer::reflection::WATER_DETAIL`), z 1 for the puddles
    // (`wet_plus`), w the screen dither's phase (`dither`: 0 still, else 1 to 16
    // a frame under the temporal anti-aliasing).
    enhance: vec4<f32>,
    // The sun's shadow cascades (renderer addition, `sun.rs`): stage space to each cascade's clip space; `sun_shadow`
    // x how much the shadow darkens (0: off), y the filter step in cascade uv, z 1 when they hold the overcast sky's
    // light from overhead instead (`renderer::Renderer::shadow_light`), w 1 when the sun's shadows are on at all (the
    // baked light maps are then not used, `sun.rs`); `sun_texels` a texel of each and of the far layer (w) in metres;
    // `sun_splits` the far distance of each, and w the far layer's reach, metres.
    sun_matrices: array<mat4x4<f32>, 4>,
    sun_shadow: vec4<f32>,
    sun_texels: vec4<f32>,
    sun_splits: vec4<f32>,
    // The world layer (`sun::world`, `world_lit`): stage space to its clip space, and x 1 with it, y its texel, metres.
    world_matrix: mat4x4<f32>,
    world_shadow: vec4<f32>,
    // x the time in seconds; z how hard rain lands on the wet roads and the water (`rain_rings`).
    wind: vec4<f32>,
    // Night (renderer addition, `night.wgsl`): x 1 at night, y 1 when the headlights' shadow map (`lamp_matrix`, stage
    // space to its clip space) is drawn into its layer of `sun_map` (`LAMP_LAYER`); the car's lamps. z 1 in a mirror's pass
    // (`mirrors.wgsl`). w the bake's open-ground vertex light (`night_albedo` in `night.wgsl`; 0 without relighting).
    night: vec4<f32>,
    lamp_matrix: mat4x4<f32>,
    lamps: array<Lamp, 8>,
    // Toward the sun the stage was baked with, and w how much vertex light it gave (0: off; `relight.rs`, ours).
    relight: vec4<f32>,
    // The drawn sun's colour times its strength, and w the share of the bake's ambient that stays.
    relight_light: vec4<f32>,
    // The ambient light's colour, and w how much the car's lamps light the stage by day (dusk; `relight.rs`).
    dusk: vec4<f32>,
    // The clouds (`cloud_volume.wgsl`, ours): x their cover (0 to 1), y the share of the panorama faded from (`cloud_over`), zw the wind's direction.
    clouds: vec4<f32>,
    // The physically based sky (`sky_lut.wgsl`, ours): x 1 when its tables are drawn, y the sine of the sun's true
    // elevation, z 1 in the stage's frame, w 1 when the height fog is the whole fog (`height_fog::is_volume`).
    skylight: vec4<f32>,
    // The height fog (`height_fogged` in `sky_lut.wgsl`, ours): x its density at the base, per metre (0: none), y its
    // scale height and z the base's height, metres, w the density at the eye over the base's.
    height_fog: vec4<f32>,
    // The car body's model space to stage space, for its parts kept in model space (`placed`).
    car_body: mat4x4<f32>,
    // The car's four reflection probes and in xy their blend, `probe_cells` at the body's origin once a frame
    // (`Probes::cells`): `car_cells`.
    car_probes: vec4<i32>,
    car_blend: vec4<f32>,
    // The moon's light on the stage at night (`Atmosphere::moonlight`), and w the night's level (1 under a clear sky,
    // less under cloud; `Atmosphere::night_level`), which the night sky takes.
    moon: vec4<f32>,
    // x unused, y the height over the eye the clouds' shadows are cast from (0: no volume), z the car's lowest height
    // and w 1 with a car (`ground_bounce`).
    occlusion: vec4<f32>,
    // The ground's maps' grid (`renderer::bounce::Ground`): its corner's x and z, columns and rows; 0 without them.
    ground_grid: vec4<f32>,
    // The day's light from the sky's tables (`skylight::DayLight`, `day_light` in `skylight.wgsl`), renderer units: the
    // sun's square on, w the pre-exposure (renderer units per cd/m2); the sky's above the horizon on up-facing ground, w
    // the gain from the tables' units (0 without the tables: at night, or without the sky).
    day_sun: vec4<f32>,
    day_sky: vec4<f32>,
    // Toward the sun, for the moon's lit side (`moon_shown`; opposite the moon for a full moon), and w 1 when the moon
    // is up (`Atmosphere::moon`).
    moon_disc: vec4<f32>,
    // The volumetric clouds' shadow map (`cloud_volume.wgsl`, ours): its corner's stage x and z, its side in metres,
    // and the height it was worked out at (the eye's); 0 without the volumetric clouds.
    cloud_shadow: vec4<f32>,
    // The car's dirt colour, and w the share of the paint's reflection it keeps (`dirt::Look`).
    car_dirt: vec4<f32>,
    // The car's wheels in its model space (`dirt::Wheels`): the front and rear axles' z (the front is -z), the hubs'
    // distance from the middle and height; then x the tyres' radius (0: none known), y the snow's share of the dirt, z how dirty the
    // body is, 0 to 1 (`dirt::Look::body`).
    car_wheels: vec4<f32>,
    car_soil: vec4<f32>,
    // How light gets into the cabin (`car::cabin::SunIn`): x the scale of the baked sun bounce, y the colour of the lit
    // dials' light (`dial_light`), z unused, w the faces' mean sky share; and where they see it, stage space, w the
    // share of the sun the glass lets in (`cabin_day_lit`).
    cabin: vec4<f32>,
    cabin_seen: vec4<f32>,
    // The stage's lamps (`stage_lamps.rs`, `street_sum` in `night.wgsl`, ours): their colour times how lit they are
    // (0 by day), w the eye's distance past which they are left out (they fade out before it); then each lamp's
    // position, w its intensity in the lamps' units (0: none), and the way its light falls (zero for every way).
    street_light: vec4<f32>,
    street: array<vec4<f32>, 32>,
    // Our grass's profile in this view (`grass::Level::in_view`, `grass_density`): its share near the eye, the metres it
    // stays full within, the metres from which it fades out and by which it has faded to none.
    grass: vec4<f32>,
    // The lamps' bounce off the ground (`lamp_bounce.rs`, `lamp_ground` in `night.wgsl`, ours): five patches, each a
    // position and its area (w 0: none) then its flux colour (lamp units times m2); last the ground's normal and w 1
    // when any patch is lit. The headlights' four first, then the rear lamps'.
    bounce: array<vec4<f32>, 11>,
    // The car's parts that move on their own, model space to stage space by slot (`renderer::parts`, `placement`).
    parts: array<mat4x4<f32>, 32>,
}

struct Mode {
    second_texture: u32,
    alpha_test: u32,
    alpha_ref: f32,
    mip_bias: f32,
    // 1: a cut-out (foliage, fences, spectators), including wire that blends in colour.
    cutout: u32,
    // 1: lit with `light` and `fresnel` (the car classes' settings), 2: lit glass, whose Fresnel term adds alpha.
    lit: u32,
    // 1: the water surface (`water_surface`).
    water: u32,
    // 1: a specular map in `specular_texture` (`road_shine`).
    specular: u32,
    // Ka, Kd, CookTorranceKs, CookTorranceM.
    light: vec4<f32>,
    // FresnelMin, FresnelMax, Kf; w 1 for a face that takes the body's dirt (`stage::Shade::dirt`, `body_dirt`).
    fresnel: vec4<f32>,
    // x 1: an emissive mask in `glow_texture` (`backlit`: a dial's, the start board's); y 1 when its alpha counts (not
    // DXT1); z 1 when it glows by day too (the start board's lamps).
    glow: vec4<f32>,
    // x a glass pane's share of the mud film (`stage::Shade::grime`), 0 for none; y the car face's role (`car_role`); z a
    // cabin face's albedo lift (`stage::Shade::albedo_lift`, `cabin_albedo`), 0 for none.
    car: vec4<f32>,
    // The near ground's detail window in texture 0's uv (low u and v, width and height; z 0 for none;
    // `terrain_detail`).
    detail: vec4<f32>,
    // A lit lamp's part's glow colour and, in w, its luminance (`stage::Shade::glow`, `lamp_shown`). On any other
    // face, w 0: the colour its emissive mask shines in where its car states one (`backlit`), zero for the mask's own.
    lamp: vec4<f32>,
    // x and y texture 0's and texture 1's bank shares (`terrain_detail::bank_shares`; `terrain_bank`); z 1 for the near
    // ground (`stage::DrawState::ground`, `detail_draw`) plus texture 0's deep loose layer's share; w its relief strength
    // (`puddles::relief_grains`).
    bank: vec4<f32>,
    // x a BTB normal map in `normal_texture`: 0 none, 1 on `uv0`, 2 on `uv1` (`stage::Surface::normal`, `bumped`); y the
    // slope's scale once z is rebuilt (`stage::NormalMap::doubled`), zw the uv scale the map is read at
    // (`stage::NormalMap::scale`).
    bump: vec4<f32>,
    // A BTB highlight's colour and, in w, its power; zero for none (`stage::Highlight`, `with_highlight`).
    highlight: vec4<f32>,
    // xy a BTB material's factors on the sky and bounce light and on the sun's (`stage::Light`, `own_light`); 1 for none.
    // z 1 for a converted stage's grass ground (`stage::DrawState::grass`, `grass_warmed`), w 1 for textures that hold the
    // surfaces' real reflectance (`stage::DrawState::measured`, `albedo_remap`).
    tint: vec4<f32>,
    // A BTB road's dry sheen: x its roughness, zero for none, y its strength (`stage::Sheen`, `with_sheen`).
    sheen: vec2<f32>,
    // The filtered alpha to wire coverage (`decals::wire_alpha`), zero on other draws.
    wire_scale: f32,
    padding: f32,
    // A multilayer material (`stage::Layers`, `layered`): x 0 none, 1 details at the world position, 2 at `uv0`, 3 at
    // `uv1`, 4 more where the weights are the vertex's; y magicMult; z how the layers mix (`textures.rs`), w its number.
    layer: vec4<f32>,
    // The second to fourth layers' contrast (`layer_risen`).
    layer_rise: vec4<f32>,
    // The details' (u, v) multipliers and offsets: layers R and G in the first vector, B and A in the second.
    layer_scale: array<vec4<f32>, 2>,
    layer_offset: array<vec4<f32>, 2>,
    // A converted car's material's finish (`car::cabin::finish_uniform`, `finish.wgsl`): x of the first the kind, 0 for
    // none.
    finish: array<vec4<f32>, 4>,
}

// False for a pipeline whose draws have no alpha test (`renderer::PipelineKey::alpha_test`): its shader then has no
// `discard`, so a tiled GPU can drop the fragments it hides before shading them.
override ALPHA_TEST: bool = true;
override PERF_SHADE: f32 = 0.0;
// The near ground's relief (`relief`; ours: `Enhance::relief`).
override RELIEF: bool = false;
// Paints where each relief material lies (`Relief::shown`; `RERBR_RELIEF=show`, for surveys).
override RELIEF_SHOW: bool = false;
// The pipeline's lit class (`renderer::textures::lit_class`, `mode.lit`): 0 the stage's, 1 to 4 the car's. Each
// pipeline is built with only its class's code; the code of the others held registers (on an M1 Pro every pixel ran
// several times slower for it). Past 4, `mode.lit` says at run time.
override LIT: u32 = 5u;

fn lit_class() -> u32 {
    if (LIT > 4u) {
        return mode.lit;
    }
    return LIT;
}

// The draw's features as its pipeline knows them (`renderer::textures::DrawFeatures`): the water stand-in, a specular
// map (the roads), a second texture, the near ground (its detail). Without `KNOWN` the draw's mode says at
// run time. As with `LIT`, the code of the features a pipeline never draws held registers.
override KNOWN: bool = false;
override DRAW_WATER: bool = false;
override DRAW_SPECULAR: bool = false;
override DRAW_SECOND: bool = false;
override DRAW_DETAIL: bool = false;
override DRAW_BUMP: bool = false;
override DRAW_HIGHLIGHT: bool = false;
override DRAW_SHEEN: bool = false;
override DRAW_LAYERS: bool = false;

// A car face's role (`stage::FaceRole`, the same numbers; 0 a body's).
const ROLE_WINDOW: u32 = 2u;
const ROLE_INTERIOR_GLASS: u32 = 3u;
const ROLE_WHEEL: u32 = 5u;
const ROLE_LENS: u32 = 6u;

fn car_role() -> u32 {
    return u32(mode.car.y + 0.5);
}

fn water_draw() -> bool {
    return select(mode.water != 0u, DRAW_WATER, KNOWN);
}

fn specular_draw() -> bool {
    return select(mode.specular != 0u, DRAW_SPECULAR, KNOWN);
}

fn second_draw() -> bool {
    return select(mode.second_texture != 0u, DRAW_SECOND, KNOWN);
}

fn detail_draw() -> bool {
    return select(mode.bank.z != 0.0, DRAW_DETAIL, KNOWN);
}

fn bump_draw() -> bool {
    return select(mode.bump.x != 0.0, DRAW_BUMP, KNOWN);
}

fn highlight_draw() -> bool {
    return select(mode.highlight.w != 0.0, DRAW_HIGHLIGHT, KNOWN);
}

fn sheen_draw() -> bool {
    return select(mode.sheen.x != 0.0, DRAW_SHEEN, KNOWN);
}

fn layers_draw() -> bool {
    return select(mode.layer.x != 0.0, DRAW_LAYERS, KNOWN);
}

// The draw's frame uniform (`renderer::uniforms::frame_index`): 0 the world's (the stage and the car), 2 the sky
// faces' (1, the sky's own draw, draws no mesh); past 2 the frame says at run time (`skylight.z`). As with `LIT`, the
// code of the other frames held registers.
override FRAME_KIND: u32 = 3u;

// The stage's own frame, not the sky faces'.
fn stage_frame() -> bool {
    if (FRAME_KIND > 2u) {
        return frame.skylight.z != 0.0;
    }
    return FRAME_KIND == 0u;
}

// The lit pipelines' view (`renderer::pipelines::PipelineKey::inside`): 1 in the car (the cockpit; `frame.reflection.y`
// 1), 0 outside it, past 1 `frame.reflection.y` says at run time. As with `LIT`, the code of the other view held
// registers.
override INSIDE: u32 = 2u;

fn in_car() -> bool {
    if (INSIDE > 1u) {
        return frame.reflection.y != 0.0;
    }
    return INSIDE == 1u;
}
// The car's lamps light the stage's draws (`renderer::PipelineKey::lamps`).
override LAMPS: bool = false;
// The lamps' bounce off the ground (`lamp_ground` in `night.wgsl`): off with `RERBR_NO_LAMP_BOUNCE`, for before and after captures.
override LAMP_BOUNCE: bool = true;
// The stage has our grass field (`renderer::Enhance::grass`, `grass.rs`): the ground under it is thatched (`thatch`).
override GRASS: bool = false;
// The main view's draws after the depth prepass read the sun's shadow from its mask (`sun_mask.wgsl`), at the pixel
// `fs_main` or `fs_clouded` shades (`renderer::sun_mask`).
override SUN_MASK: bool = false;
// How many levels finer the surroundings cube is than the 128-texel cube the levels below are counted in (1 at
// `Detail::Ultra`, 256 texels).
override CUBE_SHIFT: f32 = 0.0;
var<private> pixel: vec2<i32>;

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_map: texture_depth_2d_array;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var reflection_cube: texture_cube<f32>;
@group(0) @binding(4) var reflection_sampler: sampler;
// The surroundings cube (`Reflection`, ours): the stage around the car to the renderer's reach. The reflection cube
// holds the game's cells near the car, for the car's paint (`reflected`); what reads the car's surroundings reads this
// one.
@group(0) @binding(11) var surroundings_cube: texture_cube<f32>;
@group(0) @binding(5) var sun_map: texture_depth_2d_array;
// The ground's light seen from above (`bounce.rs`): per tile the sun's layer, then the sky's; and each grid cell's
// tile, or -1.
@group(0) @binding(14) var ground_light: texture_2d_array<f32>;
@group(0) @binding(15) var<storage, read> ground_tiles: array<i32>;
// The reflection probes (`renderer::probes`, ours): six layers each, and their grid.
@group(0) @binding(16) var probe_cubes: texture_cube_array<f32>;
@group(0) @binding(17) var<storage, read> probes: Probes;

struct Probes {
    // x and z of the grid's corner, its cell's side, metres; how much closer in height another pass has to be.
    grid: vec4<f32>,
    // The grid's columns and rows, the probes' count, the passes a cell holds.
    counts: vec4<u32>,
    // Each probe's height (`f32` bits), then each cell's passes, row by row: the nearest probe of each pass of the
    // route by the cell's centre, nearest first (`renderer/probes.rs`).
    data: array<u32>,
}
@group(0) @binding(18) var shadow_ranges: texture_2d_array<f32>;
// The volumetric clouds' shadow map (`renderer::cloud_volume`, ours): each texel how much of the sun a cloud takes
// at the ground under it (`volume_shadow`), read by `cloud_shadow` when the volume is shown. In the frame's group so
// that every draw reads it; the vertex stage samples it (`vs_clouded`).
@group(0) @binding(19) var cloud_shadow_map: texture_2d<f32>;
@group(0) @binding(20) var cloud_shadow_sampler: sampler;
// The road surfaces' relief tiles (`crate::relief`, `relief_tile` in `terrain_detail.wgsl`).
@group(0) @binding(23) var relief_tiles: texture_2d_array<f32>;
// The car's shadow (x) and contact (y) on the ground about it (`renderer::car_ground`, `car_ground_at`).
@group(0) @binding(24) var car_ground: texture_2d<f32>;
// The cabin's window light that is the same for every face (`renderer::cabin_lights`, `fs_cabin_lights`): texel 0
// the light overhead, texel 1 the window light the cabin sees out by.
@group(0) @binding(25) var cabin_lights: texture_2d<f32>;
@group(1) @binding(0) var texture0: texture_2d<f32>;
@group(1) @binding(1) var texture1: texture_2d<f32>;
@group(1) @binding(2) var texture_sampler: sampler;
@group(1) @binding(3) var<uniform> mode: Mode;
@group(1) @binding(4) var specular_texture: texture_2d<f32>;
@group(1) @binding(5) var glow_texture: texture_2d<f32>;
// A BTB normal map (`stage::Surface::normal`; 1 white texel elsewhere, unread).
@group(1) @binding(6) var normal_texture: texture_2d<f32>;
// A multilayer material's mask, four details and diffuse (`stage::Layers`; 1 white texel elsewhere, unread).
@group(1) @binding(7) var layer_mask: texture_2d<f32>;
@group(1) @binding(8) var layer_detail0: texture_2d<f32>;
@group(1) @binding(9) var layer_detail1: texture_2d<f32>;
@group(1) @binding(10) var layer_detail2: texture_2d<f32>;
@group(1) @binding(11) var layer_detail3: texture_2d<f32>;
@group(1) @binding(12) var layer_diffuse: texture_2d<f32>;

// Textures 0 and 1's mip bias: the draw's, and the upscale's.
fn texture_bias() -> f32 {
    return mode.mip_bias + frame.haze.z;
}

// The screen-space reflections' pass (`fs_reflect`): the resolved frame and its depth.
@group(2) @binding(0) var scene_colour: texture_2d<f32>;
@group(2) @binding(1) var scene_depth: texture_depth_2d;
// The sun's first cascade's depth range per cell (`renderer::shadows::ShadowRange`), for the mask's pass.
@group(2) @binding(5) var sun_ranges: texture_2d_array<f32>;
// The stage's draws': the sun's mask (`sun_mask.wgsl`; 1 texel outside the main view, unread).
@group(2) @binding(3) var sun_mask: texture_2d<f32>;
@group(2) @binding(4) var sun_contact: texture_2d<f32>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv0: vec2<f32>,
    @location(3) uv1: vec2<f32>,
    @location(4) uv2: vec2<f32>,
    @location(5) normal: vec3<f32>,
    @location(6) specular: vec3<f32>,
    // How little of the sky a stage vertex sees (`sky_occlusion.rs`), 0 elsewhere, and the mean direction it sees it in
    // (packed, `sky_direction`; 0 none).
    @location(7) occlusion: f32,
    @location(8) sky_dir: u32,
    // The light it gets off the stage per unit of the sun's and of the sky's (`bounce.rs`, packed, `bounce_light`).
    @location(9) bounce: vec2<u32>,
    // How much of the wet film the ground takes (`stage::Vertex::wet`) and how far the road's edge is (`Vertex::edge`).
    @location(10) wet: vec2<f32>,
    // 1 for the car's parts kept in its model space (`placed`), else 0.
    @builtin(instance_index) instance: u32,
}

struct VertexOut {
    // The depth prepass (`renderer::DrawPass`) needs the same depth from every pipeline that runs `vs_main`: Metal
    // gives it as is, Vulkan only with `@invariant`.
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    @location(3) uv2: vec2<f32>,
    @location(4) world: vec3<f32>,
    @location(5) normal: vec3<f32>,
    @location(6) specular: vec3<f32>,
    // The mean direction the vertex sees the sky in, as its octahedral pair (`sky_direction`; none at 0, 0), and z how
    // little of the sky it sees; a cabin vertex's xy are the sun's bounce and the lit dials' light there.
    @location(7) sky: vec3<f32>,
    // The light it gets off the stage per unit of the sun's and of the sky's (`bounce_light`); a cabin vertex's
    // `bounce_sun` is the stage's shade about the car (`cabin_shade`).
    @location(8) bounce_sun: vec3<f32>,
    @location(9) bounce_sky: vec3<f32>,
    // How much of the wet film the ground takes and how far the road's edge is (`stage::Vertex::wet`, `edge`; `wet_plus`).
    @location(10) wet: vec2<f32>,
}

// `VertexOut` and how much of the sun a cloud takes there (`cloud_shadow`), for the volumetric clouds
// (`vs_clouded`): the clouds are kilometres across, so per vertex.
struct CloudedOut {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    @location(3) uv2: vec2<f32>,
    @location(4) world: vec3<f32>,
    @location(5) normal: vec3<f32>,
    @location(6) specular: vec3<f32>,
    @location(7) sky: vec3<f32>,
    @location(8) bounce_sun: vec3<f32>,
    @location(9) bounce_sky: vec3<f32>,
    @location(10) wet: vec2<f32>,
    @location(11) cloud: f32,
}

// `v` with the draw's `instance`. On DX12 `instance_index` starts at 0 in every draw, and naga's HLSL adds the draw's
// first instance only where an entry point reads it, not in a function it hands `v` to: each entry point reads it.
fn drawn(v: VertexIn, instance: u32) -> VertexIn {
    var out = v;
    out.instance = instance;
    return out;
}

@vertex
fn vs_clouded(v: VertexIn) -> CloudedOut {
    let o = vertex(drawn(v, v.instance));
    return CloudedOut(
        o.clip, o.color, o.uv0, o.uv1, o.uv2, o.world, o.normal, o.specular, o.sky, o.bounce_sun, o.bounce_sky, o.wet,
        cloud_shadow(o.world),
    );
}

// A placement of an instanced BTB mesh (`stage::placed`), the instance-rate vertex buffer: the matrix's three output
// columns as rows (`place_point`), and in `light` the direction toward the sun and the flags (bit 0: an `Up` technique).
// Locations 11 to 14 are the instance buffer's, 15 its header's (`renderer::placed::Header`, a second instance-rate
// buffer).
struct InstanceIn {
    @location(11) row0: vec4<f32>,
    @location(12) row1: vec4<f32>,
    @location(13) row2: vec4<f32>,
    @location(14) light: vec4<f32>,
    // x where its vertices' ambient records start less its model's first vertex (wrapping), y the ground's normal under
    // it (packed as `sky_direction`'s, 0 none), z its crown in `placed_crowns` plus 1 (0 none), w 1 when the records are
    // baked.
    @location(15) ambient: vec4<u32>,
}

// The instanced meshes' ambient (`renderer::placed::Ambient`): per placed vertex its occlusion, sky direction and
// bounce as the bakes give them to an expanded vertex.
@group(0) @binding(21) var<storage, read> placed_ambient: array<vec4<u32>>;

// A placement's tree's crown (`foliage::Crown`, `renderer::placed::crown_words`): the axis's ends (`a.xyz`, `b.xyz`),
// the centre's height `a.w`, the radii across `b.w` and up `r.x`.
struct PlacedCrown {
    a: vec4<f32>,
    b: vec4<f32>,
    r: vec4<f32>,
}

@group(0) @binding(22) var<storage, read> placed_crowns: array<PlacedCrown>;

// The `ambient` of every BTB material (`stage::placed::AMBIENT`).
const INSTANCE_AMBIENT: f32 = 0.4;
// A model vertex's marks in its `occlusion` (`renderer::placed::ON_GROUND`, `ON_PLANT`, `SECOND`): it takes the ground's
// normal under its placement, its tree's crown, and no crown's place in `uv1` and `wet`.
const ON_GROUND: u32 = 1u;
const ON_PLANT: u32 = 2u;
const SECOND: u32 = 4u;
// `foliage::CROWN_UP`, `foliage::TREE_CARD`.
const CROWN_UP: f32 = 0.5;
const TREE_CARD: f32 = 0.3;

// The crown's axis at height `y` (`foliage::Crown::axis_at`), held to its ends or carried on past them.
fn crown_axis(c: PlacedCrown, y: f32, clamped: bool) -> vec2<f32> {
    if (c.b.y - c.a.y > 0.1) {
        let at = select(y, clamp(y, c.a.y, c.b.y), clamped);
        return mix(c.a.xz, c.b.xz, (at - c.a.y) / (c.b.y - c.a.y));
    }
    return c.a.xz;
}

// `v` (placed, normal `n`) on crown `c` (`foliage::Crown::apply`): its normal out of the crown blended with `n`, and
// where in the crown it lies in `uv1` and `wet` unless `second`.
fn on_crown(v: VertexIn, n: vec3<f32>, c: PlacedCrown, second: bool) -> VertexIn {
    var out = v;
    out.specular.x = TREE_CARD;
    let axis = crown_axis(c, c.a.w, true);
    let radii = vec3<f32>(c.b.w, c.r.x, c.b.w);
    let from_centre = (v.position - vec3<f32>(axis.x, c.a.w, axis.y)) / radii;
    let way_out = select(vec3<f32>(0.0, 1.0, 0.0), normalize(from_centre), dot(from_centre, from_centre) > 0.0);
    let blended = way_out * (1.0 - CROWN_UP) + n * CROWN_UP;
    out.normal = select(vec3<f32>(0.0, 1.0, 0.0), normalize(blended), dot(blended, blended) > 0.0);
    if (!second) {
        out.uv1 = (v.position.xz - crown_axis(c, v.position.y, false)) / radii.xz;
        out.wet.x = (v.position.y - c.a.w) / radii.y;
    }
    return out;
}

// The model vertex `v` (vertex `vertex`) as placed by `i`, as the loader expands a placement (`btb::world_vertices`):
// the position and the normal (`place_normal`) by the rows, the vertex colour the effects' `0.4 + N.L` to 1/255, a
// plant's normal the ground's under it after that (`Ground::on_foliage`), its baked ambient, a tuft's direction (`uv1`,
// `foliage::with_plants`, in the horizontal plane) turned with the placement, and its tree's crown, found among the
// placements in the world (`renderer::placed::crowns`). Its `instance` is 0, so that `placed` leaves it where it is: the
// instance index of an instanced draw is its first instance.
fn instanced(v: VertexIn, i: InstanceIn, vertex: u32) -> VertexIn {
    var out = v;
    out.instance = 0u;
    let p = vec4<f32>(v.position, 1.0);
    out.position = vec3<f32>(dot(i.row0, p), dot(i.row1, p), dot(i.row2, p));
    let turned = vec3<f32>(dot(i.row0.xyz, v.normal), dot(i.row1.xyz, v.normal), dot(i.row2.xyz, v.normal));
    let size = length(turned);
    var n = select(turned, turned / size, size > 0.0);
    if ((u32(i.light.w) & 1u) != 0u) {
        n = vec3<f32>(0.0, 1.0, 0.0);
    }
    let shade = round(min(INSTANCE_AMBIENT + max(dot(n, i.light.xyz), 0.0), 1.0) * 255.0) / 255.0;
    out.color = vec4<f32>(shade, shade, shade, v.color.a);
    let marks = u32(v.occlusion);
    if (i.ambient.y != 0u && (marks & ON_GROUND) != 0u) {
        n = sky_direction(unpack2x16snorm(i.ambient.y), n);
    }
    out.normal = n;
    var ambient = vec4<u32>(0u);
    if (i.ambient.w != 0u) {
        ambient = placed_ambient[i.ambient.x + select(0u, vertex, i.ambient.w == 1u)];
    }
    out.occlusion = bitcast<f32>(ambient.x);
    out.sky_dir = ambient.y;
    out.bounce = ambient.zw;
    let crown = v.specular.x > 0.15 && v.specular.x < 0.45;
    let tuft = v.specular.y > 0.5 && v.specular.y < 1.5 && v.specular.z > 0.5;
    if (mode.cutout != 0u && !second_draw() && (crown || tuft)) {
        let turn = mat2x2<f32>(i.row0.x, i.row2.x, i.row0.z, i.row2.z);
        let det = abs(turn[0].x * turn[1].y - turn[1].x * turn[0].y);
        out.uv1 = (turn * v.uv1) / sqrt(max(det, 1e-12));
    }
    if (i.ambient.z != 0u && (marks & ON_PLANT) != 0u) {
        out = on_crown(out, n, placed_crowns[i.ambient.z - 1u], (marks & SECOND) != 0u);
    }
    return out;
}

// The entry points read `vertex_index` themselves, as `instance_index` (`drawn`): naga's HLSL adds the draw's base
// vertex only where an entry point reads it.
@vertex
fn vs_clouded_placed(v: VertexIn, i: InstanceIn, @builtin(vertex_index) index: u32) -> CloudedOut {
    let o = vertex(instanced(v, i, index));
    return CloudedOut(
        o.clip, o.color, o.uv0, o.uv1, o.uv2, o.world, o.normal, o.specular, o.sky, o.bounce_sun, o.bounce_sky, o.wet,
        cloud_shadow(o.world),
    );
}

// What places a vertex kept in the car's model space drawn as `instance` (`GpuMesh::instance`): above bit 1 the slot
// plus 1 of a part that moves on its own (`renderer::parts`), else the body.
fn placement(instance: u32) -> mat4x4<f32> {
    let part = instance >> 2u;
    if (part != 0u) {
        return frame.parts[part - 1u];
    }
    return frame.car_body;
}

// `v` in stage space. The car's parts are kept in its model space and drawn with instance bit 0 set
// (`Renderer::set_car_vertices`): the body places those that move only with it, as `Playback::apply` places the
// others, and its own matrix each of those that move on their own (`placement`).
fn placed(v: VertexIn) -> VertexIn {
    if ((v.instance & 1u) == 0u) {
        return v;
    }
    var out = v;
    let m = placement(v.instance);
    let turn = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
    out.position = (m * vec4<f32>(v.position, 1.0)).xyz;
    out.normal = turn * v.normal;
    // Where a cabin vertex sees the sky turns with it (`car::cabin::turned`).
    if (v.specular.y >= CABIN_INTERIOR) {
        let seen = turn * vec3<f32>(v.uv2, (fract(v.specular.y) - CABIN_SEEN_Z.x) / CABIN_SEEN_Z.y);
        out.uv2 = seen.xy;
        out.specular.y = floor(v.specular.y) + CABIN_SEEN_Z.x + CABIN_SEEN_Z.y * clamp(seen.z, -1.0, 1.0);
    }
    return out;
}

// The direction `sky_occlusion.wgsl` packs as the octahedral pair `p` (about y), or `normal` for none (0, 0; the
// pair interpolates across a face, which holds over the upper half where the directions lie).
fn sky_direction(p: vec2<f32>, normal: vec3<f32>) -> vec3<f32> {
    if (all(p == vec2<f32>(0.0))) {
        return normal;
    }
    var d = vec3<f32>(p.x, 1.0 - abs(p.x) - abs(p.y), p.y);
    if (d.y < 0.0) {
        d = vec3<f32>((1.0 - abs(p.y)) * sign(p.x), d.y, (1.0 - abs(p.x)) * sign(p.y));
    }
    return normalize(d);
}

// How much farther than it is the backdrop's depth lies (ours): its upright faces (tree lines, panoramas) and its
// terrain (faces up, or no normal without the lit vertices). The terrain is the land beyond the stage, laid lower than
// the land it stands for: at its own depth it showed over the stage's far ground (560 Nechanice's field at 1.4 km took
// 1.3, 1.1 left it; 580's valley took 3).
const BACKDROP_BEHIND: f32 = 1.3;
const BACKDROP_TERRAIN_BEHIND: f32 = 3.0;

fn vertex(input: VertexIn) -> VertexOut {
    let v = placed(input);
    var out: VertexOut;
    out.clip = frame.view_projection * vec4<f32>(v.position, 1.0);
    out.color = v.color;
    out.uv0 = v.uv0;
    out.uv1 = v.uv1;
    out.uv2 = v.uv2;
    out.world = v.position;
    // The backdrop's depth: moved along the eye's ray (same pixel, same shading) to `BACKDROP_BEHIND` its distance and at
    // least `frame.haze.w`, so it never covers the stage the game draws over it (`Renderer::draw_scene`).
    if (frame.haze.w > 0.0) {
        let near = max(distance(v.position, frame.eye.xyz), 1e-3);
        let n = v.normal;
        let upright = dot(n, n) > 0.0 && abs(n.y) < 0.5 * length(n);
        let behind = select(BACKDROP_TERRAIN_BEHIND, BACKDROP_BEHIND, upright);
        let pushed = frame.eye.xyz + (v.position - frame.eye.xyz) * max(frame.haze.w / near, behind);
        out.clip = frame.view_projection * vec4<f32>(pushed, 1.0);
    }
    out.normal = v.normal;
    out.specular = v.specular;
    out.sky = vec3<f32>(unpack2x16snorm(v.sky_dir), v.occlusion);
    out.bounce_sun = bounce_light(v.bounce.x);
    out.bounce_sky = bounce_light(v.bounce.y);
    out.wet = v.wet;
    // The cabin's vertices carry the stage's shade about the car there instead (`cabin_shade`; the stage's bounce is
    // not the car's): the same few points for every vertex, so not per pixel.
    if (lit_class() == 1u && v.specular.y >= CABIN_INTERIOR && in_car()) {
        out.bounce_sun = cabin_shade(cabin_seen(out));
        // The cabin's bounce baked per vertex (`cabin_bounce`): the sky's in `bounce_sky`, the sun's toward it in
        // `sky.x`; the lit dials' light in `sky.y`.
        if (CABIN) {
            let bounce = cabin_bounce(input);
            out.bounce_sky = bounce.rgb;
            out.sky = vec3<f32>(bounce.a, cabin_dials(input), v.occlusion);
        }
    } else if (lit_class() == 1u) {
        // The car's faces carry where they are on it, at rest, for the body's dirt (`body_dirt`): a part that moves on
        // its own (an open door, a bumper torn off) keeps its dirt.
        if ((input.instance & 1u) != 0u) {
            out.bounce_sun = input.position;
            out.bounce_sky = input.normal;
        } else {
            out.bounce_sun = car_local(v.position);
            out.bounce_sky = v.normal * mat3x3<f32>(frame.car_body[0].xyz, frame.car_body[1].xyz, frame.car_body[2].xyz);
        }
    }
    return out;
}

// A card of rank `keep` (`grass::Card::keep`) shows whole under the density and is dithered out up to `GRASS_MARGIN`
// times it (`grass::GROW_MARGIN`).
const GRASS_MARGIN: f32 = 1.5;
// The metres from the eye over which a converted stage's group pieces grow in (`grass::FX_PIECE`): CSP draws its base
// grass nearer and the pieces from its third generation pass on.
const FX_PIECE_NEAR: vec2<f32> = vec2<f32>(12.0, 25.0);

// The grass's density `d` metres from the eye (`grass::density`): `frame.grass.x` within `.y` metres, then as one over
// the distance, faded out from `.z` metres to its reach `.w`, where drawing ends.
fn grass_density(d: f32) -> f32 {
    return frame.grass.x * min(frame.grass.y / max(d, 1e-3), 1.0) * grass_fade(d);
}

fn grass_fade(d: f32) -> f32 {
    return 1.0 - smoothstep(frame.grass.z, frame.grass.w, d);
}

// How much of the ground the field covers `d` metres from the eye against near it, 0 to 1: all of it within its full
// distance, as it thins past it.
fn grass_cover(d: f32) -> f32 {
    return min(frame.grass.y / max(d, 1e-3), 1.0) * grass_fade(d);
}

// How much of a card of rank `keep` shows `d` metres from the eye, 0 to 1.
fn grass_grown(d: f32, keep: f32) -> f32 {
    let density = grass_density(d);
    return 1.0 - smoothstep(density, density * GRASS_MARGIN, keep);
}

// Interleaved gradient noise (Jimenez 2014) at pixel `p`, 0 to 1, stepped by the frame's dither phase
// (`frame.enhance.w`), as `noise` in `motion_blur.wgsl`.
fn dither(p: vec2<f32>) -> f32 {
    let q = floor(p) + 5.588238 * frame.enhance.w;
    return fract(52.9829189 * fract(dot(q, vec2<f32>(0.06711056, 0.00583715))));
}

// Whether a grass card (`grass_cards.wgsl`) lets this pixel go: it shows as much as its rank takes
// (`grass_grown`), a converted stage's group pieces (kind 3, `grass::FX_PIECE`) only away from the eye, by a screen
// dither rather than shrinking, which made the cards rise and sink (and squashed an atlas picture) as the eye moved.
fn grass_dithered(v: VertexOut) -> bool {
    let card = v.specular.x > GRASS_MARK && v.specular.x < GRASS_MARK + 3.0 && v.specular.y > 0.5
        && v.specular.y < 1.5 && v.specular.z > 0.5 && v.wet.y > 0.0;
    if (!card) {
        return false;
    }
    let d = distance(v.world, frame.eye.xyz);
    let piece = select(1.0, smoothstep(FX_PIECE_NEAR.x, FX_PIECE_NEAR.y, d), v.specular.z > 2.5 && v.specular.z < 3.5);
    return dither(v.clip.xy) >= grass_grown(d, v.uv2.y) * piece;
}

// A colour packed as `bounce.wgsl` packs it: three 10-bit shares of 0 to 2.
fn bounce_light(w: u32) -> vec3<f32> {
    return vec3<f32>(vec3<u32>(w, w >> 10u, w >> 20u) & vec3<u32>(1023u)) * (2.0 / 1023.0);
}

@fragment
fn fs_clouded(c: CloudedOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    pixel = vec2<i32>(c.clip.xy);
    let v = VertexOut(
        c.clip, c.color, c.uv0, c.uv1, c.uv2, c.world, c.normal, c.specular, c.sky, c.bounce_sun, c.bounce_sky, c.wet,
    );
    return shade(v, front, c.cloud);
}

// A stage or lit draw's colour (`shade_stage`, `shade_car`) by its lit class. A fence (`fences::FENCE`) takes its
// normals under our own light (`own_light`), a span's (two-sided) turned to the eye; else it is lit as before, as
// facing up.
fn shade(v: VertexOut, front: bool, under_cloud: f32) -> vec4<f32> {
    if (grass_dithered(v)) {
        discard;
    }
    if (lit_class() != 0u) {
        return shade_car(v, front, under_cloud);
    }
    var seen = v;
    var facing = front;
    if (is_fence(v)) {
        let own = computed_occlusion() && day_on();
        let turned = select(1.0, -1.0, !front && v.specular.z > 0.0);
        seen.normal = select(vec3<f32>(0.0), v.normal * turned, own);
        facing = true;
    }
    return shade_stage(seen, facing, under_cloud);
}

// Whether `v` is a fence's (`fences::FENCE`). Its `specular.z` is the share of the light on a span's other side that
// it lets through (`fences::THROUGH`, 0 on the posts).
const FENCE: f32 = 0.1;

fn is_fence(v: VertexOut) -> bool {
    return mode.cutout != 0u && !specular_draw() && abs(v.specular.x - FENCE) < 0.025;
}

// One axis of a multilayer detail's coordinate, `w * m + off` wrapped to 0..1. `w` is a position that reaches kilometres
// and `m` tens to hundreds per metre, so the product loses texels to f32: `w` is split into `a`, a multiple of 1/16
// whose products with the integer and the first eight bits of the fraction of `m` are exact, and the remainder `b`.
fn layer_axis(w: f32, m: f32, off: f32) -> f32 {
    let mi = floor(m);
    let mf = floor((m - mi) * 256.0) / 256.0;
    let a = floor(w * 16.0) / 16.0;
    let b = w - a;
    return fract(fract(a * mi) + fract(a * mf) + a * (m - mi - mf) + b * m + off);
}

// A multilayer material's colour, as `multilayer::bake` sums it: `diffuse * (R*mask.r + G*mask.g + B*mask.b +
// A*mask.a) * magicMult` over the display values. The mask is read at the uv; each detail at AC's world (x, z) times its
// multiplier (the stage's x, and its z negated, with the origin's share in `layer_offset`) or at the uv times its pair,
// on the gradients of the unwrapped coordinate so the wrap leaves no seam in the mip choice. In uniform control flow.
// With `layer_painted` (DiRT Rally's terrain) there is no mask and the weights are the vertex's: `specular` holds the
// second to fourth layers', the first the rest.
fn layer_painted() -> bool {
    return mode.layer.x > 4.5;
}

// Each layer over those before it (`ReRbrLayerRise`, `mode.layer.z` 3; Assetto Corsa Rally's): it covers them where its
// `height` rises over its `paint`, the more sharply the higher its contrast; one under 0 leaves some of it everywhere.
fn layer_rises() -> bool {
    return mode.layer.z > 2.5;
}

fn layer_risen(paint: vec3<f32>, height: vec3<f32>) -> vec4<f32> {
    let c = mode.layer_rise.xyz;
    let w = saturate(mix(-c, c + 1.0, saturate(2.0 * paint - 1.0 + height)));
    return layer_chain(w.x, w.y, w.z);
}

// `ReRbrLayerHeight` (`mode.layer.z` 2): the details are materials, their height maps in the alpha.
// Each is read again at this multiple of its tile (about 3.7 times as large) to break its repeats, and that read takes
// this share; the materials' hue wanders by up to `LAYER_HUE` (red up, blue down: drier and fresher patches) over
// world noise of `LAYER_HUE_METRES`.
const LAYER_WIDE: f32 = 0.27;
const LAYER_WIDE_SHARE: f32 = 0.5;
const LAYER_HUE: f32 = 0.07;
const LAYER_HUE_METRES: f32 = 17.0;
fn layer_height() -> bool {
    return mode.layer.z > 1.5 && !layer_rises();
}

// The weight each of four materials shows with by height: each layer's height plus its weight, those within `band` of the
// tallest showing in proportion to how far they clear it (a layer of no weight never shows). Sums to 1.
fn height_weights(weights: vec4<f32>, heights: vec4<f32>, band: f32) -> vec4<f32> {
    let lift = heights + weights;
    let present = step(vec4<f32>(1e-3), weights);
    let top = max(max(lift.x * present.x, lift.y * present.y), max(lift.z * present.z, lift.w * present.w));
    let shown = max(lift - vec4<f32>(top - band), vec4<f32>(0.0)) * present;
    return shown / max(dot(shown, vec4<f32>(1.0)), 1e-4);
}

// The four layers' weights by the chain mix(mix(mix(L1, L2, r), L3, g), L4, b): they sum to 1 (a linear sum with the first
// layer taking the rest passed 1 where r + g did, and Hafren's roads, G the skid layer, went near white).
fn layer_chain(r: f32, g: f32, b: f32) -> vec4<f32> {
    return vec4<f32>((1.0 - r) * (1.0 - g) * (1.0 - b), r * (1.0 - g) * (1.0 - b), g * (1.0 - b), b);
}

fn layered(v: VertexOut) -> vec3<f32> {
    let diffuse = textureSampleBias(layer_diffuse, texture_sampler, v.uv0, texture_bias()).rgb;
    let place = mode.layer.x - select(0.0, 4.0, layer_painted());
    let world = place < 1.5;
    let at = select(select(v.uv0, v.uv1, place > 2.5), vec2<f32>(v.world.x, -v.world.z), world);
    let ddx = dpdx(at) * exp2(texture_bias());
    let ddy = dpdy(at) * exp2(texture_bias());
    // DiRT Rally's road weighs its layers by their heights (`ReRbrLayerBlend`): it reads them all first.
    let blended = mode.layer.z > 0.5 && mode.layer.z < 1.5;
    var weights: vec4<f32>;
    if (layer_painted()) {
        weights = layer_chain(v.specular.x, v.specular.y, v.specular.z);
    } else {
        weights = textureSampleBias(layer_mask, texture_sampler, v.uv0, texture_bias());
    }
    // A layer that rises shows nowhere it has no paint, unless its contrast is under 0.
    let paint = select(weights.yzw, v.specular, layer_painted());
    if (layer_rises()) {
        weights = vec4<f32>(1.0, paint + step(mode.layer_rise.xyz, vec3<f32>(-1e-4)));
    }
    // A material without weight here is not read: it adds nothing (most of a road or a meadow is one or two of the four).
    var texels: array<vec4<f32>, 4>;
    // Each material's mean colour (its smallest mip), for the tint (`layer_height`).
    var means: array<vec3<f32>, 4>;
    for (var i = 0u; i < 4u; i++) {
        if (weights[i] <= 0.0 && !blended) {
            continue;
        }
        let scale = select(mode.layer_scale[i / 2u].xy, mode.layer_scale[i / 2u].zw, (i & 1u) == 1u);
        let off = select(mode.layer_offset[i / 2u].xy, mode.layer_offset[i / 2u].zw, (i & 1u) == 1u);
        var uv = at * scale;
        if (world) {
            uv = vec2<f32>(layer_axis(at.x, scale.x, off.x), layer_axis(at.y, scale.y, off.y));
        }
        switch (i) {
            case 0u: { texels[i] = textureSampleGrad(layer_detail0, texture_sampler, uv, ddx * scale, ddy * scale); }
            case 1u: { texels[i] = textureSampleGrad(layer_detail1, texture_sampler, uv, ddx * scale, ddy * scale); }
            case 2u: { texels[i] = textureSampleGrad(layer_detail2, texture_sampler, uv, ddx * scale, ddy * scale); }
            default: { texels[i] = textureSampleGrad(layer_detail3, texture_sampler, uv, ddx * scale, ddy * scale); }
        }
        if (layer_height()) {
            // A second read of each material at `LAYER_WIDE` times its tile (offset off the first's lattice) breaks its
            // repeats: its ratio to the material's mean shades the first by `LAYER_WIDE_SHARE`, and its height joins in.
            let wide = uv * LAYER_WIDE + vec2<f32>(0.37, 0.61);
            // It is soft: one mip by the footprint's area is enough for it, where the first takes the long footprint's reads.
            let gx = ddx * scale * LAYER_WIDE;
            let gy = ddy * scale * LAYER_WIDE;
            let area = 0.5 * log2(max(abs(gx.x * gy.y - gx.y * gy.x), 1e-12));
            var far: vec4<f32>;
            switch (i) {
                case 0u: {
                    means[i] = textureSampleLevel(layer_detail0, texture_sampler, uv, 16.0).rgb;
                    far = textureSampleLevel(layer_detail0, texture_sampler, wide, area + log2(f32(textureDimensions(layer_detail0).x)));
                }
                case 1u: {
                    means[i] = textureSampleLevel(layer_detail1, texture_sampler, uv, 16.0).rgb;
                    far = textureSampleLevel(layer_detail1, texture_sampler, wide, area + log2(f32(textureDimensions(layer_detail1).x)));
                }
                case 2u: {
                    means[i] = textureSampleLevel(layer_detail2, texture_sampler, uv, 16.0).rgb;
                    far = textureSampleLevel(layer_detail2, texture_sampler, wide, area + log2(f32(textureDimensions(layer_detail2).x)));
                }
                default: {
                    means[i] = textureSampleLevel(layer_detail3, texture_sampler, uv, 16.0).rgb;
                    far = textureSampleLevel(layer_detail3, texture_sampler, wide, area + log2(f32(textureDimensions(layer_detail3).x)));
                }
            }
            let shade = mix(vec3<f32>(1.0), far.rgb / max(means[i], vec3<f32>(0.02)), LAYER_WIDE_SHARE);
            texels[i] = vec4<f32>(texels[i].rgb * shade, mix(texels[i].a, far.a, LAYER_WIDE_SHARE));
        }
    }
    if (blended) {
        // The height maps in the alpha of the second and third layers roughen R and G: the second layer wins where its
        // height clears `1 - R`, over a band of `DetailBlendScale`, the third is `h3 * G`.
        let a = saturate(1.0 - v.specular.x);
        let span = saturate(a + mode.layer.w) - a;
        let t = select(0.0, saturate((texels[1].a - a) / span), span > 0.0);
        weights = layer_chain(t * t * (3.0 - 2.0 * t), texels[2].a * v.specular.y, v.specular.z);
    }
    if (layer_rises()) {
        // The first layer's height joins the second's: a rock's own, out of which its moss is left, or the verge's.
        weights = layer_risen(paint, vec3<f32>(texels[0].a * texels[1].a, texels[2].a, texels[3].a));
    }
    if (layer_height()) {
        // The materials by height, coloured by themselves: the diffuse (the photo) only tints them by its ratio to what the
        // smooth weights' mix of the materials averages, to the power `y` (a little, about 0.15, for the ground's
        // variation; 1 would give the photo's colour on the whole, 0 the materials' own).
        let shown = height_weights(weights, vec4<f32>(texels[0].a, texels[1].a, texels[2].a, texels[3].a), mode.layer.w);
        var colour = vec3<f32>(0.0);
        var mean = vec3<f32>(0.0);
        for (var i = 0u; i < 4u; i++) {
            colour += texels[i].rgb * shown[i];
            mean += means[i] * weights[i];
        }
        let tint = clamp(diffuse / max(mean, vec3<f32>(0.02)), vec3<f32>(0.25), vec3<f32>(4.0));
        let wander = 2.0 * value_noise(v.world * vec3<f32>(1.0, 0.0, 1.0) / LAYER_HUE_METRES) - 1.0;
        let hue = vec3<f32>(1.0 + LAYER_HUE * wander, 1.0, 1.0 - LAYER_HUE * wander);
        return far_field(clamp(colour * hue * pow(tint, vec3<f32>(mode.layer.y)), vec3<f32>(0.0), vec3<f32>(1.0)), v.world);
    }
    var sum = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        sum += texels[i].rgb * weights[i];
    }
    return clamp(diffuse * sum * mode.layer.y, vec3<f32>(0.0), vec3<f32>(1.0));
}

// The material ground where no grass stands over it (ours; user, 4 Dec 2026, driving the Spa 2026 stages: past the grass
// "the base texture is too neon green and just looks like a green flat"). The field's cards are lit as a dense field and
// read darker and more olive than the bare ground beside them, which blurs to its material's mean: a flat, brighter,
// bluer green (Chevron s 7310: field 81,95,50, bare ground past it 113,144,87, display values). So the green ground
// (`FIELD_GREEN`: by how far its green clears its red and blue, as a share of it) takes the field's look (`FIELD_LOOK`,
// brightness and hue) from `FIELD_FAR_AT.x` to `.y` metres from the eye, where the field thins out, and everywhere with
// no grass drawn (so the ground is of one look, the far pictures', `ortho::far_meadow`). Its brightness swings by
// `FIELD_MOTTLE` over `FIELD_MOTTLE_METRES` (the tussocks' scale, faded out over `FIELD_MOTTLE_TO` where it would
// shimmer) and by `FIELD_PATCH` over `FIELD_PATCH_METRES`, and the drier patches go up to `FIELD_DRY` of the way to straw
// (`STRAW`, at the ground's own luminance).
const FIELD_LOOK: vec3<f32> = vec3<f32>(0.60, 0.66, 0.42);
const FIELD_FAR_AT: vec2<f32> = vec2<f32>(15.0, 70.0);
const FIELD_GREEN: vec2<f32> = vec2<f32>(0.04, 0.16);
const FIELD_MOTTLE: f32 = 0.10;
const FIELD_MOTTLE_METRES: vec2<f32> = vec2<f32>(4.0, 13.0);
const FIELD_MOTTLE_TO: vec2<f32> = vec2<f32>(120.0, 300.0);
const FIELD_PATCH: f32 = 0.08;
const FIELD_PATCH_METRES: vec2<f32> = vec2<f32>(55.0, 190.0);
const FIELD_DRY: f32 = 0.3;
const STRAW: vec3<f32> = vec3<f32>(1.10, 1.0, 0.70);

fn far_field(colour: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let d = distance(world, frame.eye.xyz);
    let green = smoothstep(FIELD_GREEN.x, FIELD_GREEN.y, (colour.g - max(colour.r, colour.b)) / max(colour.g, 1e-3));
    let bare = select(1.0, smoothstep(FIELD_FAR_AT.x, FIELD_FAR_AT.y, d), frame.grass.x > 0.0);
    if (green * bare <= 0.0) {
        return colour;
    }
    let plan = world * vec3<f32>(1.0, 0.0, 1.0);
    let lush = 0.6 * value_noise(plan / FIELD_PATCH_METRES.x) + 0.4 * value_noise(plan / FIELD_PATCH_METRES.y);
    let fine = 0.6 * value_noise(plan / FIELD_MOTTLE_METRES.x) + 0.4 * value_noise(plan / FIELD_MOTTLE_METRES.y);
    let mottle = FIELD_MOTTLE * (1.0 - smoothstep(FIELD_MOTTLE_TO.x, FIELD_MOTTLE_TO.y, d));
    let swing = 1.0 + FIELD_PATCH * (2.0 * lush - 1.0) + mottle * (2.0 * fine - 1.0);
    let grey = luminance(colour) * dot(FIELD_LOOK, LUMA);
    let field = mix(colour * FIELD_LOOK, grey * STRAW, FIELD_DRY * smoothstep(0.4, 0.75, lush));
    return mix(colour, field * swing, green * bare);
}

// A stage draw's colour (`lit_class` 0: the stage, its props and characters' cards), with `under_cloud` of the sun taken
// by a cloud.
fn shade_stage(v: VertexOut, front: bool, under_cloud: f32) -> vec4<f32> {
    if (water_draw() && PERF_SHADE != 1.0) {
        let surface = water_flowing(v);
        return vec4<f32>(fogged(to_linear(surface.rgb), v.world), surface.a);
    }
    let first = textureSampleBias(texture0, texture_sampler, v.uv0, texture_bias());
    // Cut before shading, also in views without a depth prepass. Wire keeps the cut where it is
    // resolved. The first two mips are a guess at the transition to subpixel wires.
    var alpha = first.a;
    if (ALPHA_TEST && mode.alpha_test != 0u) {
        if (mode.wire_scale > 0.0) {
            let fine = select(0.0, 1.0, alpha > mode.alpha_ref);
            let coverage = min(1.0, alpha * mode.wire_scale);
            let level = terrain_level(texture0, v.uv0) + texture_bias();
            alpha = mix(fine, coverage, smoothstep(0.0, 2.0, level));
            if (alpha == 0.0) { discard; }
        } else if (alpha <= mode.alpha_ref) {
            discard;
        }
    }
    if (PERF_SHADE == 1.0) {
        return vec4<f32>(v.color.rgb * first.rgb, alpha);
    }
    // The textures' colour, then lit by the vertex light.
    var surface = first.rgb;
    var second = vec4<f32>(0.0);
    if (second_draw()) {
        second = textureSampleBias(texture1, texture_sampler, v.uv1, texture_bias());
        surface = mix(first.rgb, second.rgb, second.a * v.color.a);
    }
    if (layers_draw()) {
        surface = layered(v);
    }
    // The backdrop (the sky faces' frame) gets detail its stretched texture lacks.
    if (!stage_frame()) {
        surface = surface * backdrop_detail(v.world);
    }
    // The near ground gets the fine structure its thinly spread texture lacks (`terrain_detail`).
    // (Not on layers: they have a detail of their own, and texture 0 is only the picture that stands for them.)
    if (detail_draw() && stage_frame() && mode.cutout == 0u && mode.detail.z != 0.0 && !layers_draw()) {
        let steep = terrain_steep(v.world);
        // How far the textures' steep faces are banks (`mode.bank`: not a facade's, a wall's or a fence's), and the
        // share of the detail this face keeps: a wall's upright face none (`terrain_keep`), every other face all.
        let bank_share = select(mode.bank.x, mix(mode.bank.x, mode.bank.y, second.a * v.color.a), second_draw());
        let keep = terrain_keep(v.world, bank_share);
        // On the banks the texture's streaks are blurred out first (`terrain_even`); the flat keeps its filtering.
        let levels = vec2<f32>(terrain_level(texture0, v.uv0), terrain_level(texture1, v.uv1));
        let blur = steep * TERRAIN_EVEN;
        var even = surface;
        if (blur > 0.0) {
            even = terrain_even(texture0, v.uv0, levels.x, blur).rgb;
            if (second_draw()) {
                even = mix(even, terrain_even(texture1, v.uv1, levels.y, blur).rgb, second.a * v.color.a);
            }
            if (keep < 1.0) {
                even = mix(surface, even, keep);
            }
        }
        surface = even;
        // On the steep banks the texture painted from above streaks down the fall line: a triplanar sampling of the
        // draw's own window takes its place (`terrain_bank`), weighted by the steepness and by `bank_share`. The flat
        // reads 0 steepness and keeps its texture bit for bit (the branch is skipped).
        let bank_weight = steep * bank_share;
        let bank_dx = dpdx(v.world);
        let bank_dy = dpdy(v.world);
        let bank_ax = dpdx(v.uv0);
        let bank_ay = dpdy(v.uv0);
        let bank_bx = dpdx(v.uv1);
        let bank_by = dpdy(v.uv1);
        if (bank_weight > 0.0) {
            surface = mix(
                surface,
                terrain_bank(v, second.a * v.color.a, bank_dx, bank_dy, bank_ax, bank_ay, bank_bx, bank_by),
                bank_weight
            );
        }
        surface = surface * terrain_detail(v, steep, keep);
    }
    // The near ground's relief (`relief`, `terrain_detail.wgsl`): its normal bent by its material's
    // slopes for the sun's and the lamps' light, the sun its stones hide, its gaps darker.
    var raised = Relief(v.normal, v.normal, 1.0, 1.0, vec4<f32>(0.0), RELIEF_DRY);
    if (RELIEF && detail_draw() && stage_frame() && mode.cutout == 0u) {
        raised = relief(v, surface);
        surface = surface * raised.colour;
    }
    let night = frame.night.x != 0.0;
    // With the computed occlusion the stage's light is ours (`own_light`), its sun shadowed by what hides the sun.
    let own = computed_occlusion() && day_on();
    // The texture's linear albedo, which under our physical light is brought to the measured ranges (`albedo_remap`).
    var albedo = pow(surface, vec3<f32>(2.2));
    if (own) {
        if (mode.tint.w == 0.0) {
            albedo = albedo_remap(albedo);
        }
        if (mode.tint.z != 0.0) {
            albedo = grass_warmed(albedo);
        }
        if (is_tuft(v) && v.specular.x > GRASS_MARK && v.specular.z > 3.5) {
            // A cover-map stage's tufts (`grass::made`, kind 4): the atlas's own colours, as the game draws them,
            // lit like the other converted cards; no ground brightness. `own_light` takes the card's hue (white, or the
            // colour map's ground hue), the atlas lifted by what that hue takes off its luminance so the mean stays.
            albedo = albedo / max(luminance(pow(baked_hue(v.color.rgb), vec3<f32>(2.2))), 0.1);
        } else if (is_tuft(v) && v.specular.x > GRASS_MARK && v.specular.z > 1.5) {
            // A converted stage's atlas cards (`grass::FX_CARD`), as CSP draws them: its bright green blades (red and
            // blue nought) take the ground's colour under them, their green the brightness; its other texels (dry
            // blades, flowers) keep their own, the card's hue (`own_light`) taken back off them. The filtered texel
            // mixes both (Prunières' base grass interleaves green and dry blades), so it is split linearly: the green
            // above its red and blue is the blades', the rest its own. On the base cards (not the pieces: their flowers
            // keep their colours) a look of ours: the rest of a green blade (its grey) takes the card's hue at
            // `FX_BLADE_BODY`, as it read near white, and a texel whose red and blue both pass its green (Prunières'
            // purple dry blades, lilac under our light) is drawn as straw (`FX_STRAW`) at its brightness.
            let linear = pow(surface, vec3<f32>(2.2));
            let green = max(linear.g - max(linear.r, linear.b), 0.0);
            let blades = albedo_remap(vec3<f32>(green)) * (v.specular.x - GRASS_MARK);
            var rest = albedo_remap(linear - vec3<f32>(0.0, green, 0.0));
            var own_share = vec3<f32>(1.0) / max(pow(baked_hue(v.color.rgb), vec3<f32>(2.2)), vec3<f32>(0.01));
            if (v.specular.z < 2.5) {
                let straw = FX_STRAW * luminance(rest);
                rest = mix(rest, straw, smoothstep(-0.05, 0.0, min(linear.r, linear.b) - linear.g));
                own_share = mix(own_share, vec3<f32>(FX_BLADE_BODY), smoothstep(0.0, 0.05, green));
            }
            albedo = blades + rest * own_share;
        } else if (is_tuft(v) && v.specular.x > GRASS_MARK) {
            // Our grass cards (`grass.rs`) take the ground's brightness under them.
            albedo = albedo * (v.specular.x - GRASS_MARK);
        } else if (is_tuft(v)) {
            // Pale tufts take the straw tint, and green leaves are no brighter than `TUFT_GREEN_MOST` (leaves measure
            // about 0.08 to 0.15): brighter, 580's lime ferns read as lit card beside our grass. Straw and snow keep
            // theirs.
            let luma = luminance(albedo);
            let pale = smoothstep(TUFT_PALE.x, TUFT_PALE.y, luma) * (1.0 - smoothstep(TUFT_SNOW.x, TUFT_SNOW.y, luma));
            albedo = albedo * mix(vec3<f32>(1.0), TUFT_STRAW, pale);
            let green = albedo.g - max(albedo.r, albedo.b);
            let y = luminance(albedo);
            albedo = albedo * mix(1.0, min(TUFT_GREEN_MOST / max(y, 1e-4), 1.0), smoothstep(0.02, 0.06, green));
        }
    }
    // A shrub's dark leaves are lifted, a tall tree's are not (`CROWN_SHRUB`, by the crown's half height).
    if (own && mode.cutout != 0u && !second_draw()) {
        let half = crown_radii(v).y;
        if (is_crown(v)) {
            albedo = albedo * mix(CROWN_LIFT, 1.0, smoothstep(CROWN_SHRUB.x, CROWN_SHRUB.y, half));
            // Roll bright green crown texels towards the upper leaf reflectance.
            // Neutral snow, bark and autumn colours keep their own albedo.
            let y = luminance(albedo);
            let excess = max(y - 0.09, 0.0);
            let green = smoothstep(0.005, 0.04, albedo.g - max(albedo.r, albedo.b));
            let leaf = min(y, 0.09) + excess / (1.0 + excess / 0.06);
            albedo *= mix(1.0, leaf / max(y, 1e-5), green * indirect_daylight());
        }
    }
    var sun_seen = 1.0;
    var colour: vec3<f32>;
    // The colour before the highlight, which a sheen replaces.
    var base = vec3<f32>(0.0);
    // The vertex with a BTB normal map's normal, which the light and the road's sheen take.
    var lit = v;
    if (own) {
        // The sun's or, once it is down, the moon's share past the shadows; a crown's own leaves shade it softly,
        // rather than its cards each other (`crown_sun_seen`). Only the one taken is worked out (both cost a shadow
        // filter); the crown's radii, from the slopes, in uniform control flow.
        var radii = vec3<f32>(1.0);
        if (mode.cutout != 0u && !second_draw()) {
            radii = crown_radii(v);
        }
        if (!second_draw() && is_crown(v)) {
            sun_seen = crown_sun_seen(v, under_cloud, radii);
        } else {
            sun_seen = own_sun_seen(v, under_cloud);
        }
        // Lit in linear light (`own_light`), which the rest of the stage's shading keeps. A BTB normal map's normal
        // takes the light; the shadows keep the face's.
        sun_normal = raised.sunward;
        sun_seen *= raised.sun;
        if (bump_draw()) {
            lit.normal = bumped(v);
            // The relief's lean on top of the normal map's (Mattila's maps are near flat: alone they left its road so).
            if (RELIEF && dot(v.normal, v.normal) > 1e-8) {
                sun_normal = normalize(lit.normal + raised.sunward - normalize(v.normal));
            }
        }
        colour = own_light(lit, sun_seen, under_cloud) * albedo;
        base = colour;
        if (highlight_draw()) {
            colour = with_highlight(colour, lit, front, sun_seen);
        }
    } else {
        // The game's look (`--no-relight`, or before the day's light is read back): a display colour, brought to linear
        // light once after the lamps.
        colour = relit(v) * surface * (0.5 * (mode.tint.x + mode.tint.y));
    }
    // Our wet road (`wet_plus`), with the puddles' addition in wet and damp weather where the surface takes it.
    let wet = frame.enhance.z != 0.0 && frame.wetness.x > 0.0;
    let wet_road = wet && detail_draw() && v.wet.x > 0.0;
    if (own && specular_draw() && !wet_road) {
        colour = with_specular(colour, v, front, sun_seen, raised.water);
    }
    // The sheen of a BTB road, where the collision surface under the vertex is tarmac (`v.wet`, `puddles::mark_roads`:
    // tarmac 1, gravel 0.5, snow -1), fading out at the road's edge; it replaces the highlight there.
    if (own && sheen_draw() && !wet_road) {
        let road = smoothstep(0.6, 0.9, v.wet.x);
        if (road > 0.0) {
            colour = mix(colour, mix(base, with_sheen(base, lit, front, sun_seen, raised.water), mode.sheen.y), road);
        }
    }
    // The game's highlight off the road's specular map: the stones' detail on gravel, so kept beside our reflection.
    // With our light, as strong as the direct light against noon's: none once the sun has set and the moon is down.
    if (specular_draw() && !night) {
        var shine = road_shine(v);
        if (own) {
            shine *= sun_seen * min(luminance(frame.day_sun.rgb) / NOON_DIRECT, 1.0);
        }
        // The game's highlight adds to the display colour (its values are calibrated on it): the one place the lit
        // stage goes through display colours (`own` only; a game look's colour is display already).
        if (own) {
            colour = to_linear(to_display(colour) + shine);
        } else {
            colour = colour + shine;
        }
    }
    // The game's shadow light maps are not used: the sun's cascades and far layer cast for any sun, and the moon.
    // How much the sun's shadows reach here (`sun_light` below fades out with it).
    let near_sun = sun_reach(v.world);
    // The car's lamps (`lamp_sum`) at night and at dusk (`frame.dusk.w`, ours), as at night over the fading daylight:
    // with our light in lux (`lamp_lux`: over pi a white face's luminance, pre-exposed), added in linear light.
    var lamps = vec3<f32>(0.0);
    if (LAMPS && (night || frame.dusk.w > 0.01)) {
        let has_normal = dot(raised.normal, raised.normal) > 1e-8;
        let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(raised.normal) * select(-1.0, 1.0, front), has_normal);
        lamps = lamp_sum(v.world, n, mode.cutout != 0u);
        if (street_on()) {
            lamps += street_sum(v.world, n, mode.cutout != 0u);
        }
    }
    if (own) {
        let lux = lamp_lux(lamps) * frame.day_sun.w / SKY_PI;
        colour = colour + albedo * lux;
    } else if (night) {
        colour = to_linear(night_lit(surface, v, front, lamps));
    } else {
        colour = to_linear(colour + lamp_albedo(surface, v) * lamp_knee(lamps) * frame.dusk.w);
    }
    // A pixel's size across the view at the point, metres (the rain's splashes, `splashes`; in uniform control flow).
    var pixel = 0.0;
    if (wet && detail_draw()) {
        pixel = min(length(dpdx(v.world)), length(dpdy(v.world)));
    }
    if (wet_road) {
        // The light on the road: its lit colour's luminance over its albedo's (a white face's, as the splashes take it).
        let light = luminance(colour) / max(luminance(albedo), 0.01);
        colour = wet_plus(colour, v, raised.water, light, pixel, select(-1.0, sun_seen, own));
    }
    // The near ground (`stage::DrawState::ground`) gets fine detail where its textures are blurred.
    if (detail_draw()) {
        colour = colour * display_gain(ground_detail(v.world));
        if (GRASS && mode.cutout == 0u) {
            colour = thatch(colour, v, cross(dpdx(v.world), dpdy(v.world)));
        }
        // The ground around the roads is soaked too, a little less (`GROUND_SOAK` of the road's, by the wetness).
        if (wet && !wet_road) {
            colour = soak(colour, GROUND_SOAK * frame.wetness.x);
        }
    }
    if (own && frame.sun_shadow.z == 0.0) {
        // Our light holds the sun's, the car's and the clouds' shadows (`own_sun_seen`); the contact shadow and the
        // leaves' glow stay.
        if (frame.ground.x != 0.0) {
            colour = colour * display_gain(1.0 - frame.ground.x * car_contact(v.world));
        }
        if (near_sun > 0.0 && frame.skylight.y > 0.0) {
            colour = colour * display_gains(1.0 + leaf_glow(v, sun_seen, first.rgb) * near_sun);
        }
    } else {
        // The sun shadow fades where the point sees little sky (in the shade of trees or banks).
        let open_sky = smoothstep(0.3, 0.8, sky_share(v));
        if (frame.shadow.x * open_sky != 0.0) {
            colour = colour * display_gain(1.0 - frame.shadow.x * car_shadow(v.world) * open_sky);
        }
        if (frame.ground.x != 0.0) {
            colour = colour * display_gain(1.0 - frame.ground.x * car_contact(v.world));
        }
        // Under a cloud's shadow (`cloud_shadow`) the sun's own shadows fade with the sunlight they take away.
        colour = colour * display_gain(1.0 - CLOUD_SHADE * under_cloud * mix(0.4, 1.0, open_sky));
        // At night the moon's shadows are in `night_lit`, off the lamps' light.
        if (near_sun > 0.0 && !night) {
            colour = colour * display_gains(mix(vec3<f32>(1.0), sun_light(v, front, open_sky, first.rgb), near_sun * (1.0 - under_cloud)));
        }
    }
    colour = backlit_linear(colour, first.rgb, v.uv0, 1.0);
    if (RELIEF_SHOW) {
        return vec4<f32>(mix(fogged(colour, v.world), raised.shown.rgb, raised.shown.a), alpha);
    }
    return vec4<f32>(fogged(colour, v.world), alpha);
}

// A texel's backlight (ours): the texel glows in the light of its emissive mask (the RBRHUD gauges' `emissive_mask`,
// `rbr_render::dials`; a car texture's own mask; the start board's digits, `rbr_render::start_board`), the mask's colour
// (the bulbs' pools on analog faces) plus its alpha in white (displays, warning lamps), always on and at its own
// luminance (`mode.glow.z`, `textures::GlowKind`) and added to the light the face reflects, so the exposure decides what
// shows (user's call, 2026-11-25; was by night and at dusk only, the brighter of the two): a dial's backlight at `DIAL_LUMINANCE`, which the day's light drowns; a display (a gauge with
// no needle: digits, bars, lamps) at `DISPLAY_LUMINANCE` by day, dimmed to a dial's as the lamps come on
// (`frame.dusk.w`), as a dash's light sensor dims it; the start board's lit lamps at an LED display's
// (`SIGNAL_LUMINANCE`) in their signal's colour. In a mirror's pass (`frame.night.z`) the light is what a
// recessed face shows past its bezel at `facing`, the cosine to the eye (`DIAL_RECESS`): the dials are flat in the
// meshes, and the windscreen, seeing them from some 75 degrees off, mirrored every face whole at night (Audi quattro
// A2, Helette). The main view sees the dials about head on, and the lamps standing out of the dash (the A2's orange
// dome) glow on their sides.
fn backlit(colour: vec3<f32>, texel: vec3<f32>, uv: vec2<f32>, facing: f32) -> vec3<f32> {
    if (mode.glow.x == 0.0) {
        return colour;
    }
    let mask = textureSampleLevel(glow_texture, texture_sampler, uv, 0.0);
    let backlight = mask.rgb + vec3<f32>(mask.a * mode.glow.y);
    let c = clamp(facing, 1e-3, 1.0);
    let shown = select(1.0, clamp(1.0 - DIAL_RECESS * sqrt(1.0 - c * c) / c, 0.0, 1.0), frame.night.z != 0.0);
    if (mode.glow.z == 1.0) {
        return max(colour, to_display(shining(backlight, texel, SIGNAL_LUMINANCE)) * shown);
    }
    let dusk = select(frame.dusk.w, 1.0, frame.night.x != 0.0);
    let l = select(DIAL_LUMINANCE, mix(DISPLAY_LUMINANCE, DIAL_LUMINANCE, dusk), mode.glow.z == 2.0);
    // The car's own instrument light (`mode.lamp`; the car description's `lights.dash`): the light behind what is
    // printed white. A coloured needle or mark is its own filter and keeps its hue, by the texel's saturation (as a
    // plain product the Golf's orange needles and red line went yellow-green under its green, 2026-12-18).
    var tint = vec3<f32>(1.0);
    if (any(mode.lamp.rgb != vec3<f32>(0.0))) {
        let top = max(texel.r, max(texel.g, texel.b));
        let own = (top - min(texel.r, min(texel.g, texel.b))) / max(top, 1e-4);
        tint = mix(mode.lamp.rgb, tint, own);
    }
    return colour + texel * backlight * tint * l * pre_exposure() * shown;
}

// `backlit` over a linear colour (the stage's). The glow adds to the display colour, as it always did (the dials' and
// the digits' look was set that way): only the draws with a glow go through it.
fn backlit_linear(colour: vec3<f32>, texel: vec3<f32>, uv: vec2<f32>, facing: f32) -> vec3<f32> {
    if (mode.glow.x == 0.0) {
        return colour;
    }
    return to_linear(backlit(to_display(colour), texel, uv, facing));
}

// A display's luminance by day, cd/m2 (ours): a sunlight-readable dash's full brightness. At 300 (a dimmed screen) the
// DiRT Impreza's bar graph stayed a dim amber under the single exposure; at 1000 it reads as lit.
const DISPLAY_LUMINANCE: f32 = 1000.0;

// The start board's lit lamps' luminance, cd/m2 (ours): a semi-outdoor LED display's, as start clocks are. A traffic
// signal's 12000 (EN 12368: about 400 cd over a 200 mm lens) went past the tone curve's peak in sunlight, whose chroma
// fade drew the red lamp pale (45N cockpit 13:00: 255, 205, 164); at 2500 it shows red by day (255, 95, 72) and glares
// red at night.
const SIGNAL_LUMINANCE: f32 = 2500.0;

// A dial's or lamp's depth in its housing over its radius (`backlit`): at 25 degrees off its axis 88 % of the face
// shows, at 75 degrees 7 %.
const DIAL_RECESS: f32 = 0.25;

// Car glass is neutral (ours, user's decision 2026-12-22): its texture's translucent texels, painted as a tint for the
// game's look, neither darken nor colour the view through it, from inside or out; only what is printed on the glass
// (sun strips, visors, banners) shows, lit. A texel is printed from its alpha's x, wholly at y, or by its colour's
// chroma (max - min) whatever its alpha (the BMW M3 E30's yellow banner at alpha 0.47); a blue or green tint's chroma
// stays under it. `glass::printed` takes the same for the windscreen's dust.
const GLASS_PRINTED: vec2<f32> = vec2<f32>(0.5, 0.75);
const GLASS_PRINTED_CHROMA: vec2<f32> = vec2<f32>(0.3, 0.45);

fn glass_printed(texel: vec4<f32>) -> f32 {
    let chroma = max(texel.r, max(texel.g, texel.b)) - min(texel.r, min(texel.g, texel.b));
    return max(smoothstep(GLASS_PRINTED.x, GLASS_PRINTED.y, texel.a),
        smoothstep(GLASS_PRINTED_CHROMA.x, GLASS_PRINTED_CHROMA.y, chroma));
}

// The share more it mirrors with rain: the water film over the glass (the sheet's own Fresnel, a rougher face).
const GLASS_WET: f32 = 0.5;

// A car layer's mirror and its share of the face (the coat over the lit colour).
struct CoatLayer {
    mirrored: vec3<f32>,
    coat: f32,
}

// A lamp's lens over its reflector bowl (ours): a sharp, Fresnel-weighted mirror over the texture, whose bright texels
// (the bowl) are chrome, a rough mirror of the surroundings; `coat` the paint's before.
fn lens_layer(surface: vec3<f32>, nv: f32, nr: vec3<f32>, view: vec3<f32>, coat: f32) -> CoatLayer {
    let lum = luminance(surface);
    let bowl = smoothstep(LENS_LUMA.x, LENS_LUMA.y, lum);
    let glass = environment_reflectance(max(nv, 1e-3), LENS_ROUGHNESS) * LENS_COAT;
    let chrome = RIM_METAL * bowl;
    let shine = paint_mirrored(reflect(-view, nr), LENS_BOWL_ROUGHNESS);
    let sharp = paint_mirrored(reflect(-view, nr), LENS_ROUGHNESS);
    let mirrored = mix(sharp, vec3<f32>(dot(shine, vec3<f32>(0.333))), chrome / max(chrome + glass, 1e-4));
    return CoatLayer(mirrored, min(max(coat, glass) + chrome * (1.0 - glass), 1.0));
}

// A tyre-wall's or rim's metal (`metal` its share of the texels times the dirt left clean): chrome's grey mirror
// (`RIM_METAL`, `RIM_ROUGHNESS`) over the paint's.
fn rim_layer(metal: f32, nr: vec3<f32>, view: vec3<f32>, mirrored: vec3<f32>, coat: f32) -> CoatLayer {
    let rim = RIM_METAL * metal;
    let shine = paint_mirrored(reflect(-view, nr), RIM_ROUGHNESS);
    return CoatLayer(mix(mirrored, vec3<f32>(dot(shine, vec3<f32>(0.333))), rim / max(rim + coat, 1e-4)), max(coat, rim));
}

// A lit draw's colour (`lit_class` 1 to 4: the car's paint, glass, lit lamps and cracks, the characters), with
// `under_cloud` of the sun taken by a cloud. Never water nor a sky face, with no specular map, and no
// lamps' light on it (`lamp_sum` is the stage's).
// The drawn triangle's own normal, toward the eye, which the smooth `normal` leaves: a plane's depth (`near / w`) is
// linear over the screen. The derivatives of `world` lose a near face's millimetres.
fn flat_normal(v: VertexOut) -> vec3<f32> {
    let m = transpose(frame.view_projection);
    let off = v.world - frame.eye.xyz;
    let ndc = vec2<f32>(dot(m[0].xyz, off), dot(m[1].xyz, off)) / dot(m[3].xyz, off);
    let step = vec2<f32>(dpdx(v.clip.z) / dpdx(ndc.x), dpdy(v.clip.z) / dpdy(ndc.y));
    return -normalize(m[0].xyz * step.x + m[1].xyz * step.y + m[3].xyz * (v.clip.z - dot(step, ndc)));
}

fn shade_car(v: VertexOut, front: bool, under_cloud: f32) -> vec4<f32> {
    let flat = flat_normal(v);
    let first = textureSampleBias(texture0, texture_sampler, v.uv0, texture_bias());
    if (PERF_SHADE == 1.0) {
        var a = first.a;
        if (ALPHA_TEST && mode.alpha_test != 0u && a <= mode.alpha_ref) { discard; }
        return vec4<f32>(v.color.rgb * first.rgb, a);
    }
    // The textures' colour, then lit by the vertex light.
    let surface = first.rgb;
    var alpha = first.a;
    var second = vec4<f32>(0.0);
    if (second_draw()) {
        second = textureSampleBias(texture1, texture_sampler, v.uv1, texture_bias());
    }
    let night = frame.night.x != 0.0;
    // The game's vertex light (the relight is the stage's, `relit`).
    var colour = v.color.rgb * surface;
    var n = normalize(v.normal) * select(-1.0, 1.0, front);
    // A converted car's normal map (`stage::Surface::normal`, ours) bends the normal the light and the reflections take; its
    // diffuse's alpha, where the draw is not blended, is then the specular strength (`gloss`).
    var gloss = 1.0;
    // A carbon finish's map in the normal slot is its weave's direction (`carbon_fibre`), not a normal map.
    var fibre = vec3<f32>(0.0);
    if (finish_carbon()) {
        fibre = carbon_fibre(v, n);
    } else if (bump_draw()) {
        n = bumped(v) * select(-1.0, 1.0, front);
        gloss = select(first.a, 1.0, mode.alpha_test != 0u);
    } else if (exterior_finish()) {
        // A class's finish (`car::shading::class_finish`: an RSF car's rim) on a texture with no specular: from its
        // brightness, the rubber's to the metal's (`WHEEL_LUMA`).
        let metal = smoothstep(WHEEL_LUMA.x, WHEEL_LUMA.y, luminance(first.rgb));
        gloss = mix(WHEEL_SPECULAR.x, WHEEL_SPECULAR.y, metal);
    }
    // The car's shadow takes only the sun's term (and a crack's glint): faces turned from the sun skip it.
    var shadowed = 0.0;
    if (lit_class() == 4u || dot(n, -frame.sun.xyz) > 0.0) {
        let cabin = cabin_set(v);
        let face = normalize(v.normal) * select(-1.0, 1.0, front);
        shadowed = car_shadow_of(v.world, face, select(flat, face, cabin), cabin, !(CABIN_LOW && in_car() && cabin));
    }
    let view = normalize(frame.eye.xyz - v.world);
    // A window's crack (ours): its normal from the crack texture's alpha, and the facets' glint in the sun.
    // The facets also mirror the surroundings, more where the crack is steep (`CRACK_MIRROR`).
    var glint = vec3<f32>(0.0);
    if (lit_class() == 4u) {
        let bumped = crack_normal(n, v.world, v.uv0);
        n = bumped.xyz;
        let sun = crack_glint(n, view) * (1.0 - shadowed) * frame.diffuse.rgb;
        glint = (sun + reflected(reflect(-view, n), 0.0) * CRACK_MIRROR) * bumped.w;
        alpha = max(alpha, clamp(max(glint.r, max(glint.g, glint.b)), 0.0, 1.0));
    }
    // In the in-car view the interior has no shadow of the car's own body and no light from the surroundings, as
    // in the game (`notes/formats.md` "Shaders and vertex layouts", car constants), and [`INTERIOR_AMBIENT`] times the ambient.
    let inside = in_car();
    // The surroundings' light (two lookups of four probes and two of the sky a pixel), only where the face takes it.
    // Inside the car: the paint outside the interior set (the bonnet through the glass), and the interior set but by
    // the day's light with the sun's cascades, where `cabin_day_lit`'s sun takes the cascades (where it would take
    // `outside.a` instead, its term is 0) and only paint open to the sky (`CABIN_OUT`) mixes in the outside's light.
    // The rest takes the interior ambient. The same frame; at Low in the cockpit on a low-end GPU the cabin's faces
    // were 3.7 of 15 ms, the most of it this lookup and `cabin_lights`'.
    var outside = vec4<f32>(1.0);
    let cascades = frame.sun_shadow.x != 0.0 && frame.sun_shadow.z == 0.0;
    let paint = mode.fresnel.z != 0.0;
    let day_cabin = day_on() && !second_draw() && DEBUG_VIEW == 0u && cascades;
    let open_paint = paint && 1.0 - v.specular.z > CABIN_OUT.x;
    let interior = cabin_set(v);
    if (!inside || (lit_class() == 1u && select(paint, !day_cabin || open_paint, interior))) {
        outside = surroundings(n, v.world);
    }
    var around = select(outside, vec4<f32>(vec3<f32>(INTERIOR_AMBIENT), 1.0), inside);
    var sunlit = 1.0;
    if (!inside) {
        sunlit = (1.0 - shadowed) * stage_sun(v.world, n, outside.a) * (1.0 - CLOUD_CAR_SHADE * under_cloud);
    }
    // With the cabin light (`cabin.wgsl`, ours) the interior set takes the sky it sees and the sun through the glass,
    // its dial faces no darker than in the game, and the body's paint seen from inside (the bonnet) the outside
    // view's light. The rest (the glass the outside is seen through, the lamps, the cracks) is lit as in the game.
    let cabin_face = CABIN && inside && lit_class() == 1u && cabin_set(v);
    if (cabin_face) {
        // With the day's light only the scrape takes this light (`cabin_day_lit` has its own).
        if (!day_on() || second_draw()) {
            let cabin = cabin_light(v, n, shadowed, under_cloud, outside);
            around = vec4<f32>(cabin.rgb, 1.0);
            sunlit = cabin.a;
        }
        colour = v.color.rgb * cabin_texel(first.rgb);
    } else if (CABIN && inside && lit_class() == 1u && mode.fresnel.z != 0.0) {
        around = outside;
        sunlit = (1.0 - shadowed) * stage_sun(v.world, n, outside.a) * (1.0 - CLOUD_CAR_SHADE * under_cloud);
    }
    // The dirt (ours; the game's by a map of each car's): the diffuse lerped to the dirt's colour where it lies on the
    // body (`body_dirt`), and the reflection reduced there but for the share the dirt keeps (`dirt::Look`). None on the
    // cabin's interior set.
    var clean = 1.0;
    // A wheel's rubber and metal by the texel's luminance (`WHEEL_LUMA`); 0 for the rest of the car.
    var metal = 0.0;
    var dirt_share = 1.0;
    if (car_role() == ROLE_WHEEL && day_lit() && car_look()) {
        metal = smoothstep(WHEEL_LUMA.x, WHEEL_LUMA.y, luminance(surface));
        colour = colour * mix(RUBBER_ALBEDO, 1.0, metal);
        // On a damp or wet stage the rubber is wet (ours, `WET_RUBBER`): darker, with more of the sun's highlight.
        let wet = min(frame.wetness.x, 1.0) * (1.0 - metal);
        colour = colour * mix(1.0, WET_RUBBER.x, wet);
        gloss = mix(gloss, max(gloss, WET_RUBBER.y), wet);
        // The dust sits low on the tyre: the rubber higher up keeps `RUBBER_DIRT_HIGH` of its dirt.
        let low = 1.0 - smoothstep(TYRE_BAND.x, TYRE_BAND.y, world_height(v.world));
        dirt_share = mix(mix(RUBBER_DIRT_HIGH, 1.0, low), 1.0, metal);
    }
    if (mode.fresnel.w != 0.0 && !cabin_face) {
        let covered = body_dirt(v, front);
        colour = mix(colour, frame.car_dirt.rgb, covered);
        clean = 1.0 - covered * (1.0 - frame.car_dirt.w);
    }
    if (car_role() == ROLE_WHEEL) {
        // A wheel's or mud flap's spatter by the dirt level (ours, `dirt::spatter`, with the surfaces' dirt), in spots
        // of a value noise over its texels (so of about one size on every car) over a film.
        let texels = v.uv0 * vec2<f32>(textureDimensions(texture0)) / SPATTER_TEXELS;
        let spots = 0.6 * value_noise(vec3<f32>(texels, 2.3)) + 0.4 * value_noise(vec3<f32>(texels * 4.0, 5.1));
        var covered = frame.wetness.y * (SPATTER_FILM + SPATTER_SPOTS * smoothstep(0.45, 0.8, spots));
        if (day_lit() && car_look()) {
            covered = covered * mix(RUBBER_SPATTER, 1.0, metal) * dirt_share;
        }
        colour = mix(colour, frame.car_dirt.rgb, covered);
        clean = clean * (1.0 - covered * (1.0 - frame.car_dirt.w));
    }
    if (mode.car.x != 0.0 && frame.wetness.y > 0.0) {
        // A pane's mud film by the dirt level times its share (ours, `dirt::grime`), in patches of a value noise
        // on the pane's uv with clearer glass between them; the wet mud keeps `GRIME_SHEEN` of the reflection.
        let film = frame.wetness.y * mode.car.x;
        let patches = 0.65 * value_noise(vec3<f32>(v.uv0 * GRIME_SCALE, 0.0))
            + 0.35 * value_noise(vec3<f32>(v.uv0 * GRIME_SCALE * 4.0, 1.7));
        let covered = GRIME_MOST * film * smoothstep(0.3, 0.7, patches);
        colour = mix(colour, frame.car_dirt.rgb, covered);
        alpha = mix(alpha, 1.0, covered);
        clean = 1.0 - covered * (1.0 - GRIME_SHEEN);
    }
    // Rain on the paint (ours, `wet_paint`): a film darkens and saturates the base, the beads and streaks break the
    // reflection's normal.
    var nr = n;
    var film = 0.0;
    if (day_lit() && lit_class() == 1u && !cabin_face && frame.wind.z > 0.0 && mode.fresnel.y * mode.fresnel.z > 0.0) {
        let wp = wet_paint(n, v.world);
        nr = wp.normal;
        film = WET_FILM;
        colour = wet_base(colour, v.world) * (1.0 - WET_DROP * wp.drops);
    }
    // A lamp's lens (ours; the lit lamps' parts glow, `lit_class` 3).
    let lens = car_role() == ROLE_LENS && lit_class() == 1u && day_lit() && car_look() && !cabin_face;
    var shaded: vec3<f32>;
    var visible = 1.0;
    if (day_lit() && !cabin_face && car_look()) {
        visible = body_occlusion(n, v.world);
        if (SUN_MASK) {
            let contact = contact_at(pixel, v.world);
            visible = combine_ao(visible, contact * contact);
        }
        body_visible = visible;
    }
    if (cabin_face && day_on()) {
        // The cabin debug view (`viewer --debug-view`, `cabin_debug` in `cabin.wgsl`): the term alone as a
        // display grey, passed through unexposed and untonemapped by `post.wgsl`, with no reflection, sheen,
        // glow or fog on it.
        if (DEBUG_VIEW != 0u) {
            return vec4<f32>(vec3<f32>(cabin_debug(colour, v, n, shadowed, under_cloud, outside)), 1.0);
        }
        shaded = cabin_day_lit(colour, v, n, view, shadowed, under_cloud, outside, gloss, fibre);
    } else if (exterior_finish() && day_lit()) {
        // A finish's highlight in place of the class's (`finish.wgsl`).
        let sun = finish_sun(v, n, view, gloss, fibre, EXTERIOR_PHONG) * frame.day_sun.rgb * sunlit;
        shaded = pow(pow(lit(colour, n, view, sunlit, around.rgb, v.world, 0.0), vec3<f32>(2.2)) + sun, vec3<f32>(1.0 / 2.2));
    } else {
        shaded = lit(colour, n, view, sunlit, around.rgb, v.world, gloss);
    }
    // The Fresnel weight of the sky reflection: Schlick with F0 = 0.125 (`c91`), clamped to
    // [FresnelMin, FresnelMax] (`c92`), times Kf. Glass adds half of it to the alpha (`CarGlass`: `t0.a + 0.5 * F * Kf`);
    // other classes reflect where the diffuse alpha is (`CarPaint`: the reflection times `t0.a`).
    let nv = clamp(dot(n, view), 0.0, 1.0);
    var f = clamp(0.125 + 0.875 * pow(1.0 - nv, 5.0), mode.fresnel.x, mode.fresnel.y) * mode.fresnel.z;
    // With the day's light a dielectric's (Schlick, F0 0.04) where the class reflects at all. In the cockpit the paint
    // seen through the glass (the bonnet and wings: the body outside the interior set, and in it the paint open to the
    // sky as `cabin_light` takes it) takes the outside view's clear coat too. Not `cabin_open`'s cone: a bonnet's
    // grazing reflection, toward the horizon ahead, lies outside its cone about the sky it sees, and was cut.
    var cockpit_coat = 0.0;
    if (CABIN && inside && day_on() && lit_class() == 1u && mode.fresnel.z != 0.0) {
        cockpit_coat = select(1.0, smoothstep(CABIN_OUT.x, CABIN_OUT.y, 1.0 - v.specular.z), cabin_face);
    }
    let physical = day_lit() || cockpit_coat > 0.0;
    // An exterior finish owns the reflection: no class Fresnel shine, clear coat or rim chrome over it (`finish.wgsl`).
    let finish_owns = exterior_finish();
    if (physical) {
        f = select(0.0, 0.04 + 0.96 * pow(1.0 - nv, 5.0), mode.fresnel.y * mode.fresnel.z > 0.0);
    }
    if (lit_class() == 2u) {
        // With the day's light the glass mirrors what the paint does (`paint_mirrored`). Not seen from inside: the ray
        // the glass sends back goes into the cabin, which hides the outside the cube holds (sky and trees laid over
        // the view ahead); the windscreen's pane mirrors the cabin (`glass.wgsl`, with `windscreen`).
        let mirrored = select(reflected(reflect(-view, n), 0.0), paint_mirrored(reflect(-view, n), COAT_ROUGHNESS), physical);
        let mirror_share = select(f * clean, 0.0, physical && inside);
        colour = shaded + mirrored * mirror_share;
        alpha = clamp(alpha + 0.5 * mirror_share, 0.0, 1.0);
        if (physical && !inside && car_role() == ROLE_WINDOW) {
            // Seen from outside the pane mirrors the surroundings by their own weight F, not the blend's alpha times F
            // (a tenth of it), and lets the rest of the view through but what is printed on it (`glass_printed`).
            let rain = select(0.0, 1.0, frame.wind.z > 0.0);
            let reflect_share = min(f * clean * (1.0 + GLASS_WET * rain), 1.0);
            let body = first.a * glass_printed(first);
            let seen = 1.0 - (1.0 - reflect_share) * (1.0 - body);
            colour = (mirrored * reflect_share + shaded * body * (1.0 - reflect_share)) / max(seen, 1e-4);
            alpha = seen;
        }
        // The cabin's opaque glass is its mirrors (`cabin_mirror`).
        if (CABIN && inside && cabin_set(v)) {
            colour = cabin_mirror(first.rgb, reflect(-view, n));
        }
    } else {
        // Paint reflects less and a little blurred (`PAINT_GLOSS`).
        var shine = reflected(reflect(-view, n), PAINT_GLOSS.y) * f * PAINT_GLOSS.x * alpha * clean;
        // In the cabin only paint open to the sky (the bonnet seen through the glass, as `cabin_light` takes it) keeps
        // its reflection, of what it sees out of the windows (`cabin_open`); the rest none, whatever its class's Fresnel
        // (the Clio Rally3's dash, `Kf` 1 from 0, read as glass). The plastics' faint sheen of the sky (2 to 3 %) went
        // 2026-12-17 (user decision): 0.18 ms on a slow GPU.
        if (cabin_face) {
            let paint = select(0.0, smoothstep(CABIN_OUT.x, CABIN_OUT.y, 1.0 - v.specular.z), mode.fresnel.z != 0.0);
            // With the day's light the coat takes the open paint's reflection.
            let open = select(shine * cabin_open(cabin_seen(v), 1.0 - v.specular.z, reflect(-view, n)), vec3<f32>(0.0), physical);
            if (finished()) {
                let seen = cabin_open(cabin_seen(v), 1.0 - v.specular.z, reflect(-view, n));
                shaded = finish_over(shaded, finish_mirror(v, n, view, gloss, seen, shaded));
            }
            shine = open * paint;
        } else if (finish_owns) {
            // A finish's reflection in place of the class's and of the clear coat (`finish.wgsl`).
            let open = specular_occlusion(visible, nv, mix(FINISH_BLUR.x, FINISH_BLUR.y, mode.finish[1].w) / 7.0);
            shaded = finish_over(shaded, finish_mirror(v, n, view, gloss, open, shaded));
            shine = vec3<f32>(0.0);
        }
        colour = shaded + shine;
        // With the day's light the clear coat (`COAT_ROUGHNESS`).
        if (physical) {
            let sky_dim = mix(1.0, WET_SKY, film);
            let roughness = COAT_ROUGHNESS * (1.0 - film * (1.0 - WET_ROUGHNESS));
            var coat = select(0.0, environment_reflectance(max(nv, 1e-3), roughness), f > 0.0 && !finish_owns) * alpha * clean
                * select(1.0, cockpit_coat, inside);
            if (lit_class() == 1u && car_look()) {
                coat = min(coat * COAT_STRENGTH, 1.0);
            }
            var mirrored = paint_mirrored(reflect(-view, nr), roughness);
            if (lens) {
                let layer = lens_layer(surface, nv, nr, view, coat);
                mirrored = layer.mirrored;
                coat = layer.coat;
            }
            if (metal > 0.0 && !finish_owns) {
                let layer = rim_layer(metal * clean, nr, view, mirrored, coat);
                mirrored = layer.mirrored;
                coat = layer.coat;
            }
            // Lagarde's specular occlusion from the body's occlusion: a sharp lobe cut harder than a rough one.
            let mirror_seen = specular_occlusion(visible, nv, roughness);
            colour = pow(pow(shaded, vec3<f32>(2.2)) * (1.0 - coat) + pow(mirrored, vec3<f32>(2.2)) * coat * sky_dim * mirror_seen, vec3<f32>(1.0 / 2.2));
        }
    }
    if (CABIN && inside && v.specular.y >= CABIN_MIRROR_GLASS) {
        colour = cabin_mirror(first.rgb, reflect(-view, n));
    }
    // A mirror's glass with its image (`mirrors.wgsl`, ours), opaque.
    let mirror = mirror_of(v);
    if (mirror < MIRROR_COUNT) {
        colour = mirror_image(mirror, v.world);
        alpha = 1.0;
    }
    // With the day's light the glass seen from inside passes the view whole (`glass_printed`): only what is printed on
    // it shows, lit as in the game. The pane's two faces' loss, dust and water are the windscreen's (`glass.wgsl`).
    let pane = car_role() == ROLE_WINDOW || car_role() == ROLE_INTERIOR_GLASS;
    if (inside && day_on() && pane && mirror >= MIRROR_COUNT) {
        colour = shaded;
        alpha = first.a * glass_printed(first);
    }
    colour = colour + glint;
    // A lit lamp's part (`stage::Shade::glow`) shines at its lamp's luminance (ours, `lamp_shown`): where its texture
    // is bright, or with an emissive mask (`mode.glow.x`: a DiRT Rally car's `_lights_on`) where the mask's colour is,
    // which takes the place of the backlight.
    if (lit_class() == 3u) {
        let emitted = textureSampleLevel(glow_texture, texture_sampler, v.uv0, 0.0).rgb;
        colour = max(colour, to_display(lamp_shown(select(first.rgb, emitted, mode.glow.x != 0.0), v.world, view)));
    } else {
        colour = backlit(colour, first.rgb, v.uv0, dot(n, view));
    }
    // The scrape (`CarPaint`, `CarPaintInt`): the scrape texel times the diffuse light (`t3 * v0`, no highlight or
    // reflection) replaces the paint by `sat(v0.w * t3.a)`, `v0.w` being the vertex's damage weight / 100.
    if (second_draw()) {
        let scraped = LIGHT_SCALE * second.rgb * light(n, sunlit, around.rgb, v.world);
        colour = mix(colour, scraped, clamp(v.color.a * second.a, 0.0, 1.0));
    }
    if (ALPHA_TEST && mode.alpha_test != 0u && alpha <= mode.alpha_ref) {
        discard;
    }
    // With the cabin light the air inside the car is clear: the stage's fog, whose range can start behind the eye,
    // does not grey the interior set; the glass and what is seen through it keep theirs.
    if (CABIN && in_car() && lit_class() != 0u && cabin_set(v)) {
        return vec4<f32>(to_linear(colour), alpha);
    }
    return vec4<f32>(fogged(to_linear(colour), v.world), alpha);
}

// The baked vertex light of an unlit world draw moved from the bake's sun to the drawn one (`relight.rs`, ours): the
// bake's `w * facing` comes out of the luminance and the drawn sun's goes in, keeping the hue. At least
// `RELIGHT_FLOOR` of the baked light stays (its ambient and occlusion). Foliage carries the ground's normal under it
// (`relight::Ground`), so it shifts with the ground.
const RELIGHT_FLOOR: f32 = 0.35;

// How much of the sky a stage vertex sees, 0 to 1 (ours): its baked light less the bake's sun (`relit`), over open
// ground's (`relight::Relight::open`, `frame.night.w`), so it holds for any sun. Without the relight, the vertex light
// over a typical open ground's.
fn sky_share(v: VertexOut) -> f32 {
    if (computed_occlusion()) {
        return 1.0 - v.sky.z;
    }
    let baked = luminance(v.color.rgb);
    if (frame.relight.w == 0.0 || frame.night.w == 0.0) {
        return clamp(baked / 0.5, 0.0, 1.0);
    }
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal), dot(v.normal, v.normal) > 1e-8);
    let before = max(dot(n, frame.relight.xyz), 0.0);
    return clamp((baked - frame.relight.w * before) / frame.night.w, 0.0, 1.0);
}

// Whether the stage's ambient occlusion is the computed one (`sky_occlusion.rs`): with the relight, which gives the
// open ground's light it scales (`frame.night.w`).
fn computed_occlusion() -> bool {
    return frame.night.w > 0.0;
}

fn relit(v: VertexOut) -> vec3<f32> {
    let c = v.color.rgb;
    let computed = computed_occlusion();
    if (frame.relight.w == 0.0 && !computed) {
        return c;
    }
    // Draws without a normal (the interactive props: signs, boards) are taken as facing up.
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal), dot(v.normal, v.normal) > 1e-8);
    let before = max(dot(n, frame.relight.xyz), 0.0);
    let after = max(dot(n, -frame.sun.xyz), 0.0);
    let baked = max(luminance(c), 1e-3);
    // The bake's ambient, or with the computed occlusion the open ground's times the sky the vertex sees, in the light
    // of the sky along the mean direction it sees it in under the physically based sky (`sky_ambient`, as the lit
    // draws take it); the bake keeps only its hue.
    var ambient = vec3<f32>(max(baked - frame.relight.w * before, RELIGHT_FLOOR * baked));
    if (computed) {
        ambient = vec3<f32>(frame.night.w * (1.0 - v.sky.z)) * sky_ambient(sky_direction(v.sky.xy, n));
    }
    let lit = ambient * frame.relight_light.w * frame.dusk.rgb + frame.relight.w * after * frame.relight_light.rgb;
    return c / baked * lit;
}

// The stage's light with the computed occlusion (ours), linear (irradiance; the texture's linear colour times it is the
// linear colour): the day's light from the sky's tables (`frame.day_sky`, `frame.day_sun`). The sky's above the
// horizon, times the sky the vertex sees, as much as a face turned `n` gets of it, in the colour of the sky it sees
// (along its bent normal); the sun's by its facing and `sun_seen`, its share of the sun past the stage's, the car's
// and the clouds' shadows, so a shadow is the sky's light alone; the stage's light below the horizon (`bounce.rs`),
// its sunlit share dimmed under a cloud's shadow with the ground's. The bake gives only the hue, as a filter (over its
// brightest channel: a tint never brightens the texture, so the crowds' coloured clothes stay as dark as they are
// saturated), white where it is black.
// The bounce's strength (`bounce.rs`): 1 is a Lambertian ground's, its linear albedo times its light.
const BOUNCE: f32 = 1.0;

// The bake's hue of vertex colour `c`, as `own_light` takes it.
fn baked_hue(c: vec3<f32>) -> vec3<f32> {
    let most = max(c.r, max(c.g, c.b));
    return mix(vec3<f32>(1.0), c / max(most, 1e-3), smoothstep(0.02, 0.08, most));
}

// Fade the daylight treatment with the true sun elevation, including at moonrise.
fn indirect_daylight() -> f32 {
    return smoothstep(0.0, 0.18, frame.skylight.y) * (1.0 - frame.night.x);
}

fn own_light(v: VertexOut, sun_seen: f32, under_cloud: f32) -> vec3<f32> {
    let hue = baked_hue(v.color.rgb);
    var n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal), dot(v.normal, v.normal) > 1e-8);
    let tuft = is_tuft(v);
    let crown = is_crown(v) && !second_draw();
    var height = 1.0;
    if (tuft) {
        height = v.wet.x;
        n = tuft_normal(v, n);
    }
    if (crown) {
        height = clamp(0.5 + 0.5 * crown_at(v).y, 0.0, 1.0);
    }
    let ground_sky = open_sky_light(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 1.0, 0.0));
    let sky_unit = frame.day_sky.rgb;
    let sun_unit = frame.day_sun.rgb;
    // The sky the vertex sees (`1 - v.sky.z`) is taken with the screen's occlusion at the end (`combine_ao`).
    var sky = sky_unit * open_sky_light(n, sky_direction(v.sky.xy, n)) / max(ground_sky, vec3<f32>(1e-4));
    // A fence span lets `through` of the light on its other side through (`fences::THROUGH`): the sun's on that side,
    // and its sky and bounce taken as this side's (an upright film sees much the same either way).
    let through = select(0.0, v.specular.z, is_fence(v));
    // The ground's relief turns the sun's light alone (`relief`): the sky's is the whole face's.
    let facing = dot(select(n, normalize(sun_normal), RELIEF && !tuft && dot(sun_normal, sun_normal) > 1e-8), -frame.sun.xyz);
    var sun = sun_unit * (max(facing, 0.0) + through * max(-facing, 0.0)) * sun_seen;
    var bounce = BOUNCE * (sky_unit * v.bounce_sky + sun_unit * v.bounce_sun * (1.0 - under_cloud));
    var occlusion = 1.0;
    var ambient_occlusion = 1.0;
    if (tuft || crown) {
        // Blades lit from both sides: a wrapped facing (a crown's tighter, to keep its lit and shaded halves) and the
        // light through them behind.
        // Tufts, our grass cards (`grass.rs`) and the stage's alike, are lit as a dense field: a tight wrap, so each
        // clump has a lit and a shaded side, the sun and the sky shut out deeper down it, the sun the more the lower it
        // is (`GRASS_SUN_BASE` from a low sun to a high one), no straw in their tips, and the light through the blades
        // tinted by their vertex colour. Lit as lone tufts (a wide wrap, warm tips), 580's ferns were 2.4 to 3.7 times
        // as bright as our grass beside them.
        let wrap = select(GRASS_WRAP, CROWN_WRAP, crown);
        let wrapped = max(facing + wrap, 0.0) / (1.0 + wrap);
        let behind = max(-facing, 0.0);
        let base = mix(GRASS_SUN_BASE.x, GRASS_SUN_BASE.y, smoothstep(0.1, 0.8, -frame.sun.y));
        var shade = mix(base, 1.0, smoothstep(0.0, GRASS_RISE, height));
        let leaf = pow(hue, vec3<f32>(2.2));
        var through_tint = leaf / max(max(leaf.r, max(leaf.g, leaf.b)), 1e-3);
        var tip = mix(vec3<f32>(1.0), GRASS_TIP, smoothstep(0.5, 1.0, height));
        if (crown) {
            // Only the crown's inside is shaded from the sun, not its lit surface; little of the sun comes through its
            // leaves (`CROWN_TRANSMIT`).
            shade = mix(CROWN_INNER, 1.0, smoothstep(0.2, 0.9, length(crown_at(v))));
            tip = vec3<f32>(1.0);
        }
        let transmit = select(TUFT_TRANSMIT, CROWN_TRANSMIT, crown);
        sun = sun_unit * (wrapped + transmit * behind * through_tint) * sun_seen * shade * tip;
        // The sky's light is near neutral on the stage's tufts (their grey-green textures read bluish under a blue
        // sky; our grass has the ground's hue, a crown the sky's), and the sunlit ground around a plant sends its warm
        // light up from below.
        let ours = tuft && v.specular.x > GRASS_MARK;
        let grey = luminance(sky);
        sky = mix(vec3<f32>(grey), sky, select(TUFT_SKY_TINT, 1.0, ours || crown));
        bounce = bounce + TUFT_GROUND * (sky_unit * 0.5 + sun_unit * max(-frame.sun.y, 0.0) * sun_seen) * (1.0 - height);
        occlusion = mix(GRASS_BASE, 1.0, smoothstep(0.0, GRASS_RISE, height));
        if (ours && v.specular.z > 1.5) {
            // A converted stage's GrassFX tufts (`grass::FX_CARD`): taller and sparser than ours, dark at the root and
            // warm at the tip, as CSP draws them.
            let ramp = smoothstep(0.0, 1.0, height);
            occlusion = mix(FX_GRASS_ROOT, 1.0, ramp);
            sun = sun * mix(vec3<f32>(FX_GRASS_ROOT), FX_GRASS_TIP, ramp);
            sky = sky * mix(vec3<f32>(1.0), FX_GRASS_TIP, ramp);
        }
        if (crown) {
            // The sky's and the ground's light, not the sun's, is shut out of a crown's lower and inner parts.
            ambient_occlusion = mix(CROWN_BASE, 1.0, smoothstep(0.0, 0.6, height)) * mix(CROWN_INNER, 1.0, smoothstep(0.2, 1.0, length(crown_at(v))));
            occlusion = 1.0;
        }
    }
    // A fence's from the ground's maps where it looks, as the car's (`light_sum`): its cloth moves, and the bake's
    // stage meshes (`bounce.rs`) give its thin faces little.
    if (is_fence(v) && frame.ground_grid.z != 0.0) {
        let g = ground_bounce(v.world, n);
        bounce = BOUNCE * (sky_unit * g.sky + sun_unit * g.sun * (1.0 - under_cloud));
    }
    // The contact shading on the sky's and the bounce's light, never the sun's (`contact_light`). The sky's takes the
    // darker of it and the sky the vertex sees, as `combine_ao` means: multiplied, the road under Odry's trees (0.06 of
    // the sky) took the screen's 0.3 near the car on top.
    var contact = 1.0;
    if (SUN_MASK) {
        contact = contact_at(pixel, v.world);
    }
    let sky_seen = combine_ao(min(ambient_occlusion, 1.0 - v.sky.z), contact);
    let ambient_seen = combine_ao(ambient_occlusion, contact);
    // Foliage cards see the sky through gaps in their own canopy. Keep direct
    // sun and transmission, attenuate diffuse light most in closed crowns.
    if (tuft || crown) {
        let open = smoothstep(0.08, 0.95, min(ambient_occlusion, 1.0 - v.sky.z));
        let diffuse = mix(1.0, mix(0.36, 0.88, open), indirect_daylight());
        sky *= diffuse;
        bounce *= diffuse;
    }
    return pow(hue, vec3<f32>(2.2)) * (((sky * sky_seen + bounce * ambient_seen) * ((1.0 + through) * mode.tint.x) + sun * mode.tint.y) * occlusion);
}

// A grass tuft's or low bush's pixel (`foliage::with_plants`: `specular.y` 1, `wet` its share of height, `uv1` the way
// out across), lit as vegetation rather than as a flat card (ours), as our grass is (`GRASS_*`). The straw tint on its
// pale texels (the retail textures are a grey-green with no straw in them; not the snow's), its green leaves no brighter
// than `TUFT_GREEN_MOST`, a normal that turns out of the tuft by `TUFT_BEND` at the tip, its transmission behind
// `TUFT_TRANSMIT`, the sky's colour kept `TUFT_SKY_TINT` (a crown and our grass keep all of it), and the ground's
// `TUFT_GROUND` returned from below.
const TUFT_STRAW: vec3<f32> = vec3<f32>(1.07, 1.03, 0.9);
// `specular.x` of our grass cards past this is their brightness (`grass::GRASS_MARK`); a tuft's sunlit tips' lift,
// wrap, occlusion and sun at the foot, and the share of height both reach 1 at.
const GRASS_MARK: f32 = 4.0;
const GRASS_TIP: vec3<f32> = vec3<f32>(1.12);
const GRASS_WRAP: f32 = 0.3;
const GRASS_BASE: f32 = 0.6;
const GRASS_SUN_BASE: vec2<f32> = vec2<f32>(0.4, 0.6);
const GRASS_RISE: f32 = 0.9;
// A converted stage's GrassFX tufts: the light at the root (the dense field's roots near black at 0.25), and the tint
// at the tip (ours).
const FX_GRASS_ROOT: f32 = 0.45;
const FX_GRASS_TIP: vec3<f32> = vec3<f32>(1.2, 1.0, 0.95);
// A converted stage's base cards (ours): the straw its dry texels are drawn as (luminance 1.5), and the share of its
// brightness a green blade's grey keeps when it takes the card's hue.
const FX_STRAW: vec3<f32> = vec3<f32>(1.35, 1.0, 0.55) / 1.042 * 1.5;
const FX_BLADE_BODY: f32 = 0.8;
const TUFT_PALE: vec2<f32> = vec2<f32>(0.06, 0.16);
const TUFT_SNOW: vec2<f32> = vec2<f32>(0.3, 0.5);
const TUFT_GREEN_MOST: f32 = 0.09;
const TUFT_BEND: f32 = 0.8;
const TUFT_TRANSMIT: f32 = 0.35;
const TUFT_SKY_TINT: f32 = 0.4;
const CROWN_LIFT: f32 = 1.5;
const CROWN_SHRUB: vec2<f32> = vec2<f32>(1.0, 3.0);
const CROWN_BASE: f32 = 0.75;
const CROWN_WRAP: f32 = 0.25;
const CROWN_INNER: f32 = 0.7;
// A crown's sun through its leaves, behind (a tuft's is `TUFT_TRANSMIT`): at 0.35 and straw-tinted, Joux Verte's
// backlit spruces glowed lime and yellow where CSP draws them olive (`notes/renderer.md`, 2026-11-20).
const CROWN_TRANSMIT: f32 = 0.1;
const TUFT_GROUND: vec3<f32> = vec3<f32>(0.3, 0.24, 0.14);

fn is_tuft(v: VertexOut) -> bool {
    return mode.cutout != 0u && !second_draw() && v.specular.y > 0.5 && v.specular.y < 1.5 && v.specular.z > 0.5
        && !is_crown(v);
}

fn tuft_normal(v: VertexOut, up: vec3<f32>) -> vec3<f32> {
    let out = vec3<f32>(v.uv1.x, 0.5, v.uv1.y);
    return normalize(mix(up, normalize(out), TUFT_BEND * smoothstep(0.0, 0.8, v.wet.x)));
}

// Whether the frame has the day's light from the sky's tables (`own_light`).
fn day_on() -> bool {
    return frame.day_sky.w > 0.0;
}

// The share of the sun `v` gets past the stage (the cascades where they reach, past them the world layer, when the sky
// is not overcast), the car (its shadow map) and the clouds (`under_cloud`).
fn own_sun_seen(v: VertexOut, under_cloud: f32) -> f32 {
    var seen = 1.0 - under_cloud;
    if (frame.shadow.x != 0.0) {
        seen *= 1.0 - car_shadow(v.world);
    }
    let near = sun_reach(v.world);
    if (seen > 0.0 && frame.sun_shadow.z == 0.0) {
        let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal), dot(v.normal, v.normal) > 1e-8);
        // Inside the cascades' reach the world layer's filter is not needed (`mix` at 1).
        if (near >= 1.0) {
            seen *= sun_lit(v.world, n);
        } else if (near > 0.0) {
            seen *= mix(world_lit(v.world, n), sun_lit(v.world, n), near);
        } else {
            seen *= world_lit(v.world, n);
        }
    }
    return seen;
}

// Whether `v` is on a crown's card (`foliage::TREE_CARD`, `specular.x` 0.3).
fn is_crown(v: VertexOut) -> bool {
    return mode.cutout != 0u && v.specular.x > 0.15 && v.specular.x < 0.45;
}

// Where a crown's pixel is in its ellipsoid (`foliage::with_plants`): centre 0, surface 1. Not on draws with a second
// texture, whose `uv1` it would take.
fn crown_at(v: VertexOut) -> vec3<f32> {
    return vec3<f32>(v.uv1.x, v.wet.x, v.uv1.y);
}

// The crown's half extents at the pixel, metres: the world position's slopes over the crown position's, which are
// affine in each other. The crown is round across (`foliage::with_plants`), so a card at any heading gives its radius
// across from the slope along it, and the same as the other wings' do.
fn crown_radii(v: VertexOut) -> vec3<f32> {
    let q1 = dpdx(crown_at(v));
    let q2 = dpdy(crown_at(v));
    let p1 = dpdx(v.world);
    let p2 = dpdy(v.world);
    let first = length(q1.xz) > length(q2.xz);
    let across = length(select(p2.xz, p1.xz, first)) / max(length(select(q2.xz, q1.xz, first)), 1e-6);
    let upright = abs(q1.y) > abs(q2.y);
    let up = abs(select(p2.y, p1.y, upright)) / max(abs(select(q2.y, q1.y, upright)), 1e-6);
    return max(vec3<f32>(across, up, across), vec3<f32>(0.1));
}

// The share of the sun a crown's pixel gets (ours), in place of `own_sun_seen`: its own leaves by how deep it lies
// toward the sun, Beer-Lambert over the way out of its ellipsoid (`CROWN_DENSITY` per mean radius, at least
// `CROWN_SELF_LEAST`), instead of its cards' hard shadows on each other; the rest of the stage from where the sun's ray
// leaves the crown, so that other trees and the ground still cast.
const CROWN_DENSITY: f32 = 1.0;
const CROWN_SELF_LEAST: f32 = 0.15;

fn crown_sun_seen(v: VertexOut, under_cloud: f32, r: vec3<f32>) -> f32 {
    var seen = 1.0 - under_cloud;
    if (frame.shadow.x != 0.0) {
        seen *= 1.0 - car_shadow(v.world);
    }
    if (frame.sun_shadow.z != 0.0) {
        return seen;
    }
    let s = -frame.sun.xyz;
    let q = crown_at(v);
    let sq = s / r;
    let a = dot(sq, sq);
    let b = dot(q, sq);
    let c = dot(q, q) - 1.0;
    let disc = b * b - a * c;
    let t = select(0.0, max((-b + sqrt(max(disc, 0.0))) / a, 0.0), disc > 0.0);
    let own = mix(CROWN_SELF_LEAST, 1.0, exp(-CROWN_DENSITY * t * 3.0 / (r.x + r.y + r.z)));
    let out = v.world + s * (t + 0.5);
    let near = sun_reach(out);
    var lit = 1.0;
    if (near > 0.0) {
        let p = sun_point(out, vec3<f32>(0.0));
        if (p.layer >= 0) {
            lit = texel_filter(p.uv, p.layer, p.depth);
        }
    }
    if (near >= 1.0) {
        return seen * own * lit;
    }
    return seen * own * mix(world_lit(out, vec3<f32>(0.0)), lit, near);
}

// The depth prepass of the alpha-tested draws (`renderer::DrawPass`): `fs_main`'s alpha test on the texture's
// alpha, so that the pixels it keeps are the ones `fs_main` would. The colour, the normal
// `own_sun_seen` takes, is written only for the sun's mask (`sun_mask.wgsl`).
@fragment
fn fs_prepass(v: VertexOut) -> @location(0) vec4<f32> {
    if (grass_dithered(v)) {
        discard;
    }
    let alpha = textureSampleBias(texture0, texture_sampler, v.uv0, texture_bias()).a;
    if (ALPHA_TEST && mode.alpha_test != 0u && alpha <= mode.alpha_ref) {
        discard;
    }
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal), dot(v.normal, v.normal) > 1e-8);
    return vec4<f32>(n * 0.5 + 0.5, 1.0);
}

// The crack's normal (ours, `crack_decal.rs`): the alpha is a height, its slope across a texel tilts `n` in the
// cotangent frame of the face's uv; `w` is how steep it is (0 on clear glass). `CRACK_BUMP` scales the slope.
const CRACK_BUMP: f32 = 1.5;
const CRACK_MIRROR: f32 = 0.6;

fn crack_normal(n: vec3<f32>, p: vec3<f32>, uv: vec2<f32>) -> vec4<f32> {
    let dp1 = dpdx(p);
    let dp2 = dpdy(p);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let texel = max(1.0 / vec2<f32>(textureDimensions(texture0)), max(abs(duv1), abs(duv2)));
    let h = vec4<f32>(
        textureSampleBias(texture0, texture_sampler, uv + vec2<f32>(texel.x, 0.0), texture_bias()).a,
        textureSampleBias(texture0, texture_sampler, uv - vec2<f32>(texel.x, 0.0), texture_bias()).a,
        textureSampleBias(texture0, texture_sampler, uv + vec2<f32>(0.0, texel.y), texture_bias()).a,
        textureSampleBias(texture0, texture_sampler, uv - vec2<f32>(0.0, texel.y), texture_bias()).a,
    );
    let slope = vec2<f32>(h.x - h.y, h.z - h.w) * CRACK_BUMP;
    let side2 = cross(dp2, n);
    let side1 = cross(n, dp1);
    var t = side2 * duv1.x + side1 * duv2.x;
    var b = side2 * duv1.y + side1 * duv2.y;
    let scale = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
    t = t * scale;
    b = b * scale;
    return vec4<f32>(normalize(n - slope.x * t - slope.y * b), clamp(length(slope), 0.0, 1.0));
}

// The sun's glint on the crack's facets (ours): a tight highlight of the bumped normal.
fn crack_glint(n: vec3<f32>, view: vec3<f32>) -> f32 {
    let to_sun = -frame.sun.xyz;
    let h = normalize(to_sun + view);
    return 2.0 * pow(max(dot(n, h), 0.0), 90.0) * step(0.0, dot(n, to_sun));
}

// The panes' mud film (ours, `dirt::grime`): its patches per unit of uv, the most it covers, and the share of the
// reflection the wet mud keeps.
const GRIME_SCALE: f32 = 12.0;
const GRIME_MOST: f32 = 0.55;
const GRIME_SHEEN: f32 = 0.4;
// The wheels' and mud flaps' spatter (ours, `dirt::spatter`): its spots' size in texels, and how much its film and
// its spots cover at the full level.
const SPATTER_TEXELS: f32 = 8.0;
const SPATTER_FILM: f32 = 0.3;
const SPATTER_SPOTS: f32 = 0.35;
// A wheel's texels by their luminance (ours, with the day's light): below the first the tyre's rubber, whose albedo is
// `RUBBER_ALBEDO` of the texture's and whose spatter `RUBBER_SPATTER` of the rim's; above the second the rim's metal,
// which mirrors the surroundings by `RIM_METAL` (a bright metal's reflectance, rough by `RIM_ROUGHNESS`) in the
// cube's grey, between them the blend. A rim (`CarRim`) reflects by its finish instead (`car::shading::class_finish`,
// DiRT's wheel), the tyre's wall by this.
const WHEEL_LUMA: vec2<f32> = vec2<f32>(0.3, 0.55);
const RUBBER_ALBEDO: f32 = 0.6;
const RUBBER_SPATTER: f32 = 0.8;
// Wet rubber (ours, by the stage's wetness): its albedo of the dry rubber's, and the least of its specular strength.
const WET_RUBBER: vec2<f32> = vec2<f32>(0.72, 0.7);
const RIM_METAL: f32 = 0.55;
// The specular of a wheel's rubber and of its metal as DiRT Rally's wheel maps hold it (the texture's alpha over its
// brightness: the Impreza's, Escort's and 306's, 0.0 to 0.25 on the dark texels, 0.5 to 0.6 on the bright), for a
// rim with no specular map (`car::shading::class_finish`).
const WHEEL_SPECULAR: vec2<f32> = vec2<f32>(0.1, 0.55);
// The tyre's dust band (ours): heights over the ground, metres, where the rubber's dirt falls from all to
// `RUBBER_DIRT_HIGH` of it.
const TYRE_BAND: vec2<f32> = vec2<f32>(0.08, 0.3);
const RUBBER_DIRT_HIGH: f32 = 0.15;
// A lamp's lens (ours, `lens`): its glass's roughness and how much more than a dielectric's reflection it takes, the
// luminance of the texels that are the reflector's chrome, and that chrome's roughness.
const LENS_ROUGHNESS: f32 = 0.02;
const LENS_COAT: f32 = 3.0;
const LENS_LUMA: vec2<f32> = vec2<f32>(0.3, 0.6);
const LENS_BOWL_ROUGHNESS: f32 = 0.15;
const RIM_ROUGHNESS: f32 = 0.3;

// The car paint's clear coat with the day's light (ours): a smooth dielectric (F0 0.04) of `COAT_ROUGHNESS` (GGX's),
// reflecting `paint_mirrored` by Karis's environment BRDF over the paint, which gets what it does not reflect. Its
// sun highlight is a little wider (`COAT_HIGHLIGHT`, Beckmann's m) than the coat, so that it does not flicker on
// curved panels a few pixels across, and it replaces the class's `CookTorranceM` (`sun_highlight`).
const COAT_ROUGHNESS: f32 = 0.07;
const COAT_HIGHLIGHT: f32 = 0.04;
// The coat's wider sheen (the share of a second highlight and its Beckmann m, a lacquer's orange-peel waviness), and the
// paint's base pigment (the saturation and the albedo's scale), at paint only.
// The paint's reflection scale over a dielectric's: the lacquer over a metallic base mirrors more than bare F0 0.04.
const COAT_STRENGTH: f32 = 1.5;
const COAT_SHEEN: vec2<f32> = vec2<f32>(0.6, 0.3);
const PAINT_PIGMENT: vec2<f32> = vec2<f32>(1.25, 1.0);

// Rain on the car's paint (ours, `frame.wind.z`, the wet weather): a water film, `WET_FILM` of it on the whole body, with
// the clear coat at `WET_ROUGHNESS` of its roughness, the base `WET_DARK` darker and `WET_SAT` more saturated, and the
// sky it mirrors at `WET_SKY` of its light (the overcast sky it sees is a dull grey, not the bright fog of the horizon;
// the Fresnel weight still makes it strongest at a grazing view). Beads on the up-facing panels (cells of `WET_BEADS` metres) and streaks down the standing
// ones (`WET_STREAK` across a metre, `WET_RUN` a metre long) tilt the reflection's normal by `WET_TILT`; they are placed
// in the car's model space, so they stay on the body, and fade out with the distance (`WET_FAR`). The lower body is in the shade
// of the body and the ground: `WET_UNDER` of the light at `WET_LOW` metres in model space, rising to all of it at
// `WET_UNDER_TOP`.
const WET_FILM: f32 = 1.0;
const WET_ROUGHNESS: f32 = 0.5;
const WET_SKY: f32 = 0.35;
const WET_UNDER: f32 = 0.7;
const WET_UNDER_TOP: f32 = 0.8;
const WET_DARK: f32 = 0.15;
const WET_SAT: f32 = 0.4;
const WET_BEADS: vec2<f32> = vec2<f32>(0.034, 0.019);
const WET_STREAK: f32 = 55.0;
const WET_RUN: f32 = 0.35;
const WET_TILT: vec2<f32> = vec2<f32>(0.35, 0.3);
const WET_FAR: vec2<f32> = vec2<f32>(6.0, 18.0);
const WET_LOW: f32 = 0.1;
const WET_DROP: f32 = 0.45;

// `world` in the car's model space.
fn car_local(world: vec3<f32>) -> vec3<f32> {
    return (world - frame.car_body[3].xyz) * mat3x3<f32>(frame.car_body[0].xyz, frame.car_body[1].xyz, frame.car_body[2].xyz);
}

// The beads of one layer at `p` (model space, a plane): the tilt of a dome in the cell's jittered spot, none where
// the cell holds no drop.
fn wet_bead(p: vec2<f32>, cell: f32, seed: f32) -> vec2<f32> {
    let q = p / cell;
    let c = floor(q);
    let h = vec3<f32>(hash(vec3<f32>(c, seed)), hash(vec3<f32>(c, seed + 1.7)), hash(vec3<f32>(c, seed + 3.1)));
    let d = (fract(q) - (0.3 + 0.4 * h.xy)) / (0.14 + 0.2 * h.z);
    return d * (1.0 - smoothstep(0.6, 1.0, length(d))) * select(0.0, 1.0, hash(vec3<f32>(c, seed + 5.9)) > 0.3);
}

// The paint's normal `n` (stage space) with the beads and streaks at `world`, and how much the drops tilt it (they
// darken the base by `WET_DROP`).
struct WetPaint {
    normal: vec3<f32>,
    drops: f32,
}

fn wet_paint(n: vec3<f32>, world: vec3<f32>) -> WetPaint {
    let turn = mat3x3<f32>(frame.car_body[0].xyz, frame.car_body[1].xyz, frame.car_body[2].xyz);
    let p = car_local(world);
    let nl = n * turn;
    let up = smoothstep(0.45, 0.85, n.y);
    let near = 1.0 - smoothstep(WET_FAR.x, WET_FAR.y, distance(world, frame.eye.xyz));
    var tilt = vec3<f32>(0.0);
    if (near > 0.0) {
        let beads = wet_bead(p.xz, WET_BEADS.x, 3.0) + 0.7 * wet_bead(p.xz + 0.37, WET_BEADS.y, 11.0);
        tilt = vec3<f32>(beads.x, 0.0, beads.y) * WET_TILT.x * up;
        // Streaks run down the standing panels along the panel's horizontal, in patches.
        let side = smoothstep(0.7, 0.3, abs(nl.y)) * smoothstep(-0.2, 0.0, nl.y + 0.2);
        let across = normalize(vec2<f32>(-nl.z, nl.x) + vec2<f32>(1e-4));
        let u = dot(p.xz, across);
        let y = p.y + 0.4 * u;
        let a = value_noise(vec3<f32>(u * WET_STREAK, y / WET_RUN, 4.0));
        let b = value_noise(vec3<f32>(u * WET_STREAK + 0.5, y / WET_RUN, 4.0));
        let patches = smoothstep(0.35, 0.65, value_noise(vec3<f32>(u * 5.0, y * 0.8, 9.0)));
        tilt = tilt + vec3<f32>(across.x, 0.0, across.y) * (b - a) * 2.0 * WET_TILT.y * side * patches;
    }
    return WetPaint(normalize(n + turn * tilt * near), min(length(tilt) * near, 1.0));
}

// The paint's base `colour` at `world` with the film (darker and more saturated).
fn wet_base(colour: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let grey = luminance(colour);
    let wet = max(mix(vec3<f32>(grey), colour, 1.0 + WET_SAT), vec3<f32>(0.0)) * (1.0 - WET_DARK);
    return wet * mix(WET_UNDER, 1.0, smoothstep(WET_LOW, WET_UNDER_TOP, car_local(world).y));
}

// The car body's own occlusion of the ambient light and the reflections (ours; the car's vertices are posed on the CPU
// each frame, so no computed one): the faces that look down or aside near the ground, from the sills to the arches
// and the underbody, see the road and the body, not the sky. Faces turned up see all of it. In the car's model space:
// `CAR_AO_SIDE` the share a face turned aside takes off at the ground, `CAR_AO_DOWN` the share one turned down, `CAR_AO_LOW`
// the heights (metres) it fades out between.
const CAR_AO_SIDE: f32 = 0.12;
const CAR_AO_DOWN: f32 = 0.85;
const CAR_AO_LOW: vec2<f32> = vec2<f32>(0.08, 0.45);

// Whether the car takes its look (the body's occlusion, the coat's strength and sheen, the pigment, the rims): in the
// views of the car's outside, not in a cockpit's mirrors, which keep the game's car (`frame.night.z`).
fn car_look() -> bool {
    return frame.night.z == 0.0;
}

// `world`'s height over the ground under the car (`frame.occlusion.z`).
fn world_height(world: vec3<f32>) -> f32 {
    return world.y - frame.occlusion.z;
}

fn body_occlusion(n: vec3<f32>, world: vec3<f32>) -> f32 {
    let turn = mat3x3<f32>(frame.car_body[0].xyz, frame.car_body[1].xyz, frame.car_body[2].xyz);
    let p = car_local(world);
    let nl = n * turn;
    let low = 1.0 - smoothstep(CAR_AO_LOW.x, CAR_AO_LOW.y, p.y);
    let aside = 1.0 - smoothstep(0.2, 0.8, nl.y);
    let down = smoothstep(0.1, -0.5, nl.y) * (1.0 - smoothstep(0.5, 1.1, p.y));
    return (1.0 - CAR_AO_SIDE * low * aside) * (1.0 - CAR_AO_DOWN * down);
}

// What the car's paint mirrors: the surroundings cube drawn at the car (`renderer::Reflection`), at the coat's
// roughness by the sky's rule (`sky_reflected`: the level over 7), so the coat mirrors the stage around it; with no
// cube drawn, `reflected`.
fn paint_mirrored(dir: vec3<f32>, roughness: f32) -> vec3<f32> {
    if (car_look() && lit_class() == 1u) {
        return coat_mirrored(dir, roughness);
    }
    return paint_surroundings(dir, roughness * 7.0);
}

// The paint's mirror with the car's look (`paint_mirrored`): the surroundings and `HORIZON_SHARE` of the far field.
fn coat_mirrored(dir: vec3<f32>, roughness: f32) -> vec3<f32> {
    return mix(paint_surroundings(dir, roughness * 7.0), horizon_mirrored(dir), HORIZON_SHARE);
}

// The far field a glossy panel mirrors (ours): the stage's blurred upper band above the horizon and its ground below it, split
// at the reflected direction's horizon over `HORIZON_SOFT` of its height, so that a panel shows the horizon's line bent
// by its curvature, not the stage's blurred skyline (the hills and trees stand in the probes' cube). `HORIZON_SHARE`
// of the coat's mirror is this.
const HORIZON_SHARE: f32 = 0.5;
// The blur (cube level) of the far field's sky and ground: the stage the probe sees there, a forest's trees or the open sky.
const HORIZON_BLUR: f32 = 4.0;
const HORIZON_SOFT: vec2<f32> = vec2<f32>(-0.3, 0.0);

fn horizon_mirrored(dir: vec3<f32>) -> vec3<f32> {
    let up = normalize(vec3<f32>(dir.x, max(dir.y, 0.03), dir.z));
    let down = normalize(vec3<f32>(dir.x, -0.7, dir.z));
    return mix(paint_surroundings(down, 5.0), paint_surroundings(up, HORIZON_BLUR), smoothstep(HORIZON_SOFT.x, HORIZON_SOFT.y, dir.y));
}

fn paint_surroundings(dir: vec3<f32>, level: f32) -> vec3<f32> {
    if (frame.reflection.w == 0.0) {
        return reflected(dir, level);
    }
    // At `Detail::Ultra` the cube is finer: the coat's level is one of its own, a mip level sharper.
    return to_display(textureSampleLevel(surroundings_cube, reflection_sampler, dir, level).rgb);
}

// Whether the draw is the car's paint or glass with a clear coat (a class that reflects, `shade`).
fn coated() -> bool {
    return (lit_class() == 1u || lit_class() == 2u) && mode.fresnel.y * mode.fresnel.z > 0.0;
}

// The renderer's car lighting (the game's needs constants with unproven sources, `notes/formats.md` "Shaders and vertex layouts"): ambient Ka, with a
// little more from above than below, plus Kd by the sun's angle, and a Cook-Torrance-shaped highlight
// (`CookTorranceKs`, `CookTorranceM`) in the sun's colour. `LIGHT_SCALE` maps the settings' 0.5 colours and 1.7 to 1.9
// scales to about 1 in full sun.
const LIGHT_SCALE: f32 = 0.5;
// The car paint's reflection (renderer addition): its share of the game's
// Fresnel weight (whose FresnelMin of about 0.3 makes the paint a mirror head on), and the reflection cube's mip level,
// so it reads as a clear coat rather than chrome.
const PAINT_GLOSS: vec2<f32> = vec2<f32>(0.75, 1.0);

fn lit(colour: vec3<f32>, n: vec3<f32>, view: vec3<f32>, sunlit: f32, ambient: vec3<f32>, world: vec3<f32>, gloss: f32) -> vec3<f32> {
    let to_sun = -frame.sun.xyz;
    let ndl = max(dot(n, to_sun), 0.0) * sunlit;
    if (day_lit()) {
        // Lambert on the texture's albedo plus the sun's Cook-Torrance highlight, in linear light.
        let e = light_sum(n, sunlit, ambient, world, vec2<f32>(1.0));
        var albedo = min(pow(colour * CAR_ALBEDO, vec3<f32>(2.2)), vec3<f32>(ALBEDO_MOST));
        var highlight = sun_highlight(n, view, to_sun);
        if (lit_class() == 1u && coated() && car_look()) {
            // The clear coat's wider sheen (`COAT_SHEEN`) over the sharp highlight, and the base's pigment deeper.
            highlight += COAT_SHEEN.x * sun_lobe(n, view, to_sun, COAT_SHEEN.y);
            let grey = luminance(albedo);
            albedo = max(mix(vec3<f32>(grey), albedo, PAINT_PIGMENT.x), vec3<f32>(0.0)) * PAINT_PIGMENT.y;
        }
        highlight = highlight * gloss;
        var linear = albedo * e + highlight * frame.day_sun.rgb * ndl;
        // The stage's lamps light the car and the characters too (`street_sum`, in lux as the stage takes them).
        if (street_on()) {
            linear += albedo * lamp_lux(street_sum(world, n, false)) * frame.day_sun.w / SKY_PI;
        }
        // The car's lamps' bounce off the ground (`lamp_ground`), as much of it as the body lets reach the face.
        linear += albedo * lamp_lux(lamp_ground(world, n, false, 1.0)) * body_visible * frame.day_sun.w / SKY_PI;
        return pow(linear, vec3<f32>(1.0 / 2.2));
    }
    let h = normalize(to_sun + view);
    let nh = max(dot(n, h), 1e-3);
    let m2 = max(mode.light.w * mode.light.w, 1e-3);
    let highlight = gloss * mode.light.z * exp((1.0 - 1.0 / (nh * nh)) / m2) * step(0.0, ndl) * min(ndl * 4.0, 1.0);
    var shaded = LIGHT_SCALE * (colour * light(n, sunlit, ambient, world) + 4.0 * highlight * frame.diffuse.rgb);
    if (street_on()) {
        shaded += LIGHT_SCALE * colour * NIGHT_ALBEDO * lamp_knee(street_sum(world, n, false));
    }
    return shaded;
}

// The texture's colour's scale to the albedo the day's light takes (ours).
const CAR_ALBEDO: f32 = 1.0;
// The highest albedo (fresh snow's; white paint is about 0.8).
const ALBEDO_MOST: f32 = 0.9;
// The highlight's roughness (Beckmann's m) where the game's class has none (`CookTorranceKs` 0), and its least.
const MATTE: f32 = 0.6;
const LEAST_ROUGHNESS: f32 = 0.1;

// Whether the lit draws take the day's light (`own_light`'s): with it, outside the car (the in-car view's interior keeps
// the game's light, or the cabin's own).
fn day_lit() -> bool {
    return day_on() && !in_car();
}

// The sun's specular reflection off a dielectric (F0 0.04) of the class's roughness (`CookTorranceM`, the clear coat's
// `COAT_HIGHLIGHT` where it has one), Beckmann's distribution with the V-cavity shadowing and Schlick's Fresnel, times
// pi (the day's sun is its illuminance over pi).
fn sun_highlight(n: vec3<f32>, view: vec3<f32>, to_sun: vec3<f32>) -> f32 {
    var m = select(MATTE, max(mode.light.w, LEAST_ROUGHNESS), mode.light.z > 0.0);
    if (coated()) {
        m = COAT_HIGHLIGHT;
    }
    return sun_lobe(n, view, to_sun, m);
}

// One of the sun's highlights, of Beckmann roughness `m`.
fn sun_lobe(n: vec3<f32>, view: vec3<f32>, to_sun: vec3<f32>, m: f32) -> f32 {
    let h = normalize(to_sun + view);
    let nh = max(dot(n, h), 1e-3);
    let nv = max(dot(n, view), 1e-3);
    let nl = max(dot(n, to_sun), 1e-3);
    let vh = max(dot(view, h), 1e-3);
    let m2 = m * m;
    let nh2 = nh * nh;
    let d = exp((nh2 - 1.0) / (m2 * nh2)) / (SKY_PI * m2 * nh2 * nh2);
    let g = min(1.0, 2.0 * nh * min(nv, nl) / vh);
    let f = 0.04 + 0.96 * pow(1.0 - vh, 5.0);
    return SKY_PI * d * g * f / (4.0 * nv * nl);
}

// The ambient and sun light of `lit` at `world`, without the highlight, in display level.
fn light(n: vec3<f32>, sunlit: f32, ambient: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    if (day_lit()) {
        return pow(light_sum(n, sunlit, ambient, world, vec2<f32>(1.0)), vec3<f32>(1.0 / 2.2)) * CAR_ALBEDO / LIGHT_SCALE;
    }
    return light_sum(n, sunlit, ambient, world, mode.light.xy);
}

// The stage face's normal the sun lights (`own_light`): the ground's relief (`relief`), else none (zero).
var<private> sun_normal: vec3<f32> = vec3<f32>(0.0);

// How much of the ambient and bounce light the car's body lets reach the face being shaded (`body_occlusion`), 1 for
// everything else.
var<private> body_visible: f32 = 1.0;

// The ambient and sun light at `world` scaled by `k` (the game's Ka and Kd): the game's, or with the day's light
// (`day_lit`) linear irradiance as the stage's (`own_light`).
fn light_sum(n: vec3<f32>, sunlit: f32, ambient: vec3<f32>, world: vec3<f32>, k: vec2<f32>) -> vec3<f32> {
    let ndl = max(dot(n, -frame.sun.xyz), 0.0) * sunlit;
    let day = day_lit();
    let sky = select(frame.ambient.rgb, frame.day_sky.rgb, day);
    let sun = select(frame.diffuse.rgb, frame.day_sun.rgb, day);
    var hemisphere = vec3<f32>(0.8 + 0.2 * n.y);
    // Outside the car (the in-car view's interior keeps the game's light, or the cabin's own).
    if (!in_car()) {
        hemisphere = sky_ambient(n);
    }
    // With the ground's maps (`bounce.rs`) the sky above the horizon and the ground below it apart: the ground's light
    // where the face looks, by its sun and sky.
    var bounce = vec3<f32>(0.0);
    if (!in_car() && frame.ground_grid.z != 0.0) {
        hemisphere = open_sky_light(n, n);
        let ground_sky = open_sky_light(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 1.0, 0.0));
        let g = ground_bounce(world, n);
        bounce = BOUNCE * (k.y * sun * g.sun + k.x * sky * ground_sky * g.sky);
    }
    // `surroundings` measures the ambient as a ratio of display colours: the day's linear light takes it as linear.
    // Taken as it was, a forest's sky share of 0.1 lit the car with 0.35 of the open sky, three times the road's.
    let around = select(ambient, pow(ambient, vec3<f32>(2.2)), day);
    return k.x * sky * hemisphere * around * body_visible + k.y * sun * ndl + bounce * body_visible;
}

// The light of the sky above the horizon alone on a face turned `n`, relative to an up-facing one's, in the colour
// of the sky along `toward` (the sky the face sees), as `sky_ambient` makes it from `open_sky_irradiance` (up-facing
// the same), without its floor, which stood for the ground below.
fn open_sky_light(n: vec3<f32>, toward: vec3<f32>) -> vec3<f32> {
    let mean = max(sky_tables.sh[0].rgb, vec3<f32>(1e-6));
    let e = open_sky_irradiance(toward) / mean * luminance(mean);
    let grey = luminance(e);
    let tinted = mix(vec3<f32>(grey), e, IBL_TINT) / max(grey, 1e-4);
    let level = luminance(open_sky_irradiance(n) / mean * luminance(mean));
    return tinted * min(level, IBL_RANGE.y);
}

// The ground's light (`ground_at`) a face at `world` turned `n` gets, per unit of the sun's and of the sky's on the
// ground: the ground it looks toward, 1.5 and 4 metres out, by how much of it the face sees (an open plane below:
// all facing down, half facing sideways). Near the car the ground there loses its sun to the car's shadow and its sky
// to the car over it (`car_contact`), taken at the car's lowest height.
struct GroundLight {
    sun: vec3<f32>,
    sky: vec3<f32>,
}

fn ground_bounce(world: vec3<f32>, n: vec3<f32>) -> GroundLight {
    var light = GroundLight(vec3<f32>(0.0), vec3<f32>(0.0));
    let seen = 0.25 * (1.0 - n.y);
    for (var k = 0u; k < 2u; k++) {
        let xz = world.xz + n.xz * select(1.5, 4.0, k == 1u);
        var g = ground_at(xz);
        if (frame.occlusion.w != 0.0) {
            let under = car_ground_at(xz);
            g.sun *= 1.0 - under.x;
            g.sky *= 1.0 - under.y;
        }
        light.sun += g.sun * seen;
        light.sky += g.sky * seen;
    }
    return light;
}

// The side of the square about the car that `car_ground` holds, metres (`renderer::car_ground::SPAN`).
const CAR_GROUND_SPAN: f32 = 16.0;

// The car's shadow and contact at `xz` on the ground under it: `car_shadow` and `car_contact` there, from the map
// drawn once a frame (`fs_car_ground`) within its square, worked out past it (where both mostly leave at once). The
// bounce takes them twice a pixel of the car, and both filters ran there in full: the ground beside the car is
// their penumbra.
fn car_ground_at(xz: vec2<f32>) -> vec2<f32> {
    let uv = (xz - frame.car_body[3].xz) / CAR_GROUND_SPAN + 0.5;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        let q = vec3<f32>(xz.x, frame.occlusion.z, xz.y);
        return vec2<f32>(car_shadow(q), car_contact(q));
    }
    return textureSampleLevel(car_ground, reflection_sampler, uv, 0.0).xy;
}

struct CarGroundOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_car_ground(@builtin(vertex_index) i: u32) -> CarGroundOut {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return CarGroundOut(vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0), uv);
}

// `car_ground`'s texels (`renderer::car_ground`).
@fragment
fn fs_car_ground(v: CarGroundOut) -> @location(0) vec4<f32> {
    let xz = frame.car_body[3].xz + (v.uv - 0.5) * CAR_GROUND_SPAN;
    let q = vec3<f32>(xz.x, frame.occlusion.z, xz.y);
    return vec4<f32>(car_shadow(q), car_contact(q), 0.0, 1.0);
}

// The tiles' side, metres (`sky_occlusion::TILE`), and the range of the ground maps' shares (`RANGE` in `bounce.wgsl`).
const GROUND_TILE: f32 = 1000.0;
const GROUND_RANGE: f32 = 2.0;

// The ground's light seen from above at `xz` (`bounce.rs`): its linear albedo times its share of the sun and of the
// sky, 0 off the maps.
fn ground_at(xz: vec2<f32>) -> GroundLight {
    let grid = frame.ground_grid;
    let at = (xz - grid.xy) / GROUND_TILE;
    let cell = floor(at);
    if (any(cell < vec2<f32>(0.0)) || cell.x >= grid.z || cell.y >= grid.w) {
        return GroundLight(vec3<f32>(0.0), vec3<f32>(0.0));
    }
    let pair = ground_tiles[u32(cell.y * grid.z + cell.x)];
    if (pair < 0) {
        return GroundLight(vec3<f32>(0.0), vec3<f32>(0.0));
    }
    let uv = at - cell;
    let sun = textureSampleLevel(ground_light, reflection_sampler, uv, pair * 2, 0.0);
    let sky = textureSampleLevel(ground_light, reflection_sampler, uv, pair * 2 + 1, 0.0);
    return GroundLight(sun.rgb * sun.a * GROUND_RANGE, sky.rgb * sky.a * GROUND_RANGE);
}

// The car's light from its surroundings (renderer choice): the reflection cube blurred to 4 texels a face (mip 5)
// around the normal, relative to the open sky there, scales the ambient (`rgb`, a ratio of display colours, linear by
// day in `light_sum`; `AMBIENT_TINT` of it by colour, so the ground and trees tint it); the cube toward the sun blurred to 16 texels a face (mip 3), relative to the sky
// there, gives how much of the sun reaches the car past trees and hills (`a`; the blur spreads the sun's disc, so an
// open sky measures about 0.4 and a forest about 0.1), at least `SUN_LEAST` (light through the leaves). All 1 before
// the cube is drawn.
const AMBIENT_TINT: f32 = 0.5;
// The interior's ambient in the in-car view (ours): the game's car constants are not traced (`notes/formats.md` "Shaders and vertex layouts"), and at 1
// the dash is about a third as bright as in a 1.02 capture.
const INTERIOR_AMBIENT: f32 = 2.5;
const SUN_SEEN: vec2<f32> = vec2<f32>(0.1, 0.35);
const SUN_LEAST: f32 = 0.35;

fn surroundings(n: vec3<f32>, at: vec3<f32>) -> vec4<f32> {
    if (frame.reflection.x == 0.0) {
        return vec4<f32>(1.0);
    }
    // With the ground's maps the ground below is their light (`ground_bounce`): the cube is then taken against the open
    // sky where the face sees the sky, halfway between its normal and up.
    var look = n;
    if (frame.ground_grid.z != 0.0) {
        let half = n + vec3<f32>(0.0, 1.0, 0.0);
        look = select(vec3<f32>(0.0, 1.0, 0.0), normalize(half), dot(half, half) > 1e-4);
    }
    let cells = probe_cells(at);
    let around = to_display(surrounding_in(look, 5.0, cells));
    // With the physically based sky, the open sky as blurred as the cube's level (`sky_reflected`). The measure is a
    // ratio of display colours (its tint share and its clamp were fitted on them), so the cube's linear light goes
    // through `to_display`.
    let open = to_display(sky_reflected(look, 1.0));
    let ambient = mix(vec3<f32>(dot(around, LUMA_601) / max(dot(open, LUMA_601), 1e-3)), around / max(open, vec3<f32>(1e-3)), AMBIENT_TINT);
    let to_sun = -frame.sun.xyz;
    let toward = to_display(surrounding_in(to_sun, 3.0, cells));
    let seen = dot(toward, LUMA_601) / max(dot(to_display(sky_reflected(to_sun, 0.6)), LUMA_601), 1e-3);
    return vec4<f32>(clamp(ambient, vec3<f32>(0.3), vec3<f32>(1.2)), mix(SUN_LEAST, 1.0, smoothstep(SUN_SEEN.x, SUN_SEEN.y, seen)));
}

// The probe of grid cell `cell` for a point at `height`: the cell's nearest pass, unless another is closer in
// height by more than `probes.grid.w` (where the route runs over or beside itself at another level).
fn cell_probe(cell: i32, height: f32) -> i32 {
    let base = probes.counts.z + u32(cell) * probes.counts.w;
    var best = probes.data[base];
    var off = max(abs(bitcast<f32>(probes.data[best]) - height) - probes.grid.w, 0.0);
    for (var k = 1u; k < probes.counts.w; k++) {
        let probe = probes.data[base + k];
        let other = max(abs(bitcast<f32>(probes.data[probe]) - height) - probes.grid.w, 0.0);
        if (other < off) {
            best = probe;
            off = other;
        }
    }
    return i32(best);
}

// The stage around `at` along `dir`, blurred to the surroundings cube's `level`, through the tone curve: once the
// probes are baked (`frame.reflection.z`), bilinear between the grid's four surrounding cell centres, each naming
// the probe of `at`'s level (`cell_probe`; the probes' first level is the cube's second); else the surroundings cube.
// Shared cell centres keep the blend continuous even where the driveline folds back or meets its start.
fn surrounding(dir: vec3<f32>, level: f32, at: vec3<f32>) -> vec3<f32> {
    return surrounding_in(dir, level, probe_cells(at));
}

// The four probes `surrounding` blends at a point and their weights, looked up once for its calls at one point (the
// lookups are loops, which the shader compiler does not merge). Unused before the probes are baked.
struct ProbeCells {
    probes: vec4<i32>,
    blend: vec2<f32>,
}

fn probe_cells(at: vec3<f32>) -> ProbeCells {
    if (frame.reflection.z == 0.0) {
        return ProbeCells(vec4<i32>(0), vec2<f32>(0.0));
    }
    let size = vec2<i32>(probes.counts.xy);
    let grid_at = clamp((at.xz - probes.grid.xy) / probes.grid.z - 0.5, vec2<f32>(0.0), vec2<f32>(size - 1));
    let low = vec2<i32>(floor(grid_at));
    let high = min(low + 1, size - 1);
    let blend = fract(grid_at);
    let found = vec4<i32>(
        cell_probe(low.y * size.x + low.x, at.y),
        cell_probe(low.y * size.x + high.x, at.y),
        cell_probe(high.y * size.x + low.x, at.y),
        cell_probe(high.y * size.x + high.x, at.y),
    );
    return ProbeCells(found, blend);
}

// `probe_cells` at the car (`frame.car_body`'s origin), for the reflections and the cabin's light: taken once a frame
// (`frame.car_probes`), not per pixel.
fn car_cells() -> ProbeCells {
    if (frame.reflection.z == 0.0) {
        return ProbeCells(vec4<i32>(0), vec2<f32>(0.0));
    }
    return ProbeCells(frame.car_probes, frame.car_blend.xy);
}

// `surrounding` with the probes `cells` of its point (`probe_cells`).
fn surrounding_in(dir: vec3<f32>, level: f32, cells: ProbeCells) -> vec3<f32> {
    if (frame.reflection.z == 0.0) {
        return textureSampleLevel(surroundings_cube, reflection_sampler, dir, level + CUBE_SHIFT).rgb;
    }
    let lod = max(level + CUBE_SHIFT - 1.0, 0.0);
    let a = textureSampleLevel(probe_cubes, reflection_sampler, dir, cells.probes.x, lod).rgb;
    let b = textureSampleLevel(probe_cubes, reflection_sampler, dir, cells.probes.y, lod).rgb;
    let c = textureSampleLevel(probe_cubes, reflection_sampler, dir, cells.probes.z, lod).rgb;
    let d = textureSampleLevel(probe_cubes, reflection_sampler, dir, cells.probes.w, lod).rgb;
    return mix(mix(a, b, cells.blend.x), mix(c, d, cells.blend.x), cells.blend.y);
}

// The roads' specular reflection with the day's light (`own_light`, ours): a dielectric (F0 0.04) of the road's
// roughness, the sun's highlight (GGX, Smith's height-correlated visibility, Schlick's Fresnel) past its
// shadows and the sky's reflection (the sky's cube at that roughness, Karis's analytic environment BRDF), as much as
// the point sees the sky (Lagarde's specular occlusion); the diffuse light keeps what is not reflected. Only the roads
// (the draws with a specular map): `ROAD_ROUGHNESS`, smoother where the map is bright (polished stones) and when
// damp. The rest of the ground, rock and grass (roughness about 0.95) reflect a few percent, close to diffuse, and
// cost 0.5 ms a frame for it; the cut-out draws' normals are the crown's or the ground's, not the leaves'.
const ROAD_ROUGHNESS: f32 = 0.75;
const ROAD_POLISH: f32 = 0.15;
const DAMP_ROUGHNESS: f32 = 0.15;

// How much of its surroundings a dielectric (F0 0.04) of `roughness` reflects at `nv`: Karis's fit of the split-sum
// environment BRDF, at most 1.
fn environment_reflectance(nv: f32, roughness: f32) -> f32 {
    let r = roughness * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return min(0.04 * ab.x + ab.y, 1.0);
}

// Lagarde's specular occlusion (Moving Frostbite to PBR, 2014): how much of the reflection an ambient visibility `ao`
// leaves at facing `nv` and `roughness`; 1 for an open point, a sharp lobe cut harder than a rough one.
fn specular_occlusion(ao: f32, nv: f32, roughness: f32) -> f32 {
    return clamp(pow(nv + ao, exp2(-16.0 * roughness - 1.0)) - 1.0 + ao, 0.0, 1.0);
}

// A BTB normal map's normal (`stage::Surface::normal`): red and green are x and y, z is rebuilt and the slope scaled,
// as the `Bump` effects read it, in the frame of the map's uv on screen (Schuler 2013, as `crack_normal`), so the meshes need no
// tangents: x along u, y along v, the uv's own handedness whatever the mesh's.
// The map is read and the slopes taken before any branch: both need uniform control flow.
fn bumped(v: VertexOut) -> vec3<f32> {
    let uv = select(v.uv0, v.uv1, mode.bump.x > 1.5) * mode.bump.zw;
    let xy = textureSample(normal_texture, texture_sampler, uv).rg * 2.0 - 1.0;
    let dp1 = dpdx(v.world);
    let dp2 = dpdy(v.world);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    if (dot(v.normal, v.normal) < 1e-8) {
        return v.normal;
    }
    let n = normalize(v.normal);
    let side2 = cross(dp2, n);
    let side1 = cross(n, dp1);
    let t = side2 * duv1.x + side1 * duv2.x;
    let b = side2 * duv1.y + side1 * duv2.y;
    let scale = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
    let z = sqrt(max(1.0 - dot(xy, xy), 0.0));
    let bent = (t * xy.x + b * xy.y) * scale * mode.bump.y + n * z;
    return select(n, normalize(bent), dot(bent, bent) > 1e-8);
}

// A BTB `Specular` effect's highlight (`stage::Highlight`): `map * colour * pow(max(0, N.H), power)`, `H` between the
// eye and the sun, in the sun's light past the shadows, on the side the sun lights, added in linear light.
fn with_highlight(colour: vec3<f32>, v: VertexOut, front: bool, sun_seen: f32) -> vec3<f32> {
    let map = textureSample(specular_texture, texture_sampler, v.specular.xy).rgb;
    if (dot(v.normal, v.normal) < 1e-8 || sun_seen <= 0.0) {
        return colour;
    }
    let n = normalize(v.normal) * select(-1.0, 1.0, front);
    let to_sun = -frame.sun.xyz;
    let nl = dot(n, to_sun);
    let h = normalize(to_sun + normalize(frame.eye.xyz - v.world));
    let shine = map * mode.highlight.rgb * pow(max(dot(n, h), 0.0), mode.highlight.w) * smoothstep(0.0, 0.1, nl);
    return colour + frame.day_sun.rgb * shine * sun_seen;
}

fn with_specular(colour: vec3<f32>, v: VertexOut, front: bool, sun_seen: f32, grain: vec4<f32>) -> vec3<f32> {
    // The maps' texels run about 0 to 0.25.
    let map = dot(textureSample(specular_texture, texture_sampler, v.specular.xy).rgb, vec3<f32>(0.333));
    if (dot(v.normal, v.normal) < 1e-8) {
        return colour;
    }
    let polish = clamp(map * 4.0 * v.specular.z, 0.0, 1.0);
    let roughness = ROAD_ROUGHNESS - ROAD_POLISH * polish - DAMP_ROUGHNESS * min(frame.wetness.x * 2.0, 1.0);
    return road_reflection(colour, v, normalize(v.normal) * select(-1.0, 1.0, front), roughness, sun_seen, grain);
}

// A BTB road's dry sheen (`stage::Sheen`, `ReRbrSheen`): the same road reflection at the material's roughness, on the
// bumped normal `v.normal` (`bumped`), damp as the retail roads are; the caller takes its strength of it.
fn with_sheen(colour: vec3<f32>, v: VertexOut, front: bool, sun_seen: f32, grain: vec4<f32>) -> vec3<f32> {
    if (dot(v.normal, v.normal) < 1e-8) {
        return colour;
    }
    let roughness = mode.sheen.x - DAMP_ROUGHNESS * min(frame.wetness.x * 2.0, 1.0);
    return road_reflection(colour, v, normalize(v.normal) * select(-1.0, 1.0, front), roughness, sun_seen, grain);
}

// How much smoother a stone's top is than the road's mean, and its gap rougher, per unit of height from the middle
// (`road_reflection`).
const ROAD_GRAIN: f32 = 0.5;
// The roughness a road's grain reaches at most and at least.
const ROAD_GRAIN_RANGE: vec2<f32> = vec2<f32>(0.2, 1.0);

// A road's reflection (retail `with_specular` and BTB `with_sheen` alike): a rough dielectric at `roughness`, facing `n`,
// over the near road's relief (`grain`, `Relief::water`: xy its slope by its share, z its height, w its share): the
// stones' slopes tilt the reflection and their tops, polished by the tyres, are smoother than the binder in the gaps,
// so the glare toward a low sun breaks up into the aggregate instead of an even sheet. Without the relief (past it, or
// switched off) `grain` is `RELIEF_DRY` and the road reflects at its mean.
fn road_reflection(colour: vec3<f32>, v: VertexOut, n: vec3<f32>, roughness: f32, sun_seen: f32, grain: vec4<f32>) -> vec3<f32> {
    let bent = normalize(n - vec3<f32>(grain.x, 0.0, grain.y));
    let rough = clamp(roughness - ROAD_GRAIN * grain.w * (grain.z - 0.5), ROAD_GRAIN_RANGE.x, ROAD_GRAIN_RANGE.y);
    return rough_dielectric(colour, v, bent, select(roughness, rough, grain.w > 0.0), sun_seen);
}

// The body of both: the sky's reflection and the sun's GGX highlight of a dielectric of `roughness`, facing `n`.
fn rough_dielectric(colour: vec3<f32>, v: VertexOut, n: vec3<f32>, roughness: f32, sun_seen: f32) -> vec3<f32> {
    let view = normalize(frame.eye.xyz - v.world);
    let nv = max(dot(n, view), 1e-3);
    let reflectance = environment_reflectance(nv, roughness);
    var seen = 1.0 - v.sky.z;
    if (SUN_MASK) {
        seen = combine_ao(seen, contact_at(pixel, v.world));
    }
    let occlusion = specular_occlusion(seen, nv, roughness);
    let sky = sky_reflected(reflect(-view, n), roughness) * occlusion;
    return colour * (1.0 - reflectance) + sky * reflectance + ggx_sun(n, view, roughness, sun_seen);
}

// The sun's highlight (linear light) on a dielectric (F0 0.04) of `roughness` facing `n`, seen along `view` (toward
// the eye): GGX, Smith's height-correlated visibility, Schlick's Fresnel, `sun_seen` of it past the shadows.
fn ggx_sun(n: vec3<f32>, view: vec3<f32>, roughness: f32, sun_seen: f32) -> vec3<f32> {
    let to_sun = -frame.sun.xyz;
    let nl = dot(n, to_sun);
    if (nl <= 0.0 || sun_seen <= 0.0) {
        return vec3<f32>(0.0);
    }
    let nv = max(dot(n, view), 1e-3);
    let h = normalize(to_sun + view);
    let nh = max(dot(n, h), 0.0);
    let a2 = pow(roughness, 4.0);
    let d = a2 / (SKY_PI * pow(nh * nh * (a2 - 1.0) + 1.0, 2.0));
    let a = roughness * roughness;
    let vis = 0.5 / (nl * (nv * (1.0 - a) + a) + nv * (nl * (1.0 - a) + a));
    let f = 0.04 + 0.96 * pow(1.0 - max(dot(view, h), 0.0), 5.0);
    return frame.day_sun.rgb * SKY_PI * d * vis * f * nl * sun_seen;
}

// The stage's specular highlight (slots 6 and 8, `notes/formats.md` "Shaders and vertex layouts"): `4 * sat(t2.rgb * S * strength)` with the specular
// map `t2`, the vertex's strength, and the game's highlight `S = scale * 2^(sharpness * (1 - 1 / (n.h)^2)) / (n.h)^4`
// from the stored normal and the half vector between the sun and the eye. The game's `sharpness` and `scale` (`c90`)
// have no traced source: `SHINE_SHARPNESS` and `SHINE_SCALE` are ours. So is `WEATHER_SHINE`, how much the highlight
// is scaled when dry, damp and wet (the game's specular maps are the same in every weather; with `Enhance::wet` the
// water film, `wet_plus`, smooths the glitter out and does the shining).
const SHINE_SHARPNESS: f32 = 8.0;
const SHINE_SCALE: f32 = 0.5;
const WEATHER_SHINE: vec3<f32> = vec3<f32>(1.125, 1.5, 0.3);

// The direct light square on with the sun 37.5 degrees up, renderer units (`skylight::NOON_SUN`).
const NOON_DIRECT: f32 = 2.532;

fn road_shine(v: VertexOut) -> vec3<f32> {
    let map = textureSample(specular_texture, texture_sampler, v.specular.xy).rgb;
    if (dot(v.normal, v.normal) < 1e-8) {
        return vec3<f32>(0.0);
    }
    let n = normalize(v.normal);
    let h = normalize(normalize(frame.eye.xyz - v.world) - frame.sun.xyz);
    let nh = max(dot(n, h), 0.05);
    let nh2 = nh * nh;
    let weather = select(select(WEATHER_SHINE.x, WEATHER_SHINE.y, frame.wetness.x >= 0.5), WEATHER_SHINE.z, frame.wetness.x >= 1.0);
    let s = SHINE_SCALE * exp2(SHINE_SHARPNESS * (1.0 - 1.0 / nh2)) / (nh2 * nh2) * weather;
    return 4.0 * clamp(map * s * v.specular.z, vec3<f32>(0.0), vec3<f32>(1.0));
}

const BANKS: f32 = 0.7;
const BANK: vec3<f32> = vec3<f32>(0.22, 0.22, 0.17);

// The banks give way to sky above the horizon. The wet road uses this until the probes are drawn.
fn mirrored_light(mirrored: vec3<f32>, daylight: vec3<f32>, banks: f32) -> vec3<f32> {
    return mix(BANK * daylight, to_display(sky(mirrored, 1.0)), smoothstep(0.0, banks, mirrored.y));
}

// The sun's glint on water along `mirrored`, in clear weather: a small bright core (a calm surface mirrors the disc)
// and a soft halo.
fn glint(mirrored: vec3<f32>) -> vec3<f32> {
    let light = sunlight();
    let toward = max(dot(mirrored, -frame.sun.xyz), 0.0);
    let shine = frame.sun.w * (1.0 - frame.night.x) * (2.5 * pow(toward, 12000.0) + 0.15 * pow(toward, 600.0)) * light / max(max(light.r, light.g), light.b);
    return shine * (1.0 - cloud_shadow(frame.eye.xyz));
}

// A wet road (renderer addition, `Enhance::wet`, `wet_plus` in `water.wgsl`): a film of water (thinner when damp)
// over the ground whose collision surface takes it (`VertexOut::wet`, `puddles::mark_roads`), reflecting the stage
// around the car (its reflection cube; the sky like the water surface, `mirrored_light`, before the cube is drawn) and
// the sun's glint, over the darkened road. Patches of about 3 m (`PUDDLES`) hold more water.
const PUDDLES: f32 = 3.0;

// Water's Fresnel (F0 0.02) for normal `n` seen along `view` (toward the eye).
fn water_fresnel(n: vec3<f32>, view: vec3<f32>) -> f32 {
    return 0.02 + 0.98 * pow(1.0 - clamp(dot(n, view), 0.0, 1.0), 5.0);
}

// How much a wet road reflects (stylised, well above water's Fresnel, so wet roads read as in games and photos of
// rain): `WET_REFLECT` at a steep view between the patches and in them, rising toward `WET_MOST` at a grazing view, so
// the road's texture still shows. Wet asphalt is also darker and deeper in colour (`WET_DARKEN`, `WET_SATURATION`):
// water fills its pores.
const WET_REFLECT: vec2<f32> = vec2<f32>(0.06, 0.35);
const WET_MOST: f32 = 0.75;
const WET_DARKEN: f32 = 0.7;
const WET_SATURATION: f32 = 1.2;

// Where water stands (0 to 1), by stage position so it does not follow the texture's stones: a thin film everywhere
// (`FILM`) and smooth patches of standing water from about 0.7 to 3 m across (`PUDDLES` and a finer octave), times the
// road's share (`VertexOut::wet`), which fades it out toward the road's borders (`puddled` in `water.wgsl`).
const FILM: f32 = 0.35;

// How much water stands where the film is `wet`: none on the thin film, all in its patches.
fn standing(wet: f32) -> f32 {
    return smoothstep(0.6, 1.0, wet);
}

const GROUND_SOAK: f32 = 0.6;

// `colour` darkened and saturated as wet ground is, by `amount` of the road's (`WET_DARKEN`, `WET_SATURATION`).
fn soak(colour: vec3<f32>, amount: f32) -> vec3<f32> {
    let grey = dot(colour, LUMA_601);
    let saturated = max(mix(vec3<f32>(grey), colour, mix(1.0, WET_SATURATION, amount)), vec3<f32>(0.0));
    return saturated * display_gain(mix(1.0, WET_DARKEN, amount));
}

// Rain landing on standing water (renderer addition; not the game's look): rings spreading from
// where drops land, about `LANDING_RATE` a second in each `LANDING_CELL` square at full rain (fewer in lighter rain),
// tilting the water's normal by `standing` (0 on the thin film, where drops leave no rings; 1 on puddles and water) so
// its reflections shiver. Two offset grids, each ring tested in its cell's neighbours; gone where the distance over
// the view's cosine passes `LANDING_FAR`, as a pixel then spans a ring and they would only flicker.
const LANDING_CELL: f32 = 0.3;
const LANDING_RATE: f32 = 1.2;
const LANDING_REACH: f32 = 0.16;
const LANDING_WIDTH: f32 = 0.02;
const LANDING_TILT: f32 = 0.25;
const LANDING_FAR: f32 = 60.0;

// Three values of the cell `c`: "Hash without Sine" (`hash32`), Copyright (c) 2014 David Hoskins, MIT (as `hash`).
fn landing_hash(c: vec2<f32>) -> vec3<f32> {
    var p3 = fract(c.xyx * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yzz) * p3.zyx);
}

fn rain_rings(n: vec3<f32>, world: vec3<f32>, standing: f32) -> vec3<f32> {
    let rain = frame.wind.z;
    let toward = frame.eye.xyz - world;
    let stretched = length(toward) / max(dot(n, normalize(toward)), 0.05);
    let fade = (1.0 - smoothstep(0.4 * LANDING_FAR, LANDING_FAR, stretched)) * standing;
    if (rain <= 0.0 || fade <= 0.0) {
        return n;
    }
    var tilt = vec2<f32>(0.0);
    for (var layer = 0; layer < 2; layer++) {
        let p = world.xz / LANDING_CELL + vec2<f32>(0.5 * f32(layer));
        let cell = floor(p);
        for (var k = 0; k < 9; k++) {
            let c = cell + vec2<f32>(f32(k % 3 - 1), f32(k / 3 - 1));
            let h = landing_hash(c + vec2<f32>(37.0 * f32(layer)));
            if (h.z > rain) {
                continue;
            }
            let age = fract(frame.wind.x * LANDING_RATE * mix(0.7, 1.3, h.y) + h.x);
            let d = (p - c - h.xy) * LANDING_CELL;
            let r = length(d);
            let x = (r - age * LANDING_REACH) / LANDING_WIDTH;
            if (abs(x) < 1.0) {
                tilt += d / max(r, 1e-4) * sin(x * 3.14159265) * (1.0 - age) * (1.0 - age);
            }
        }
    }
    return normalize(n + vec3<f32>(tilt.x, 0.0, tilt.y) * LANDING_TILT * fade);
}

// Screen-space reflections (renderer choice, `renderer::ScreenReflection`): the water, and the wet roads' film, drawn
// again at half the frame's size over the resolved frame (`Traced`, laid over it by `reflection_composite.wgsl`), with
// `SSR_RAYS` rays a pixel (the setting's `Reflections::rays`) traversed through the frame's depth pyramid out to
// `SSR_REACH` metres (`fs_reflect` in `ssr.wgsl`). A hit's frame colour is blended in by the surface's Fresnel weight,
// fading out toward the screen's edges and with the distance travelled. Rays that leave the screen or hit nothing take
// the car's reflection cube instead (the stage around the car, `renderer::Reflection`), near the eye only
// (`SSR_CUBE_REACH` metres), since the cube is drawn at the car; elsewhere, or with no car, the sky reflection drawn
// with the surface shows.
override SSR_RAYS: i32 = 4;
const SSR_REACH: f32 = 120.0;
const SSR_CUBE_REACH: vec2<f32> = vec2<f32>(20.0, 60.0);
// Glossy reflections: the frame is read from a blurrier level (`renderer::SCENE_MIPS`) the further the ray travels on
// screen, as a cone of `GLOSS` (its width over the distance, in pixels), and its rays spread by `ROUGHNESS`, stretched
// toward and away from the eye by `STRETCH`; (x the wet road's film, y water and puddles). The film reflects almost as
// sharply as water: wet asphalt smears a mirror image a little, and the car must stay recognisable. A hit is trusted less the further behind the frame's surface the ray ends (`thickness`), fading
// instead of cutting off, and a ray that ends further behind than that keeps stepping (it passed behind something in
// front, a trunk or a foliage card, rather than hitting it).
const GLOSS: vec2<f32> = vec2<f32>(0.01, 0.04);
const ROUGHNESS: vec2<f32> = vec2<f32>(0.012, 0.01);
const STRETCH: vec2<f32> = vec2<f32>(12.0, 4.0);
// The film's hits fade out over this share of the screen's edge (a car at the bottom of the frame reflects in the road
// behind it); water and puddles over 0.15.
const FILM_EDGE: f32 = 0.03;

// The frame's depth at `uv`.
fn scene_depth_at(uv: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(scene_depth));
    let pixel = vec2<i32>(clamp(uv * size, vec2<f32>(0.0), size - 1.0));
    return textureLoad(scene_depth, pixel, 0);
}

// The eye's distance to the stage at `uv`, where the frame's depth is `depth`.
fn scene_distance(uv: vec2<f32>, depth: f32) -> f32 {
    let p = frame.inverse_view_projection * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    return distance(p.xyz / p.w, frame.eye.xyz);
}

// Where `p` falls on the screen (uv, and z its depth), w 0 when it is off screen or behind the eye.
fn on_screen(p: vec3<f32>) -> vec4<f32> {
    return on_screen_clip(frame.view_projection * vec4<f32>(p, 1.0));
}

// `on_screen` from the point's clip position.
fn on_screen_clip(clip: vec4<f32>) -> vec4<f32> {
    if (clip.w <= 1e-4) {
        return vec4<f32>(0.0);
    }
    let ndc = clip.xyz / clip.w;
    let inside = f32(all(abs(ndc.xy) <= vec2<f32>(1.0)));
    return vec4<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, ndc.z, inside);
}

// What the half-size trace writes (`renderer::ScreenReflection`): the reflection and its weight, and the surface's
// depth, by which `reflection_composite.wgsl` lays it over the frame.
struct Traced {
    @location(0) colour: vec4<f32>,
    @location(1) depth: f32,
}

// The trace has no depth attachment at half size: a surface behind the frame's by more than `HIDDEN` of its depth (a
// share of the distance) is hidden.
const HIDDEN: f32 = 0.02;

fn hidden(v: VertexOut) -> bool {
    return v.clip.z < scene_depth_at(on_screen(v.world).xy) * (1.0 - HIDDEN);
}

// Ground detail (renderer choice): two octaves of 3D value noise in stage space, at 9 and 33 cm, that brighten or
// darken the ground by up to `DETAIL` near the eye and fade out between `DETAIL_FADE` metres, so the low-resolution
// ground textures do not look smeared at the chase camera's distance. Two more octaves, at 8 and 30 m, brighten or
// darken it by up to `MACRO` at every distance, so the repeats of a ground texture do not look alike.
const DETAIL: f32 = 0.08;
const DETAIL_FADE: vec2<f32> = vec2<f32>(4.0, 30.0);
const MACRO: f32 = 0.22;

// A point's value, 0 to 1: "Hash without Sine" (`hash13`), Copyright (c) 2014 David Hoskins, MIT
// (`notes/references/hash-without-sine/LicenseText.txt`). Multiplies and adds of small values, which every GPU rounds
// alike (a fused multiply-add moves it by under 0.5 %). A sine hash (`fract(sin(x) * 43758.5)`) does not: GPUs reduce
// its large arguments differently, so the ground's patches fell elsewhere on each and a shot differed between machines.
fn hash(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn value_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let x00 = mix(hash(i), hash(i + vec3<f32>(1.0, 0.0, 0.0)), u.x);
    let x10 = mix(hash(i + vec3<f32>(0.0, 1.0, 0.0)), hash(i + vec3<f32>(1.0, 1.0, 0.0)), u.x);
    let x01 = mix(hash(i + vec3<f32>(0.0, 0.0, 1.0)), hash(i + vec3<f32>(1.0, 0.0, 1.0)), u.x);
    let x11 = mix(hash(i + vec3<f32>(0.0, 1.0, 1.0)), hash(i + vec3<f32>(1.0, 1.0, 1.0)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn ground_detail(world: vec3<f32>) -> f32 {
    let near = 1.0 - smoothstep(DETAIL_FADE.x, DETAIL_FADE.y, distance(world, frame.eye.xyz));
    // Beyond the fade the fine octaves count for nothing, so they are not computed.
    var fine = 0.5;
    if (near > 0.0) {
        fine = 0.65 * value_noise(world * 11.0) + 0.35 * value_noise(world * 3.0);
    }
    // The sum of the octaves stays near its middle; stretched so the patches reach `MACRO`.
    let coarse = smoothstep(0.3, 0.7, 0.6 * value_noise(world / 8.0) + 0.4 * value_noise(world / 30.0));
    return (1.0 + DETAIL * near * (2.0 * fine - 1.0)) * (1.0 + MACRO * (2.0 * coarse - 1.0));
}

// Under our grass (`grass.rs`) the ground between the blades is the sward's thatch in their shade: darker and fuller in
// colour (`THATCH`: brightness, saturation) by how much grass grows there. That is the grass's own test (`grass::green`,
// `THATCH_GRASSY` its ranges off the road and on the road mesh, or off it `grass::vegetation` times the ground's prior)
// on the ground's colour as it takes it: the texture's mip
// about 45 texels wide (`THATCH_MIP` levels under its width: the test's 256-texel level blurred over 7) in `THATCH_HUE`
// of the vertex tint; on faces no steeper than it grows on (`THATCH_UP`, about `grass::LEVEL`), at the field's share near
// the eye, and where the field no longer covers the ground the field's look (`FIELD`). Not the band along the driveline
// it keeps to: the near ground past it is thatched too. `face` is the face's normal, any length.
const THATCH: vec2<f32> = vec2<f32>(0.82, 1.1);
const THATCH_GRASSY: array<vec2<f32>, 2> = array<vec2<f32>, 2>(vec2<f32>(0.02, 0.07), vec2<f32>(0.05, 0.11));
const THATCH_MIP: f32 = 5.5;
const THATCH_HUE: f32 = 0.3;
const THATCH_UP: vec2<f32> = vec2<f32>(0.4, 0.5);

fn thatch(colour: vec3<f32>, v: VertexOut, face: vec3<f32>) -> vec3<f32> {
    let road = v.wet.x > 0.0;
    let candidate = select(ground_share(v), 1.0, road);
    if (candidate == 0.0) {
        return colour;
    }
    var ground = thatch_texel(texture0, v.uv0).rgb;
    if (second_draw()) {
        let second = thatch_texel(texture1, v.uv1);
        ground = mix(ground, second.rgb, second.a * v.color.a);
    }
    let c = ground * mix(vec3<f32>(1.0), baked_hue(v.color.rgb), THATCH_HUE);
    let g = c / max(c.r + c.g + c.b, 1e-3);
    let range = THATCH_GRASSY[u32(road)];
    let strict = smoothstep(range.x, range.y, g.g - g.b - 2.0 * max(g.r - g.g - 0.02, 0.0));
    // Straw and olive too where what lies under the ground says grass (`grass::prior`, in the vertices' mark).
    let prior = select(clamp(-v.wet.y - 1.0, 0.0, 1.0), 0.0, road);
    let green = max(strict, prior * vegetation(ground));
    let up = smoothstep(THATCH_UP.x, THATCH_UP.y, abs(face.y) * inverseSqrt(max(dot(face, face), 1e-12)));
    let grey = luminance(colour);
    let thatched = max(mix(vec3<f32>(grey), colour, THATCH.y), vec3<f32>(0.0)) * display_gain(THATCH.x);
    let field = max(mix(vec3<f32>(grey), colour, FIELD.y), vec3<f32>(0.0)) * display_gain(FIELD.x);
    let cover = grass_cover(distance(v.world, frame.eye.xyz));
    return mix(colour, mix(field, thatched, cover), candidate * green * up * frame.grass.x);
}

// Where the field no longer covers the ground (`grass_cover`: in its fade and past its reach), the ground takes the
// field's look instead of the thatch's, so the grass seems to go on (ours): brightness and saturation against the
// ground's. Measured past the near field of six reference shots, blades and thatch against the bare ground: luminance
// 0.91 to 1.09 (median 0.99), saturation 1.04 to 1.13 (median 1.075); the grass test's partial weights dilute the
// saturation here (1.08 left the median at 1.05), so 1.15, from that step.
const FIELD: vec2<f32> = vec2<f32>(1.0, 1.15);

// `grass::vegetation`: how much ground of colour `rgb` looks like vegetation, green or dry: its hue from orange-yellow
// to green (`VEGETATION_HUE`, degrees), some saturation, not dark.
const VEGETATION_HUE: vec2<f32> = vec2<f32>(32.0, 38.0);
const VEGETATION_SATURATION: vec2<f32> = vec2<f32>(0.10, 0.18);
fn vegetation(rgb: vec3<f32>) -> f32 {
    let most = max(rgb.r, max(rgb.g, rgb.b));
    let chroma = most - min(rgb.r, min(rgb.g, rgb.b));
    if (chroma < 1e-3 || rgb.b >= rgb.g) {
        return 0.0;
    }
    let hue = select(60.0 * (2.0 + (rgb.b - rgb.r) / chroma), 60.0 * (rgb.g - rgb.b) / chroma, rgb.r >= rgb.g);
    return smoothstep(VEGETATION_HUE.x, VEGETATION_HUE.y, hue)
        * smoothstep(VEGETATION_SATURATION.x, VEGETATION_SATURATION.y, chroma / most) * smoothstep(0.08, 0.16, most);
}

fn thatch_texel(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(t, texture_sampler, uv, max(log2(f32(textureDimensions(t).x)) - THATCH_MIP, 0.0));
}

// How much of the pixel is the off-road ground: the vertices' mark against the road's share.
fn ground_share(v: VertexOut) -> f32 {
    return clamp(-v.wet.y, 0.0, 1.0) * (1.0 - clamp(v.wet.x * 4.0, 0.0, 1.0));
}

// Backdrop detail (renderer choice): the backdrop's texture is stretched over kilometres, a few metres a texel, so
// next to the stage it reads as a blur. Its own texture, tiled flat in stage space at `BACKDROP_TILES` metres, adds
// the fine structure it lacks: each tiling's brightness over the texture's mean (its last mip) scales the colour by up
// to `BACKDROP_DETAIL`, and the tilings fade out where a pixel spans an eighth of a tile (the mips already blur them).
// The flat tiling stretches down a steep face into streaks, so it fades out there too: none on the photo panoramas
// some stages stand upright round the stage in place of terrain (462 Odry, 138 RSI, 166 Hradek).
const BACKDROP_DETAIL: f32 = 0.6;
const BACKDROP_DETAIL_MAX: f32 = 1.6;
const BACKDROP_TILES: vec2<f32> = vec2<f32>(12.0, 47.0);

fn backdrop_detail(world: vec3<f32>) -> f32 {
    let dx = dpdx(world);
    let dy = dpdy(world);
    let footprint = max(length(dx), length(dy));
    let n = cross(dx, dy);
    let flat = smoothstep(0.35, 0.6, abs(n.y) / max(length(n), 1e-12));
    let mean = max(dot(textureSampleLevel(texture0, texture_sampler, vec2<f32>(0.5), 16.0).rgb, vec3<f32>(0.333)), 1e-3);
    var detail = 0.0;
    for (var i = 0; i < 2; i++) {
        let tile = BACKDROP_TILES[i];
        let shown = 1.0 - smoothstep(0.06 * tile, 0.125 * tile, footprint);
        let texel = textureSample(texture0, texture_sampler, world.xz / tile + vec2<f32>(0.37 * f32(i))).rgb;
        detail += 0.5 * shown * flat * (dot(texel, vec3<f32>(0.333)) / mean - 1.0);
    }
    return clamp(1.0 + BACKDROP_DETAIL * detail, 0.2, BACKDROP_DETAIL_MAX);
}

// How much the sun's cascades and far layer cover `world`: 1 near the eye, fading out over the far layer's outer fifth
// (`sun_splits.w`), 0 when the sun is off.
fn sun_reach(world: vec3<f32>) -> f32 {
    if (frame.sun_shadow.x == 0.0) {
        return 0.0;
    }
    let far = frame.sun_splits.w;
    return 1.0 - smoothstep(0.8 * far, far, distance(world, frame.eye.xyz));
}

// 1 in the sun to 0 in the shadow of the stage, from the cascade that holds `world` (`sun_point`): a 4x4 filter. With
// the main view's mask (`SUN_MASK`) the mask's at the pixel, worked out from the depth (`fs_sun_mask`).
fn sun_lit(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (SUN_MASK) {
        return textureLoad(sun_mask, pixel, 0).r;
    }
    let c = sun_point(world, n);
    if (c.layer < 0) {
        return 1.0;
    }
    if (frame.sun_shadow.z == 0.0) {
        return texel_filter(c.uv, c.layer, c.depth);
    }
    return overcast_filter(c);
}

// The backdrop is the coarse terrain the stage lies on, and the stage rises tens of metres over it at its edge: its
// lookups sit `BACKDROP_LIFT` metres higher along the sun's ray (at most `BACKDROP_REACH` metres along it, under a low
// sun), so that the stage's edge and trees do not shade it, and hills and ridges farther off still do. The sun's maps
// hold the backdrop lower for the stage (`sun::backdrop_drop`).
const BACKDROP_LIFT: f32 = 80.0;
const BACKDROP_REACH: f32 = 400.0;

fn lifted(world: vec3<f32>) -> vec3<f32> {
    if (stage_frame()) {
        return world;
    }
    let along = min(BACKDROP_LIFT / max(-frame.sun.y, 0.01), BACKDROP_REACH);
    return world - frame.sun.xyz * along;
}

// Where `world` falls in the sun's maps: the cascade that holds it (past the last, the far layer), looked up a little
// off the surface along `n` so that it does not shadow itself; layer -1 outside them.
struct SunPoint {
    uv: vec2<f32>,
    layer: i32,
    depth: f32,
}

fn sun_point(world: vec3<f32>, n: vec3<f32>) -> SunPoint {
    return sun_point_in(world, n, sun_cascade(distance(world, frame.eye.xyz)));
}

// The cascade that holds a point `reach` metres from the eye, 3 (the far layer) past the last.
fn sun_cascade(reach: f32) -> i32 {
    var i = select(select(2, 1, reach <= frame.sun_splits.y), 0, reach <= frame.sun_splits.x);
    if (reach > frame.sun_splits.z) {
        i = 3;
    }
    return i;
}

// The last `CASCADE_BLEND` of each cascade's reach fades into the next layer (ours, as the common engines' cascade
// transition), so the texels and the filter do not change at a line about the eye that moves with the car: the next
// layer's share at `reach` metres in cascade `i`, 0 in the far layer.
const CASCADE_BLEND: f32 = 0.2;

fn sun_blend(reach: f32, i: i32) -> f32 {
    if (i >= 3) {
        return 0.0;
    }
    let split = frame.sun_splits[i];
    return smoothstep((1.0 - CASCADE_BLEND) * split, split, reach);
}

fn sun_point_in(world: vec3<f32>, n: vec3<f32>, i: i32) -> SunPoint {
    let p = frame.sun_matrices[i] * vec4<f32>(lifted(world) + n * frame.sun_texels[i] * 1.5, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0) {
        return SunPoint(uv, -1, p.z);
    }
    return SunPoint(uv, i, p.z);
}

// Under an overcast sky (`sun_shadow.z`): taps `sun_shadow.y` apart, a wide soft shadow.
fn overcast_filter(c: SunPoint) -> f32 {
    var lit = 0.0;
    for (var row = 0; row < 4; row++) {
        for (var column = 0; column < 4; column++) {
            let x = f32(column) - 1.5;
            let y = f32(row) - 1.5;
            let at = c.uv + vec2<f32>(x, y) * frame.sun_shadow.y;
            lit += textureSampleCompareLevel(sun_map, shadow_sampler, at, c.layer, c.depth);
        }
    }
    return lit / 16.0;
}

// The stage's shadow on a lit draw seen from outside (the car's body, the characters), 1 in the sun: the sun's cascades
// where they reach and the sun can reach the face (trees and banks cast, so the light dapples over the paint), fading to
// the surroundings cube's sun occlusion `occlusion` (`surroundings`) beyond them, there in the world layer's shadow, and
// under an overcast sky.
fn stage_sun(world: vec3<f32>, n: vec3<f32>, occlusion: f32) -> f32 {
    let near = sun_reach(world);
    if (frame.sun_shadow.z != 0.0 || dot(n, -frame.sun.xyz) <= 0.0) {
        return occlusion;
    }
    let far = world_lit(world, n) * occlusion;
    if (near == 0.0) {
        return far;
    }
    return mix(far, sun_lit(world, n), near);
}

// 1 in the sun to 0 in the shadow of the stage and its backdrop, past the cascades' reach (`sun_reach`): from the
// world layer (`sun::world`, 1 without it), a few metres a texel.
const WORLD_LAYER: i32 = 5;

fn world_lit(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (frame.world_shadow.x == 0.0) {
        return 1.0;
    }
    let p = frame.world_matrix * vec4<f32>(lifted(world) + n * frame.world_shadow.y * 1.5, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0) {
        return 1.0;
    }
    return texel_filter(uv, WORLD_LAYER, p.z);
}

// `sun_lit`'s 4x4 filter for steps of one texel (not overcast) in 3x3 taps. Its 16 bilinear taps weigh the 5 texels
// along each axis from the second before `uv`'s nearest texel corner by 1 - g, 1, 1, 1 and g (g the fraction past
// that corner); three bilinear taps reproduce them: the first pair weighted 2 - g with its second texel's share
// 1 / (2 - g), the middle pair 2 at its centre, and the last texel g.
fn texel_filter(uv: vec2<f32>, layer: i32, depth: f32) -> f32 {
    let size = vec2<f32>(textureDimensions(sun_map));
    let corner = floor(uv * size);
    let g = uv * size - corner;
    let w0 = 2.0 - g;
    let a0 = (corner - 1.5 + 1.0 / w0) / size;
    let a1 = (corner + 1.0) / size;
    let a2 = (corner + 2.5) / size;
    let r0 = w0.x * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a0.x, a0.y), layer, depth)
        + 2.0 * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a1.x, a0.y), layer, depth)
        + g.x * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a2.x, a0.y), layer, depth);
    let r1 = w0.x * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a0.x, a1.y), layer, depth)
        + 2.0 * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a1.x, a1.y), layer, depth)
        + g.x * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a2.x, a1.y), layer, depth);
    let r2 = w0.x * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a0.x, a2.y), layer, depth)
        + 2.0 * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a1.x, a2.y), layer, depth)
        + g.x * textureSampleCompareLevel(sun_map, shadow_sampler, vec2<f32>(a2.x, a2.y), layer, depth);
    return (w0.y * r0 + 2.0 * r1 + g.y * r2) / 16.0;
}

// What the sun does to an unlit stage draw's colour (renderer addition), as a factor: its shadow darkens by
// `frame.sun_shadow.x` in full shadow and on faces turned from the sun (terrain only; foliage cards take light from
// both sides), less where the point sees little sky (`open_sky`) and on foliage, whose cards shadow each
// other. Sunlit plants (`foliage.rs`, `specular.z` 1) seen against the sun let it through their leaves (thin-surface
// transmission, ours): the sunlight's colour filtered by the leaf's (`albedo`, its hue at full strength), in a
// lobe about the sun (`TRANSLUCENCY`, `pow 4` of the view-to-sun angle), fading as the sun nears the horizon and at
// most `GLOW_MOST`, so that a low sun in the view does not wash the canopy out.
const TRANSLUCENCY: f32 = 1.2;
const GLOW_MOST: f32 = 0.8;

fn sun_light(v: VertexOut, front: bool, open_sky: f32, albedo: vec3<f32>) -> vec3<f32> {
    let has_normal = dot(v.normal, v.normal) > 1e-8;
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normalize(v.normal) * select(-1.0, 1.0, front), has_normal);
    let overcast = frame.sun_shadow.z != 0.0;
    // Under the relight (`relit`) the vertex light already turns from the sun. Faces turned from it skip the cascades.
    var facing = 1.0;
    if (has_normal && mode.cutout == 0u && !overcast && frame.relight.w == 0.0) {
        facing = smoothstep(-0.05, 0.25, dot(n, -frame.sun.xyz));
    }
    var lit = 0.0;
    if (facing > 0.0) {
        lit = sun_lit(v.world, n) * facing;
    }
    let receive = select(1.0, 0.5, mode.cutout != 0u) * mix(0.4, 1.0, open_sky);
    var glow = vec3<f32>(0.0);
    if (!overcast) {
        glow = leaf_glow(v, lit, albedo);
    }
    return (1.0 - frame.sun_shadow.x * (1.0 - lit) * receive) * (1.0 + glow);
}

// A sunlit plant's glow against the sun (`sun_light`), `lit` its share of the sun.
fn leaf_glow(v: VertexOut, lit: f32, albedo: vec3<f32>) -> vec3<f32> {
    if (mode.cutout == 0u || v.specular.z <= 0.5) {
        return vec3<f32>(0.0);
    }
    let against = max(dot(normalize(v.world - frame.eye.xyz), -frame.sun.xyz), 0.0);
    let high = smoothstep(0.03, 0.25, -frame.sun.y);
    let hue = albedo / max(max(albedo.r, max(albedo.g, albedo.b)), 1e-3);
    return min(TRANSLUCENCY * lit * pow(against, 4.0) * high, GLOW_MOST) * sunlight() * hue;
}

@vertex
fn vs_shadow(v: VertexIn) -> @builtin(position) vec4<f32> {
    return frame.shadow_matrix * vec4<f32>(placed(drawn(v, v.instance)).position, 1.0);
}

// 0 in the sun to 1 in the car's shadow: a filter over the shadow map as wide as the sun's penumbra. Points past the
// map's far side (the ground beyond the car) compare at its far plane, so they are shadowed wherever the car is in the
// map.
fn car_shadow(world: vec3<f32>) -> f32 {
    return car_shadow_of(world, vec3<f32>(0.0), vec3<f32>(0.0), false, true);
}

// How far before a face the car's shadow map must hold a caster to shade it, as shares of the map's range (some 6 m):
// 12 mm, which hides what the map's texels miss of a face's slope and what the smooth normals turn to the sun past a
// round thing's edge; and 1 mm on the cabin's faces turned to the sun, whose slope the lookup follows (one that the sun
// grazes keeps the 12 mm). At 12 mm the sun and the moon lit the linings through the roof and the pillars, which lie that
// near them.
const CAR_SHADOW_BIAS: vec2<f32> = vec2<f32>(0.002, 0.00017);
// The most of it that goes on top on the paint, 80 mm: with more, a face the sun grazes loses its neighbours' shadow.
const CAR_SHADOW_APART: f32 = 0.014;

// `car_shadow` on a cabin's `face` (its normal toward the eye; zero for any other surface); or past the range's answer
// one filtered compare (not `soft`; `CABIN_LOW`'s interior set).
fn car_shadow_of(world: vec3<f32>, face: vec3<f32>, flat: vec3<f32>, cabin: bool, soft: bool) -> f32 {
    if (frame.shadow.y == 0.0) {
        return 0.0;
    }
    let p = frame.shadow_matrix * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z < 0.0) {
        return 0.0;
    }
    // Beyond the box every tap compares sunlit against the cleared map.
    if (outside(uv, frame.shadow_box)) {
        return 0.0;
    }
    let size = vec2<f32>(textureDimensions(shadow_map));
    let reach = 1.5 * frame.shadow.z;
    var bias = CAR_SHADOW_BIAS.x;
    // The depth a unit of uv along the face's plane, so that each tap compares with the face there.
    var slope = vec2<f32>(0.0);
    if (dot(face, face) > 0.0) {
        let across = vec3<f32>(frame.shadow_matrix[0].x, frame.shadow_matrix[1].x, frame.shadow_matrix[2].x);
        let deep = vec3<f32>(frame.shadow_matrix[0].z, frame.shadow_matrix[1].z, frame.shadow_matrix[2].z);
        let facing = -dot(face, normalize(deep));
        let least = select(0.05, 0.1, cabin);
        let follow = smoothstep(select(0.0, 0.1, cabin), select(0.05, 0.5, cabin), facing);
        let turn = vec2<f32>(2.0, -2.0) * length(deep) / dot(across, across);
        slope = follow * turn * (frame.shadow_matrix * vec4<f32>(face, 0.0)).xy / max(facing, least);
        let texel = (abs(slope.x) + abs(slope.y)) / size.x;
        // On the paint, by as much more as the drawn triangle's own slope leaves the smooth one over the filter.
        let own = turn * (frame.shadow_matrix * vec4<f32>(flat, 0.0)).xy / max(-dot(flat, normalize(deep)), least);
        let apart = abs(own - slope);
        bias = select(
            bias + min(texel + (apart.x + apart.y) * reach, CAR_SHADOW_APART),
            min(mix(bias, CAR_SHADOW_BIAS.y, follow) + texel, bias),
            cabin,
        );
    }
    let reference = min(p.z, 1.0) - bias;
    // Where every tap's texels lie behind the reference, or all in front of it, the filter's answer is known.
    let range = shadow_range(0, uv);
    let sloped = (abs(slope.x) + abs(slope.y)) * reach;
    if (reference + sloped <= range.x) {
        return 0.0;
    }
    if (reference - sloped > range.y) {
        return 1.0;
    }
    if (!soft) {
        return 1.0 - textureSampleCompareLevel(shadow_map, shadow_sampler, uv, 0, reference);
    }
    // The sun's disc blurs the shadow by its casters' distance (PCSS as `soft_filter`): their mean depth from a 3x3
    // search over the filter's reach. The map's depth and uv both span its width, so the penumbra's radius in uv is
    // `SUN_RADIUS` times the depth between. At least a texel, at most the reach the range holds; taps a texel apart, at
    // most `CAR_SOFT_TAPS` a side (a fixed 4x4 four centimetres apart showed as steps in the cabin).
    var sum = 0.0;
    var casters = 0.0;
    for (var row = 0; row < 3; row++) {
        for (var column = 0; column < 3; column++) {
            let off = (vec2<f32>(f32(column), f32(row)) - 1.0) * reach;
            let at = uv + off;
            let d = textureLoad(shadow_map, clamp(vec2<i32>(at * size), vec2<i32>(0), vec2<i32>(size) - 1), 0, 0);
            let here = reference + dot(slope, off);
            if (d < here) {
                sum += d - dot(slope, off);
                casters += 1.0;
            }
        }
    }
    let between = select(0.0, reference - sum / max(casters, 1.0), casters > 0.0);
    let radius = clamp(between * SUN_RADIUS, 1.0 / size.x, reach);
    let taps = min(i32(ceil(2.0 * radius * size.x)) + 1, CAR_SOFT_TAPS);
    let half = 0.5 * f32(taps - 1);
    var sunlit = 0.0;
    for (var row = 0; row < taps; row++) {
        for (var column = 0; column < taps; column++) {
            let off = (vec2<f32>(f32(column), f32(row)) - half) / half * radius;
            sunlit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + off, 0, reference + dot(slope, off));
        }
    }
    return 1.0 - sunlit / f32(taps * taps);
}

const CAR_SOFT_TAPS: i32 = 9;

// The least and greatest depth of the car's shadow map's `layer` over every texel its filter centred at `uv` reads
// (`shadow_ranges`, `renderer::shadows::ShadowRange`): a compare at or before the least passes on every tap, past the
// greatest fails on all.
const RANGE_CELL: f32 = 4.0;

fn shadow_range(layer: i32, uv: vec2<f32>) -> vec2<f32> {
    let cells = vec2<i32>(textureDimensions(shadow_ranges));
    let cell = clamp(vec2<i32>(floor(uv * vec2<f32>(textureDimensions(shadow_map)) / RANGE_CELL)), vec2<i32>(0), cells - 1);
    return textureLoad(shadow_ranges, cell, layer, 0).xy;
}

// Whether `uv` lies outside the rectangle `uv_box` (low xy, high xy).
fn outside(uv: vec2<f32>, uv_box: vec4<f32>) -> bool {
    return any(uv < uv_box.xy) || any(uv > uv_box.zw);
}

@vertex
fn vs_ground(v: VertexIn) -> @builtin(position) vec4<f32> {
    return frame.ground_matrix * vec4<f32>(placed(drawn(v, v.instance)).position, 1.0);
}

// 0 to 1 under the car: the share of a 6x6 filter around the point where the car is above it, within the near
// reach, plus half the share between the near and far reach.
fn car_contact(world: vec3<f32>) -> f32 {
    if (frame.shadow.y == 0.0) {
        return 0.0;
    }
    let p = frame.ground_matrix * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z < 0.0 || p.z > 1.0) {
        return 0.0;
    }
    // Beyond the box every tap reads the cleared map: nothing above.
    if (outside(uv, frame.ground_box)) {
        return 0.0;
    }
    // Where nothing of the car is above any tap's texels, nothing is within the reaches either.
    if (p.z <= shadow_range(1, uv).x) {
        return 0.0;
    }
    var covered = 0.0;
    for (var row = 0; row < 6; row++) {
        for (var column = 0; column < 6; column++) {
            let x = f32(column) - 2.5;
            let y = f32(row) - 2.5;
            let at = uv + vec2<f32>(x, y) * frame.ground.y;
            // Each compare is 1 where nothing of the car is above that depth; with nothing above, nothing is within
            // the reaches either.
            let above = 1.0 - textureSampleCompareLevel(shadow_map, shadow_sampler, at, 1, p.z);
            if (above > 0.0) {
                let near = 1.0 - textureSampleCompareLevel(shadow_map, shadow_sampler, at, 1, p.z - frame.ground.z);
                let far = 1.0 - textureSampleCompareLevel(shadow_map, shadow_sampler, at, 1, p.z - frame.ground.w);
                covered += above - 0.5 * (near + far);
            }
        }
    }
    return covered / 36.0;
}

// What the car reflects along `dir`, in display colours (the car's own light is display-space, `shade_car`): the stage
// around it from the reflection cube, or the sky before the cube is drawn, both linear and taken through `to_display`.
fn reflected(dir: vec3<f32>, level: f32) -> vec3<f32> {
    if (frame.reflection.x == 0.0) {
        return to_display(sky_reflected(dir, level / 7.0));
    }
    if (frame.reflection.z != 0.0) {
        return to_display(surrounding_in(dir, level, car_cells()));
    }
    return to_display(textureSampleLevel(reflection_cube, reflection_sampler, dir, level).rgb);
}

// Fog by the distance to the eye over the linear colour of a draw (every caller converts to linear light before it:
// the haze and the mist are `colour * transmittance + in-scatter`), covering at most `frame.fog_color.w`. Under fog
// (the section's or ours) the height fog alone (`height_fog.rs`), the same over the stage, the backdrop and the sky,
// so the land fades into the sky as into a volume of fog, thinning with the height, rather than to an edge. The
// backdrop takes it at its own distance, as the stage does: some of its tree lines stand 50 to 100 m from the road
// (122 Bruchsal).
fn fogged(colour: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let volume = frame.skylight.w != 0.0 && frame.height_fog.x > 0.0;
    if (volume) {
        let d = max(distance(world, frame.eye.xyz), 1e-3);
        let dir = (world - frame.eye.xyz) / d;
        return height_mist(colour, dir, d, haze_colour(dir));
    }
    // The physically based sky's haze is the section's own (`skylight::FOG_COVER`), so it replaces the linear fog. A
    // clear sky's haze takes the backdrop nearer than it lies (`sky_share`); fog takes it where it lies, so that it
    // fades out behind the stage. The aerial table holds the overcast sky's haze too (lit by the deck, `cs_aerial`):
    // without the sun the section's linear fog (its `FogEnd`, often under 1 km) veiled the far land in the horizon's
    // white.
    // `colour` is linear light: seen through the haze it is `colour * transmittance + in-scatter` (the aerial table's
    // two, `sky_aerial`), by `frame.fog_color.w` of the whole.
    let seen = sky_seen(world);
    let seen_dir = normalize(seen - frame.eye.xyz);
    let seen_distance = distance(seen, frame.eye.xyz);
    let a = sky_aerial(seen_dir, seen_distance);
    let share = frame.fog_color.w;
    var haze_in = a.rgb;
    var haze_through = a.a;
    if (frame.skylight.x != 0.0) {
        // Where the froxel volume runs it holds the table's air to `VOLUME_FAR` (its medium is the table's own,
        // `table_air` in `volume.wgsl`): here the part past it, the table's whole path over the path to the range
        // (`height_fog_cover_beyond`'s Beer's law), so that the two multiply to the whole with no seam.
        let near = sky_aerial(seen_dir, min(seen_distance, VOLUME_FAR));
        haze_through = a.a / max(near.a, 1e-3);
        haze_in = (a.rgb - near.rgb) / max(near.a, 1e-3);
    }
    let hazed = colour * (1.0 - share * (1.0 - haze_through)) + share * haze_in;
    if (frame.height_fog.x > 0.0) {
        return height_fogged(hazed, seen, a.rgb / max(1.0 - a.a, 1e-3));
    }
    return hazed;
}

// The haze's colour along `dir`: the sky behind it at the horizon (so it matches the sky's gradient, warmer and
// brighter toward the sun), plus light the haze scatters forward from the sun (a Henyey-Greenstein lobe).
fn haze_colour(dir: vec3<f32>) -> vec3<f32> {
    let level = normalize(vec3<f32>(dir.x, clamp(dir.y, 0.02, 0.3), dir.z));
    var colour = sky_light(level);
    if (frame.sun.w != 0.0 && frame.night.x == 0.0) {
        let g = 0.7;
        let mu = dot(dir, -frame.sun.xyz);
        let phase = (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * mu, 1.5) / 12.0;
        let light = sunlight();
        // With the physically based sky, none once the sun has set: `frame.sun` is then toward the moon.
        let up = smoothstep(-0.02, 0.03, frame.skylight.y);
        // The lobe's share was set on the display colour: the same colour, so added there.
        colour = to_linear(to_display(colour) + 0.25 * min(phase, 2.0) * up * light / max(max(light.r, light.g), light.b));
    }
    return colour;
}

// The scene is linear colour for the post pass (`post.wgsl`), which applies the tone curve, and so is the stage's
// shading, its haze and the sky's. `to_linear` takes the display colours that are display by nature (the game's look,
// texture and vertex colours, the car's shading) to linear, and `to_display` back.

// A gain calibrated on display colours as the linear gain that does the same: `colour * gain` on a display colour is
// `to_linear(colour) * display_gain(gain)` after it. The shadows' and the ground's factors were measured on the picture.
fn display_gain(gain: f32) -> f32 {
    return pow(max(gain, 0.0), 2.2);
}

fn display_gains(gain: vec3<f32>) -> vec3<f32> {
    return pow(max(gain, vec3<f32>(0.0)), vec3<f32>(2.2));
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

// One triangle covering the screen.
@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    let ndc = vec2<f32>(f32(i == 1u) * 4.0 - 1.0, f32(i == 2u) * 4.0 - 1.0);
    var out: SkyOut;
    // At the far plane (depth 0: the depth is reversed, `coords::perspective`).
    out.clip = vec4<f32>(ndc, 0.0, 1.0);
    out.ndc = ndc;
    return out;
}

// The view direction from the rotation-only clip matrix: the fog colour at and below the horizon,
// the zenith colour overhead, and a soft glow toward the sun under a clear sky.
@fragment
fn fs_sky(v: SkyOut) -> @location(0) vec4<f32> {
    let far = frame.inverse_view_projection * vec4<f32>(v.ndc, 0.0, 1.0);
    let near = frame.inverse_view_projection * vec4<f32>(v.ndc, 1.0, 1.0);
    // `far` is at infinity (w 0, no far plane, `coords::reversed`): the difference of the two points in homogeneous
    // form, with w > 0 at the near one.
    let dir = normalize(far.xyz * near.w - near.xyz * far.w);
    // Below the horizon the physically based sky's tables hold the planet's ground, a grey band wherever the eye sees
    // past the backdrop (from a crest, or over the photo panoramas some stages stand round the stage, 462 Odry): the
    // horizon's light goes on there instead, as without them, and no stars, moon or sun.
    var base = sky(dir, 0.0);
    if (dir.y < SKY_HORIZON) {
        base = sky_light(normalize(vec3<f32>(dir.x, SKY_HORIZON, dir.z)));
    }
    var colour: vec3<f32>;
    if (frame.haze.x == 1.0) {
        colour = cloud_volume_over(base, dir);
    } else if (frame.haze.x == 2.0) {
        colour = cloud_dome_over(base, dir);
    } else {
        colour = base;
    }
    if (frame.height_fog.x > 0.0) {
        colour = sky_misted(colour, dir);
    }
    return vec4<f32>(colour, 1.0);
}

// The sky colour along `dir` (renderer choice; the game's `SkyDome` scattering has unproven inputs). Clear sections
// (`frame.sun.w` 1): the hue goes from a pale horizon (the section's fog colour, halfway to white) to the blue zenith
// (`Atmosphere::zenith`) with the elevation, and the brightness follows the Preetham, Shirley and Smits (1999) daylight
// distribution relative to the zenith (`daylight`, turbidity `TURBIDITY`), capped at 3 so the sky next to the sun stays
// blue-white: brighter around the sun and toward the horizon, darkest about 90 degrees from the sun. Near a low sun the light warms to the colour of the sunlight that
// reaches the eye (`sunlight`), and the sun's disc is drawn in that colour. Fogged sections: the fog colour, a little
// brighter overhead, with a faint bright patch where the sun is. Below the horizon (for reflections, `ground` 1) it
// darkens toward the ground.
fn sky(dir: vec3<f32>, ground: f32) -> vec3<f32> {
    var colour = sky_light(dir);
    if (frame.night.x != 0.0) {
        colour = night_sky(dir);
    } else if (frame.sun.w != 0.0) {
        let mu = clamp(dot(dir, -frame.sun.xyz), -1.0, 1.0);
        let light = sunlight();
        let sun_colour = light / max(max(light.r, light.g), light.b);
        // The disc: with the physically based sky at its real size and luminance (`sun_disc`), else about a degree
        // across (twice the real one, so that it reads at screen sizes) at `SUN_HDR` times white; and a tight glow
        // around it, as a camera sees the sun.
        let toward = max(mu, 0.0);
        var glow = 0.9 * pow(toward, 3000.0) + 0.3 * pow(toward, 200.0);
        // Not in the probes: of their few texels one or none held it, and their blurred levels were its light, with a
        // hard edge, on the cabin's faces and metals that the sun itself does not reach.
        var disc = select(sun_disc(mu), 0.0, frame.haze.y > 1.0);
        let shown = capped(PI * frame.day_sun.rgb / SUN_SOLID_ANGLE);
        // The sun's true elevation: no disc once it has set, and the light is the moon's.
        if (frame.skylight.y < -0.005) {
            glow = 0.0;
            disc = 0.0;
            if (moon_up()) {
                colour = moon_shown(dir, starry(dir, moon_aureole(dir, colour)));
            }
        }
        // The disc is brighter than white, for the glare (`post.wgsl`).
        colour = mix(colour + glow * sun_colour, shown, disc);
    }
    let below = clamp(-dir.y * 4.0, 0.0, 1.0) * ground;
    return mix(colour, to_linear(frame.fog_color.rgb * 0.25), below);
}

// How much brighter the sun's disc is than white without the physically based sky.
const SUN_HDR: f32 = 4.0;

// The light sources at their real luminances: the car's lit lamp parts (`lamp_shown`) and, with the physically based
// sky, the sun's disc (`sun_disc`). The renderer's units per cd/m2 (`frame.day_sun.w` with the sky's tables, else
// `post::DAY_PRE_EXPOSURE` by day and `skylight::NIGHT_PRE_EXPOSURE` at night, as the post pass takes them).
const PI: f32 = 3.14159265;
const DAY_PRE_EXPOSURE: f32 = 1.93 * PI / 100000.0;
const NIGHT_PRE_EXPOSURE: f32 = 0.004 * PI / 0.25;
// The most a light source is drawn at, renderer units: under the half floats' 65504 with room for what is added over
// it (rain, particles, the glass's reflection) and the glare chain's sums.
const LIGHT_CAP: f32 = 30000.0;
// The sun's disc at its real size, its angular radius (`SUN_RADIUS` in `sun_mask.wgsl`, 0.27 degrees) and solid angle,
// its edge softened over `SUN_EDGE` radians (about half a pixel at 1080p).
const SUN_SOLID_ANGLE: f32 = PI * SUN_RADIUS * SUN_RADIUS;
const SUN_EDGE: f32 = 0.0004;
// A lit lamp part's luminance (`lamp_shown`): the lamp's light toward the eye (`beam` or `signal`, its share of the
// axis's intensity) over the part's area seen from there (its area on the axis times the cosine, at least
// `LAMP_FACING`), at least `LAMP_SIDE` of the axis's (the lens seen from the side still glows); the lamp is the nearest
// lit one of its kind within `LAMP_NEAR` metres (a lamp's lens, `lights::LENS`, within `LENS_NEAR`) plus the lamp's
// spread (`Lamp::spread`), else the axis's luminance.
const LAMP_FACING: f32 = 0.25;
const LAMP_SIDE: f32 = 0.03;
const LAMP_NEAR: f32 = 1.5;
const LENS_NEAR: f32 = 0.3;

fn pre_exposure() -> f32 {
    if (frame.day_sun.w > 0.0) {
        return frame.day_sun.w;
    }
    return select(DAY_PRE_EXPOSURE, NIGHT_PRE_EXPOSURE, frame.night.x != 0.0);
}

// `c` scaled down to `LIGHT_CAP` in its strongest channel, keeping its hue.
fn capped(c: vec3<f32>) -> vec3<f32> {
    return c * min(1.0, LIGHT_CAP / max(max(c.r, max(c.g, c.b)), 1e-6));
}

// How much of the real-size sun's disc covers the direction `mu` (the cosine to the sun) away.
fn sun_disc(mu: f32) -> f32 {
    let angle = sqrt(max(2.0 * (1.0 - mu), 0.0));
    return 1.0 - smoothstep(SUN_RADIUS - SUN_EDGE, SUN_RADIUS + SUN_EDGE, angle);
}

// A lit lamp part's light, renderer units: its luminance on the axis (`mode.lamp.w`, cd/m2, negative for a
// headlight's, `lights::Switch::glow`) as seen from the eye along `to_eye`, in the lamp's colour (`mode.lamp`, the
// part's texture's where white, a headlight's toward a yellow texture's) at the texel's brightness (its strongest
// channel). A part the game always draws (`mode.glow.w`, its lamp's kind number, `lights::Switch::steady`, plus
// `lights::LENS` for a lamp's lens) takes the nearest lit lamp of that kind, and is dark without one.
fn lamp_shown(texel: vec3<f32>, world: vec3<f32>, to_eye: vec3<f32>) -> vec3<f32> {
    let headlight = mode.lamp.w < 0.0;
    let lens = mode.glow.w > 8.0;
    let kind = mode.glow.w - select(0.0, 8.0, lens);
    let near = select(LAMP_NEAR, LENS_NEAR, lens);
    var best = 1e30;
    var seen = select(1.0, 0.0, kind != 0.0);
    for (var i = 0; i < 8; i++) {
        let lamp = frame.lamps[i];
        let d = world - lamp.position.xyz;
        let other = select((lamp.forward.w != 0.0) != headlight, lamp.up.w != kind, kind != 0.0);
        let reach = near + lamp.colour.w;
        if (lamp.position.w == 0.0 || other || dot(d, d) >= min(best, reach * reach)) {
            continue;
        }
        best = dot(d, d);
        let share = select(signal(lamp, to_eye), beam(lamp, to_eye), headlight);
        seen = max(share / max(dot(to_eye, lamp.forward.xyz), LAMP_FACING), LAMP_SIDE);
    }
    // A headlight shines in its lamp's hue, or by how yellow its texture is in that: a yellow glass or bulb. No other
    // colour is a headlight's own (the Focus WRC 2006's lit pod wears its red covers' texture).
    let bright = max(texel.r, max(texel.g, texel.b));
    let yellow = clamp((min(texel.r, texel.g) - texel.b) / max(bright, 1e-4), 0.0, 1.0);
    var hue = select(mode.lamp.rgb, texel, all(mode.lamp.rgb == vec3<f32>(1.0)));
    if (headlight) {
        hue = mix(mode.lamp.rgb, texel / max(bright, 1e-4), yellow);
    }
    return shining(hue, texel, abs(mode.lamp.w) * seen);
}

// A light source's texel: luminance `l` (cd/m2) in the colour `hue` at the texel's brightness (its strongest channel),
// held under `LIGHT_CAP` renderer units, in linear light (as the sun's disc).
fn shining(hue: vec3<f32>, texel: vec3<f32>, l: f32) -> vec3<f32> {
    let bright = max(texel.r, max(texel.g, texel.b));
    return capped(hue / max(luminance(hue), 1e-4) * bright * l * pre_exposure());
}

// `sky` without the sun's disc and glow (also the light the haze takes on, `haze_colour`).
fn sky_light(dir: vec3<f32>) -> vec3<f32> {
    if (frame.night.x != 0.0) {
        return night_sky_light(dir);
    }
    // The tables hold the overcast sky too (`overcast_light` in `skylight.wgsl`).
    return sky_table_light(dir);
}

// The colour of the sunlight after crossing the air toward the sun: Rayleigh optical depths for red, green and blue
// (5.8, 13.5 and 33.1 per 1000 km over an 8 km scale height) and a little grey haze, over the Kasten and Young air
// mass.
fn sunlight() -> vec3<f32> {
    return sky_table_sunlight();
}

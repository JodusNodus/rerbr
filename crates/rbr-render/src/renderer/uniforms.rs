//! The frame and draw-mode uniforms (`Frame` and `Mode` in `shader.wgsl`), the lamps' (`night.wgsl`), and
//! [`Renderer::write_frames`].

use super::frame::View;
use super::shadows::{
    filter_steps, map_box, shadow_size, GROUND_REACH, GROUND_SCALE, GROUND_SCALE_COCKPIT, OVERCAST_BLUR,
    OVERCAST_SHADE, SHADOW_MOST, SHADOW_SCALE, SUN_SHADE,
};
use super::Renderer;
use crate::lights::Lamp;
use crate::stage::Layer;
use crate::sun::{self, Cascades};
use bytemuck::{bytes_of, Pod, Zeroable};
use glam::{Mat4, Vec3};

/// The shader mode uniform (`Mode` in `shader.wgsl`).
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct ModeUniform {
    pub(super) second_texture: u32,
    pub(super) alpha_test: u32,
    pub(super) alpha_ref: f32,
    pub(super) mip_bias: f32,
    /// 1 for a cut-out ([`cutout`](super::pipelines::cutout)), including wire that blends in the colour pass.
    pub(super) cutout: u32,
    /// 1 for a lit draw ([`Shade`](crate::stage::Shade)), 2 for lit glass, 3 for a lit lamp's part.
    pub(super) lit: u32,
    /// 1 for the water surface (`water` in `shader.wgsl`).
    pub(super) water: u32,
    /// 1 for a draw with a specular map (`road_shine` in `shader.wgsl`).
    pub(super) specular: u32,
    /// `Ka`, `Kd`, `CookTorranceKs`, `CookTorranceM`.
    pub(super) light: [f32; 4],
    /// `FresnelMin`, `FresnelMax`, `Kf`.
    pub(super) fresnel: [f32; 4],
    /// `x` 1 for a dial with an emissive mask in `glow_texture` (`backlit` in `shader.wgsl`), `y` 1 when its alpha
    /// counts, `z` what lights it (`textures::GlowKind`), `w` a lit lamp's kind (`stage::Shade::glow_kind`).
    pub(super) glow: [f32; 4],
    /// `x` a glass pane's share of the mud film (`Shade::grime`), `y` the car face's role (`stage::FaceRole`, `car_role`
    /// in `shader.wgsl`), `z` a cabin face's albedo lift (`Shade::albedo_lift`, `cabin_albedo` in `cabin.wgsl`).
    pub(super) car: [f32; 4],
    /// The near ground's detail window in its first texture's uv (low u and v, width and height; zero for none;
    /// [`terrain_detail::window`](crate::terrain_detail::window)).
    pub(super) detail: [f32; 4],
    /// A lit lamp's part's glow colour and luminance (`Shade::glow`, `lamp_shown` in `shader.wgsl`).
    pub(super) lamp: [f32; 4],
    /// `x` and `y` texture 0's and texture 1's bank shares
    /// ([`terrain_detail::bank_shares`](crate::terrain_detail::bank_shares)), `z` 1 for the near ground
    /// ([`DrawState::ground`](crate::stage::DrawState::ground)) plus texture 0's deep loose layer's share, `w` its
    /// relief strength ([`crate::puddles::relief_grains`]).
    pub(super) bank: [f32; 4],
    /// `x` a BTB normal map in `normal_texture`: 0 none, 1 on `uv0`, 2 on `uv1` ([`crate::stage::Surface::normal`]);
    /// `y` its slope's scale once z is rebuilt ([`crate::stage::NormalMap::doubled`]), `zw` the uv scale it is read at
    /// ([`crate::stage::NormalMap::scale`]).
    pub(super) bump: [f32; 4],
    /// A BTB highlight's colour and power, zero for none ([`crate::stage::Highlight`]).
    pub(super) highlight: [f32; 4],
    /// `xy` a BTB material's light factors on the sky and bounce light and on the sun's ([`crate::stage::Light`]), `z` 1
    /// for a converted stage's grass ground ([`DrawState::grass`](crate::stage::DrawState::grass), `grass_warmed`).
    pub(super) tint: [f32; 4],
    /// `x` a BTB road's dry sheen roughness, zero for none, `y` its strength ([`crate::stage::Sheen`]).
    pub(super) sheen: [f32; 2],
    /// Inverse wire alpha ([`crate::decals`]), zero on other draws.
    pub(super) wire_scale: f32,
    pub(super) padding: f32,
    /// `x` a multilayer material ([`crate::stage::Layers`]): 0 none, 1 details at the world position, 2 at `uv0`, 3 at
    /// `uv1`, 4 more where the weights are the vertex's and not a mask's; `y` its `magicMult`; `z` 1 with DiRT Rally's road
    /// blend, `w` its `DetailBlendScale`; `z` 2 for materials by height (`ReRbrLayerHeight`), `w` the band and `y` the tint
    /// power; `z` 3 for layers that rise over each other by `layer_rise` (`ReRbrLayerRise`).
    pub(super) layer: [f32; 4],
    pub(super) layer_rise: [f32; 4],
    /// The details' `(u, v)` multipliers and offsets: layers R and G, then B and A.
    pub(super) layer_scale: [[f32; 4]; 2],
    pub(super) layer_offset: [[f32; 4]; 2],
    /// A converted car's interior material's finish ([`crate::car::finish::finish_uniform`], `cabin_finish`).
    pub(super) finish: [[f32; 4]; 4],
}

/// How near the eye the backdrop is drawn at the least, metres (ours): the game's reach
/// ([`CELL_REACH`](crate::visibility::CELL_REACH)), within which it draws the stage over the backdrop whatever lies
/// nearer. Farther out the stage and the backdrop hide each other by their depth: our stage reaches farther than the
/// game's, and its far trees covered the tree-line strips standing in front of them (560 Nechanice).
pub(super) const BACKDROP_NEAR: f32 = crate::visibility::CELL_REACH;

/// The frame uniform (`Frame` in `shader.wgsl`): the clip matrix and its inverse, the eye, and the stage's haze and
/// sky colours ([`Atmosphere`](crate::atmosphere::Atmosphere)).
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct FrameUniform {
    view_projection: [[f32; 4]; 4],
    inverse_view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    /// Fog colour, and `w` the most it covers (0 for unfogged draws;
    /// [`Atmosphere::haze`](crate::atmosphere::Atmosphere::haze)).
    fog_color: [f32; 4],
    /// `w` the depth scale of the physically based sky's haze (`sky_seen`: `Superbowl_Scale` for the backdrop, else
    /// 1); `x`, `y` and `z` unused.
    fog_range: [f32; 4],
    /// `x` 1 when the sky's draw lays the volumetric clouds' image over it, 2 their dome; `z` the textures' mip bias
    /// ([`Renderer::upscale_bias`]); `w` for the backdrop, how near the eye it is drawn at the least, metres
    /// ([`BACKDROP_NEAR`]), else 0; `y` 1 for the cubes the car mirrors, whose sky shows no stars, 2 for
    /// the probes, whose sky shows neither those nor the sun's and moon's discs.
    haze: [f32; 4],
    zenith: [f32; 4],
    /// The direction the sunlight travels, and `w` 1 to draw the sun's glow in the sky.
    sun: [f32; 4],
    /// The lit draws' ambient and sun colours, with the car scales ([`Atmosphere`](crate::atmosphere::Atmosphere)).
    ambient: [f32; 4],
    diffuse: [f32; 4],
    /// Stage space to the car shadow map's clip space ([`SHADOW_SIZE`]).
    shadow_matrix: [[f32; 4]; 4],
    /// `x` how much the car's shadow darkens the stage (from `Car_Shadow_Alpha`, [`SHADOW_SCALE`]), `y` 1 when the map
    /// holds the car (0: no shadow), `z` one filter step in map uv ([`SHADOW_PENUMBRA`](super::shadows::SHADOW_PENUMBRA)).
    shadow: [f32; 4],
    /// Stage space to the contact shadow layer's clip space ([`GROUND_REACH`]).
    ground_matrix: [[f32; 4]; 4],
    /// `x` how much the contact shadow darkens the stage, `y` one filter step in map uv, `z` and `w` the near and
    /// far reach in map depth.
    ground: [f32; 4],
    /// The uv rectangles (low x and y, high x and y) of the car shadow map and its contact layer outside which their
    /// filters read no car ([`map_box`]).
    shadow_box: [f32; 4],
    ground_box: [f32; 4],
    /// `x` 1 when the reflection cube holds the stage around the car (0: the lit draws reflect the sky), `y` 1 in the
    /// in-car view (the interior takes the game's light), `z` 1 when the probes are baked, `w` 1 when the surroundings
    /// cube holds the stage around the car.
    reflection: [f32; 4],
    /// `x` how wet the stage is (0 dry, 0.5 damp, 1 wet), for the road shine (`shader.wgsl`); `y` the car's dirt level
    /// ([`Renderer::set_car_dirt`], [`Look`](crate::dirt::Look)); `z` how much sun gets into the cabin
    /// ([`Renderer::set_cabin_sun`]); `w` 1 for drizzle on damp ground.
    wetness: [f32; 4],
    /// `xy` the water detail fade in metres, `z` 1 for [`Enhance::wet`](super::Enhance::wet), `w` the dither's phase.
    enhance: [f32; 4],
    /// Stage space to the sun's cascades' clip spaces ([`SunShadow`](crate::sun::SunShadow)).
    sun_matrices: [[[f32; 4]; 4]; 4],
    /// `x` how much the sun's shadow darkens (0: off), `y` one cascade texel in uv, `z` 1 under an overcast sky, `w`
    /// unused.
    sun_shadow: [f32; 4],
    /// Each cascade's texel in metres, and the far layer's.
    sun_texels: [f32; 4],
    /// Each cascade's far distance from the eye, metres ([`sun::SPLITS`]), and the far layer's reach.
    sun_splits: [f32; 4],
    /// Stage space to the world layer's clip space ([`crate::sun::world`]), and `x` 1 with it, `y` its texel in metres.
    world_matrix: [[f32; 4]; 4],
    world_shadow: [f32; 4],
    /// `x` the time in seconds, `z` how hard rain lands on the wet roads, `y` and `w` where the clouds' field starts
    /// ([`Renderer::wind`]).
    wind: [f32; 4],
    /// `x` 1 at night ([`Atmosphere::night`](crate::atmosphere::Atmosphere::night)), `y` 1 when the headlights' shadow
    /// map is drawn ([`Renderer::lamp_matrix`]), `z` 1 in a mirror's pass (`mirrors.wgsl`), `w` the bake's
    /// [`Relight::open`](crate::relight::Relight::open) (0 without relighting).
    night: [f32; 4],
    lamp_matrix: [[f32; 4]; 4],
    lamps: [LampUniform; MAX_LAMPS],
    /// Toward the bake's sun, and `w` how much vertex light it gave (0: no relight;
    /// [`Atmosphere::relight`](crate::atmosphere::Atmosphere::relight)); the drawn sun's colour and `w` the share of
    /// the bake's ambient that stays.
    relight: [f32; 4],
    relight_light: [f32; 4],
    /// The ambient light's colour, and `w` how much the car's lamps light the stage by day
    /// ([`crate::relight::Relight`]).
    dusk: [f32; 4],
    /// `x` the clouds' cover ([`Atmosphere::cloud_layer`](crate::atmosphere::Atmosphere::cloud_layer)), `y` unused, `z`
    /// and `w` the wind's direction ([`cloud_volume::field`](super::cloud_volume::field)).
    clouds: [f32; 4],
    /// The physically based sky (`sky_lut.wgsl`, [`crate::skylight`]): `x` 1 where the froxel volume holds the
    /// near air (the main view's stage and backdrop, not the sky view), `y` the sine of the sun's true
    /// elevation, `z` 1 in the stage's frame, `w` 1 when the height fog is the whole fog
    /// ([`crate::height_fog::is_volume`]).
    skylight: [f32; 4],
    /// The height fog ([`crate::height_fog::uniform`]): `x` its density at the base, per metre (0: none), `y` its
    /// scale height and `z` the base's height, metres, `w` the density at the eye over the base's.
    height_fog: [f32; 4],
    /// The car body's model space to stage space ([`Renderer::set_car_body`]), for its parts kept in model space
    /// ([`Renderer::set_car_vertices`]).
    car_body: [[f32; 4]; 4],
    /// The car's four reflection probes and in `x` and `y` their blend ([`Probes::cells`](super::probes::Probes::cells)
    /// at the body's origin): `car_cells` in `shader.wgsl`. 0 before the probes are baked.
    car_probes: [i32; 4],
    car_blend: [f32; 4],
    /// The moon's light on the stage at night ([`Atmosphere::moonlight`](crate::atmosphere::Atmosphere::moonlight)),
    /// and `w` the night's level ([`Atmosphere::night_level`](crate::atmosphere::Atmosphere::night_level)).
    moon: [f32; 4],
    /// `x` unused, `y` the height over the eye the clouds' shadows are cast from with the volumetric clouds (0: none,
    /// [`cloud_volume::shadow_height`](super::cloud_volume::shadow_height)), `z` the car's lowest height (the ground
    /// under it, for `ground_bounce`) and `w` 1 with a car.
    occlusion: [f32; 4],
    /// The ground's maps' grid ([`Ground::grid`](super::bounce::Ground)): its corner's x and z, columns and rows; all 0
    /// without them.
    ground_grid: [f32; 4],
    /// The day's light from the sky's tables ([`DayLight`](crate::skylight::DayLight)): the sun's, `w` the
    /// pre-exposure; the sky's, `w` the gain from the tables' units (0 without the tables: night, or no physically
    /// based sky).
    day_sun: [f32; 4],
    day_sky: [f32; 4],
    /// Toward the sun, for the moon's lit side (`moon_shown` in `night.wgsl`; opposite the moon for a full moon), and
    /// `w` 1 when the moon is up ([`Atmosphere::moon`](crate::atmosphere::Atmosphere::moon)).
    moon_disc: [f32; 4],
    /// The volumetric clouds' shadow map ([`cloud_volume`](super::cloud_volume)): its corner's stage x and z, its side
    /// in metres, and the height it was worked out at (the eye's); 0 without the volumetric clouds.
    pub(super) cloud_shadow: [f32; 4],
    /// The car's dirt colour, and `w` the share of the paint's reflection it keeps ([`Look`](crate::dirt::Look)).
    car_dirt: [f32; 4],
    /// The car's wheels in its model space ([`Wheels`](crate::dirt::Wheels)): the front and rear axles' z, the hubs'
    /// distance from the middle and height; then `x` the tyres' radius (0: no wheels known, no dirt on the body) and
    /// `y` the snow's share of the dirt, `z` how dirty the body is ([`Look::body`](crate::dirt::Look::body)).
    car_wheels: [f32; 4],
    car_soil: [f32; 4],
    /// How light gets into the cabin ([`SunIn`](crate::car::cabin::SunIn)): `x` the scale of the baked sun bounce
    /// ([`SunIn::bounce_scale`](crate::car::cabin::SunIn::bounce_scale)), `y` the colour of the lit dials' light
    /// ([`SunIn::dash`](crate::car::cabin::SunIn::dash)) as a whole number, 8 bits a channel, red the highest, `z`
    /// unused, `w` the faces' mean sky share; and where they see it, stage space, `w` the share of the sun the glass
    /// lets in ([`SunIn::through`](crate::car::cabin::SunIn::through)). 0 without the cabin light.
    cabin: [f32; 4],
    cabin_seen: [f32; 4],
    /// The stage's lamps nearest the eye ([`Renderer::street_lamps`]): their colour times how lit they are and `w` the
    /// eye's distance they fade out by; each lamp's position and intensity, and the way its light falls.
    street_light: [f32; 4],
    street: [[f32; 4]; 2 * MAX_STREET],
    /// The grass's profile ([`Level::uniform`](crate::grass::Level::uniform), `grass_density` in `shader.wgsl`).
    grass: [f32; 4],
    /// The lamps' bounce off the ground ([`lamp_bounce`](crate::lamp_bounce), `lamp_ground` in `night.wgsl`): five
    /// patches' position and area, then flux colour; last the ground's normal and in `w` 1 when a patch is lit.
    bounce: crate::lamp_bounce::Uniform,
    /// The car's parts that move on their own, model space to stage space by slot ([`Renderer::set_part_matrix`]).
    parts: [[[f32; 4]; 4]; super::parts::PARTS],
}

/// The most stage lamps that light a frame, the nearest the eye ([`Renderer::street_lamps`]).
pub(crate) const MAX_STREET: usize = 16;

/// The most lamps that light the stage at night ([`Renderer::set_lamps`]).
pub(crate) const MAX_LAMPS: usize = 8;

impl FrameUniform {
    /// Only the inputs the cloud survey reads. Lighting is neutral: the survey measures transmittance, before
    /// exposure or terrain. `control` can sweep the weather input while holding the cloud type and field fixed.
    pub(super) fn cloud_survey(a: &crate::atmosphere::Atmosphere, eye: glam::Vec3, control: f32) -> Self {
        let (wind, start) = super::cloud_volume::field(a);
        Self {
            eye: eye.extend(1.0).to_array(),
            sun: a.sun_direction.extend(f32::from(u8::from(!a.overcast()))).to_array(),
            wind: [0.0, start[0], 0.0, start[1]],
            clouds: [control, 0.0, wind[0], wind[1]],
            day_sun: [1.0; 4],
            day_sky: [1.0; 4],
            ..Self::zeroed()
        }
    }
}

/// A lamp (`Lamp` in `lamps.wgsl`): position and `w` 1 when lit, the way it points and `w` 1 for a headlight's dipped
/// beam, 2 its main beam, the car's up and `w` its kind's number (`lights::Kind::number`), and its colour times its
/// intensity, and in `w` its spread (`Lamp::spread`).
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct LampUniform {
    pub(crate) position: [f32; 4],
    pub(crate) forward: [f32; 4],
    pub(crate) up: [f32; 4],
    pub(crate) colour: [f32; 4],
}

impl LampUniform {
    pub(super) fn of(lamp: &Lamp) -> LampUniform {
        LampUniform {
            position: lamp.position.extend(1.0).to_array(),
            forward: lamp.forward.extend(f32::from(u8::from(lamp.beam) + u8::from(lamp.main))).to_array(),
            up: lamp.up.extend(lamp.kind.number() as f32).to_array(),
            colour: lamp.colour.extend(lamp.spread).to_array(),
        }
    }
}

/// The frame uniform and its bind group: the stage's draws, the sky's own draw (`fs_sky`, the view's rotation only)
/// and the sky faces (the superbowl backdrop).
pub(super) struct FrameBinding {
    pub(super) buffer: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
}

/// The index of a mesh's [`FrameBinding`] in [`Renderer::frames`].
/// The stage's draws take the first, the sky faces the third; the second is the sky's own draw's (`fs_sky`).
pub(super) fn frame_index(layer: Layer) -> usize {
    match layer {
        Layer::Sky => 2,
        _ => 0,
    }
}

impl Renderer {
    /// Writes the three frame uniforms for `view`: the stage's draws, the sky's and the backdrop's. `shadow_matrices` are the car shadow map's (`None`: no shadow); the main view and the mirrors let the
    /// lit draws read the reflection cube once it holds the stage.
    pub(super) fn write_frames(
        &self,
        view_projection: Mat4,
        sky_view_projection: Mat4,
        shadow_matrices: Option<[Mat4; 2]>,
        view: View,
        height: u32,
    ) {
        let uniforms = self.frame_uniforms(view_projection, sky_view_projection, shadow_matrices, view, height);
        for (frame, uniform) in self.frames.iter().zip(&uniforms) {
            self.queue.write_buffer(&frame.buffer, 0, bytes_of(uniform));
        }
    }

    /// The textures' mip bias in `view` (`texture_bias` in `shader.wgsl`): the main view's when the temporal
    /// anti-aliasing upscales the frame, `log2(frame / output)`, so that they keep the output's detail; else 0.
    fn upscale_bias(&self, view: View) -> f32 {
        match view == View::Main && self.taa.as_ref().is_some_and(crate::taa::Taa::upscaling) {
            true => (self.depth_size.0 as f32 / self.output_size.0 as f32).log2(),
            false => 0.0,
        }
    }

    /// The screen dither's phase in `view` (`frame.enhance.w`, `dither` in `shader.wgsl`): in the main view under the
    /// temporal anti-aliasing a step a frame, 1 to 16, so the history blends it; else 0, a still pattern.
    fn dither_phase(&self, view: View) -> f32 {
        match (view, &self.taa) {
            (View::Main, Some(taa)) => (taa.frame() % 16 + 1) as f32,
            _ => 0.0,
        }
    }

    /// The lamps' bounce patches (`Frame::bounce`) for the car's lit lamps over the ground under the car (a plane
    /// through its lowest point, along its up): none where the lamps light no draw (the probes' faces, by day) or without a car.
    fn lamp_bounce(&self, view: View, car_bounds: Option<(glam::Vec3, glam::Vec3)>) -> crate::lamp_bounce::Uniform {
        let up = self.lamps.iter().find(|l| l.position[3] != 0.0).map(|l| glam::Vec3::from_slice(&l.up[..3]));
        match (car_bounds, up) {
            (Some((low, high)), Some(up)) if self.lamps_light() && view != View::Probe => {
                let under = glam::Vec3::new(0.5 * (low.x + high.x), low.y, 0.5 * (low.z + high.z));
                self.lamp_patches.uniform(&self.lamps, up, under, self.wetness)
            }
            _ => [[0.0; 4]; 2 * crate::lamp_bounce::PATCHES + 1],
        }
    }

    /// The three frame uniforms [`Renderer::write_frames`] writes.
    pub(super) fn frame_uniforms(
        &self,
        view_projection: Mat4,
        sky_view_projection: Mat4,
        shadow_matrices: Option<[Mat4; 2]>,
        view: View,
        height: u32,
    ) -> [FrameUniform; 3] {
        let reflect = view.with_car();
        let (eye, _) = self.camera(view_projection);
        // With the physical light the game's light follows the day's (`Renderer::game_light`).
        let (lit, _) = self.game_light();
        let a = &lit;
        let (wind, _) = super::cloud_volume::field(a);
        let day = self.day_light();
        // The shadow falls on the stage's draws only, not on the sky or the backdrop.
        let [shadow_matrix, ground_matrix] = shadow_matrices.unwrap_or_default();
        let (shadow, ground) = shadow_matrices.map_or(([0.0; 4], [0.0; 4]), |_| {
            // The ground view's depth scale is its z axis.
            let [shadow_step, ground_step] = filter_steps([shadow_matrix, ground_matrix]);
            let depth = ground_matrix.y_axis.z.abs();
            (
                [(a.car_shadow * SHADOW_SCALE).min(SHADOW_MOST), 1.0, shadow_step, 0.0],
                [
                    a.car_deep_shadow * if self.outside_view { GROUND_SCALE } else { GROUND_SCALE_COCKPIT },
                    ground_step,
                    GROUND_REACH[0] * depth,
                    GROUND_REACH[1] * depth,
                ],
            )
        });
        let car_shadow_size = shadow_size(self.enhance.detail);
        let boxes = shadow_matrices.zip(self.car_box()).map_or([[0.0; 4]; 2], |(matrices, bounds)| {
            [(matrices[0], 1.5 * shadow[2]), (matrices[1], 2.5 * ground[1])]
                .map(|(matrix, reach)| map_box(matrix, bounds, reach + 2.0 / car_shadow_size as f32))
        });
        let reflection = f32::from(u8::from(reflect && self.reflection.drawn.get() >= 6));
        let probes = f32::from(u8::from(reflect && self.probes.baked));
        let (car_probes, car_blend) = (self.car_body.filter(|_| self.probes.baked))
            .map_or(([0; 4], [0.0; 4]), |body| self.probes.cells(body.w_axis.truncate()));
        let surroundings = f32::from(u8::from(reflect && self.surroundings.drawn.get() >= 6));
        // A probe's faces take the world's shadow layer alone: the far layer's reach a millimetre (`sun_reach` 0 past it).
        let splits = if view == View::Probe {
            [0.0, 0.0, 0.0, 1e-3]
        } else {
            [sun::SPLITS[0], sun::SPLITS[1], sun::SPLITS[2], sun::FAR_REACH]
        };
        let cascades = self.cascades.unwrap_or(Cascades {
            matrices: [Mat4::IDENTITY; 3],
            texels: [0.0; 3],
            far: Mat4::IDENTITY,
            far_texel: 0.0,
        });
        let overcast = self.sunless();
        let sun_strength = match (self.cascades.is_some(), overcast) {
            (false, _) => 0.0,
            (true, false) => SUN_SHADE,
            (true, true) => OVERCAST_SHADE,
        };
        let sun_step = if overcast { OVERCAST_BLUR } else { 1.0 } / self.sun_quality().size as f32;
        let true_sun = a.sun_elevation.map_or(-a.sun_direction.y, |e| e.to_radians().sin());
        let height_fog = crate::height_fog::uniform(a, self.fog_ground.as_ref(), eye);
        let volume = f32::from(u8::from(crate::height_fog::is_volume(a)));
        let cabin_sun = (self.cabin_sun.as_ref().zip(self.car_body))
            .map_or(0.0, |(sun_in, body)| sun_in.at(body.inverse().transform_vector3(-a.sun_direction)));
        let cabin = (self.cabin_sun.as_ref().zip(self.car_body)).map_or(([0.0; 4], [0.0; 4]), |(sun_in, body)| {
            let through = sun_in.through(body.inverse().transform_vector3(-a.sun_direction));
            let bounce = sun_in.bounce_scale(body.inverse().transform_vector3(-a.sun_direction));
            let [r, g, b] = (sun_in.dash.clamp(Vec3::ZERO, Vec3::ONE) * 255.0).round().to_array();
            let dash = 65536.0 * r + 256.0 * g + b;
            ([bounce, dash, 0.0, sun_in.sky], body.transform_vector3(sun_in.seen).extend(through).to_array())
        });
        // The backdrop's depth in the physically based sky's haze is scaled as the game's scattering scales it.
        let depth_scale = a.superbowl_scale.clamp(0.0, 1.0);
        // The sky's draw in the main view lays the volumetric clouds' image over the sky, the other views their dome once
        // it is drawn (the cubes' first faces come before the first march: their sky was black).
        let cloud_volume = self.cloud_volume_shown();
        let cloud_image = if !cloud_volume {
            0.0
        } else if view == View::Main {
            1.0
        } else if self.cloud_volume.marched() {
            2.0
        } else {
            0.0
        };
        let cloud_height = if cloud_volume { super::cloud_volume::shadow_height(a) } else { 0.0 };
        let dirt = self.car_dirt.look(self.wetness);
        let drizzle = self.wetness == 0.5 && self.effects.rain() == crate::atmosphere::Rain::Light.intensity();
        // Once: a pass over every mesh's draws (0.035 ms on 580), which the frames took six times.
        let car_bounds = self.car_bounds();
        let (street_light, street) = self.street_lamps(eye, MAX_STREET);
        let parts = self.parts.matrices();
        let bounce = self.lamp_bounce(view, car_bounds);
        let mut uniforms = [FrameUniform::zeroed(); 3];
        for (index, (slot, (matrix, haze, (shadow, ground), depth))) in uniforms
            .iter_mut()
            .zip([
                (view_projection, a.haze(), (shadow, ground), 1.0),
                (sky_view_projection, 0.0, ([0.0; 4], [0.0; 4]), 1.0),
                (view_projection, a.haze(), ([0.0; 4], [0.0; 4]), depth_scale),
            ])
            .enumerate()
        {
            let uniform = FrameUniform {
                view_projection: matrix.to_cols_array_2d(),
                inverse_view_projection: matrix.inverse().to_cols_array_2d(),
                eye: eye.extend(1.0).to_array(),
                fog_color: a.fog_color.extend(haze).to_array(),
                fog_range: [0.0, 0.0, 0.0, depth],
                haze: [
                    if index == 1 { cloud_image } else { 0.0 },
                    match view {
                        View::Main | View::Mirror { .. } => 0.0,
                        View::Reflection | View::Surroundings => 1.0,
                        View::Probe => 2.0,
                    },
                    self.upscale_bias(view),
                    if index == 2 { BACKDROP_NEAR } else { 0.0 },
                ],
                zenith: a.zenith().extend(1.0).to_array(),
                sun: a.sun_direction.extend(f32::from(u8::from(!overcast))).to_array(),
                ambient: (a.ambient * a.car_ambient).extend(1.0).to_array(),
                diffuse: (a.diffuse * a.car_diffuse).extend(1.0).to_array(),
                shadow_matrix: shadow_matrix.to_cols_array_2d(),
                shadow,
                ground_matrix: ground_matrix.to_cols_array_2d(),
                ground,
                shadow_box: boxes[0],
                ground_box: boxes[1],
                reflection: [reflection, f32::from(u8::from(self.in_car(view))), probes, surroundings],
                wetness: [self.wetness, dirt.level, cabin_sun, f32::from(u8::from(drizzle))],
                enhance: {
                    let [near, far] = super::reflection::WATER_DETAIL;
                    [near, far, f32::from(self.enhance.wet), self.dither_phase(view)]
                },
                sun_matrices: [cascades.matrices[0], cascades.matrices[1], cascades.matrices[2], cascades.far]
                    .map(|m| m.to_cols_array_2d()),
                sun_shadow: [sun_strength, sun_step, f32::from(u8::from(overcast)), 0.0],
                sun_texels: [cascades.texels[0], cascades.texels[1], cascades.texels[2], cascades.far_texel],
                sun_splits: splits,
                world_matrix: self.world.map_or(Mat4::IDENTITY, |(matrix, _)| matrix).to_cols_array_2d(),
                world_shadow: self.world.map_or([0.0; 4], |(_, texel)| [1.0, texel, 0.0, 0.0]),
                wind: self.wind(),
                night: [
                    f32::from(u8::from(self.atmosphere.night)),
                    f32::from(u8::from(self.lamp_matrix.is_some() && view != View::Probe)),
                    f32::from(u8::from(view.mirror())),
                    a.relight.map_or(0.0, |r| r.open),
                ],
                lamp_matrix: self.lamp_matrix.unwrap_or_default().to_cols_array_2d(),
                lamps: self.lamps,
                relight: a.relight.map_or([0.0; 4], |r| r.bake_sun.extend(r.strength).to_array()),
                relight_light: a.relight.map_or([1.0; 4], |r| r.sun.extend(r.ambient).to_array()),
                dusk: a.relight.map_or([1.0, 1.0, 1.0, 0.0], |r| r.tint.extend(r.lamps).to_array()),
                clouds: [a.cloud_layer(), self.cloud_volume.fade(), wind[0], wind[1]],
                skylight: [
                    f32::from(u8::from(view == View::Main && index != 1)),
                    true_sun,
                    f32::from(u8::from(index == 0)),
                    volume,
                ],
                height_fog,
                car_body: self.car_body.unwrap_or_default().to_cols_array_2d(),
                car_probes,
                car_blend,
                moon: a.moonlight().extend(a.night_level()).to_array(),
                occlusion: [
                    0.0,
                    cloud_height,
                    car_bounds.map_or(0.0, |(low, _)| low.y),
                    f32::from(u8::from(car_bounds.is_some())),
                ],
                ground_grid: self.ground_light.grid,
                day_sun: day.map_or([0.0; 4], |d| d.sun),
                day_sky: day.map_or([0.0; 4], |d| d.sky),
                moon_disc: a
                    .moon
                    .map_or(a.sun_direction.extend(1.0), |m| m.to_sun.extend(f32::from(u8::from(m.light > 0.0))))
                    .to_array(),
                // The shadow map is drawn for the main eye: the main view's frames carry its parameters, the
                // other views the main view's (a frame stale before its own are written).
                cloud_shadow: self.cloud_volume.shadow_params(),
                car_dirt: [dirt.colour[0], dirt.colour[1], dirt.colour[2], dirt.sheen],
                car_wheels: self.car_wheels.map_or([0.0; 4], |w| [w.axles[0], w.axles[1], w.track, w.height]),
                car_soil: [self.car_wheels.map_or(0.0, |w| w.radius), dirt.snow, dirt.body, 0.0],
                cabin: cabin.0,
                cabin_seen: cabin.1,
                street_light,
                street,
                grass: self.grass_made.as_ref().map_or(crate::grass::Level::uniform(self.enhance.grass), |made| {
                    made.profile(view_projection, height)
                }),
                bounce,
                parts,
            };
            *slot = uniform;
        }
        uniforms
    }
}

#[cfg(test)]
#[rustfmt::skip]
crate::shader_check::wgsl_layout!(
    the_mode_keeps_the_shaders_layout, crate::renderer::SHADER, "Mode",
    ModeUniform {
        second_texture, alpha_test, alpha_ref, mip_bias, cutout, lit, water, specular, light, fresnel, glow,
        car, detail, lamp, bank, bump, highlight, tint, sheen, wire_scale, padding, layer, layer_rise, layer_scale, layer_offset, finish
    }
);

#[cfg(test)]
#[rustfmt::skip]
crate::shader_check::wgsl_layout!(
    the_frame_keeps_the_shaders_layout, crate::renderer::SHADER, "Frame",
    FrameUniform {
        view_projection, inverse_view_projection, eye, fog_color, fog_range, haze, zenith, sun, ambient,
        diffuse, shadow_matrix, shadow, ground_matrix, ground, shadow_box, ground_box, reflection, wetness,
        enhance, sun_matrices, sun_shadow, sun_texels, sun_splits, world_matrix, world_shadow, wind, night,
        lamp_matrix, lamps, relight, relight_light, dusk, clouds, skylight, height_fog, car_body, car_probes,
        car_blend, moon,
        occlusion, ground_grid, day_sun, day_sky, moon_disc, cloud_shadow, car_dirt, car_wheels, car_soil, cabin, cabin_seen,
        street_light, street, grass, bounce, parts
    }
);

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_lamp_keeps_the_shaders_layout,
    crate::renderer::SHADER,
    "Lamp",
    LampUniform { position, forward, up, colour }
);

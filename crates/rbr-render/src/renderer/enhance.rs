//! The renderer's options ([`Enhance`]).

/// The renderer's options: what the launcher's presets and options vary (`viewer --enhance` and its other flags). Our
/// lighting, the cabin's light, the soft decals, the flowing water and the anisotropic filtering are always drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Enhance {
    /// A grass field over the ground near the road, streamed about the eye, at its level ([`crate::grass`]; ours, a
    /// proof of concept: not in `all`; `grass` dense, `grass-light` light).
    pub grass: Option<crate::grass::Level>,
    /// Motion blur along each pixel's screen motion ([`crate::motion_blur`]; ours, experimental: not in `all`).
    /// Only with the temporal anti-aliasing.
    pub motion_blur: bool,
    /// The wet roads in wet weather: a film of water and puddles, larger in the ground's low spots, where the
    /// collision surface is road, and the ground about them soaked ([`crate::puddles`]; `wet_plus` in `water.wgsl`;
    /// ours); in damp weather a drying road, a thinner film without puddles. Off, the wet roads have no film or puddles.
    pub wet: bool,
    /// The near roads' relief: a gravel, tarmac or snow material by the collision surface, lit and shifted by its
    /// height ([`crate::relief`], `relief` in `terrain_detail.wgsl`; ours).
    pub relief: bool,
    /// The windscreen seen from inside as glass (ours): its Fresnel loss, a thin dust film and specks lit by the sun,
    /// wiper scratches and dried water spots (`pane` in `glass.wgsl`).
    pub windscreen: bool,
    /// The cockpit's mirrors drawn as mirrors ([`crate::mirrors`]; ours, `viewer --mirrors`, not in
    /// [`Enhance::NAMES`]), at [`Enhance::reflection_rate`] and [`Enhance::reflection_scale`].
    pub mirrors: bool,
    /// How often the dynamic reflections update: the mirrors' and the surroundings cube's face
    /// (`viewer --reflection-rate`, not in [`Enhance::NAMES`]).
    pub reflection_rate: crate::mirrors::Rate,
    /// Their resolution: the mirrors' images, the surroundings cube's side and the wet roads'
    /// trace (`viewer --reflection-res`, not in [`Enhance::NAMES`]).
    pub reflection_scale: ReflectionScale,
    /// The frame's anti-aliasing (`viewer --anti-aliasing`, not in [`Enhance::NAMES`]).
    pub anti_aliasing: AntiAliasing,
    /// The screen-space reflections on the wet roads and the water (`viewer --reflections`, not in
    /// [`Enhance::NAMES`]).
    pub reflections: Reflections,
    /// How much detail the additions draw at (`viewer --detail`, not in [`Enhance::NAMES`]).
    pub detail: Detail,
    /// The cockpit interior's light (`viewer --cockpit-lighting`, not in [`Enhance::NAMES`]).
    pub cockpit_lighting: CockpitLighting,
    /// What `viewer --debug-view` draws on the cabin's interior-set faces in the in-car view
    /// (`cabin.wgsl` `cabin_debug`): one term of the cabin's light instead of the shaded colour, passed through
    /// the post pass unexposed and untonemapped. Presentation only; off by default, not in [`Enhance::NAMES`].
    pub debug_view: DebugView,
    /// The tone curve on each channel alone, the colours' hue skewed in the shoulder (`viewer --tone channel`; the
    /// default holds the hue there, `TONE_HUE` in `post.wgsl`). A comparison, not in [`Enhance::NAMES`].
    pub channel_tone: bool,
}

/// The cockpit interior's light: [`CockpitLighting::High`], the car's shadow on it soft, or [`CockpitLighting::Low`],
/// that shadow in one tap (`CABIN_LOW` in `cabin.wgsl`): its sun patches' edges harder, for weak GPUs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CockpitLighting {
    Low,
    #[default]
    High,
}

impl CockpitLighting {
    /// The choices offered, in the launcher's order.
    pub const ALL: [CockpitLighting; 2] = [CockpitLighting::Low, CockpitLighting::High];

    /// `low` or `high`.
    pub fn parse(text: &str) -> Option<CockpitLighting> {
        CockpitLighting::ALL.into_iter().find(|c| c.name() == text)
    }

    /// Its [`CockpitLighting::parse`] name.
    pub fn name(self) -> &'static str {
        match self {
            CockpitLighting::Low => "low",
            CockpitLighting::High => "high",
        }
    }
}

/// How much detail the additions draw at: [`Detail::High`], the frame as tuned, [`Detail::Ultra`], finer and
/// costlier for strong GPUs, or [`Detail::Low`], the same passes with smaller numbers for weak GPUs (the sun's maps
/// at half the texels, fewer steps in the clouds' march and the ambient occlusion: [`Detail::low`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Detail {
    Low,
    #[default]
    High,
    Ultra,
}

impl Detail {
    /// The choices offered, in the launcher's order.
    pub const ALL: [Detail; 3] = [Detail::Low, Detail::High, Detail::Ultra];

    /// Whether it is [`Detail::Low`], as the shaders' `LOW_DETAIL` constant.
    pub(crate) fn low(self) -> f64 {
        f64::from(u8::from(self == Detail::Low))
    }

    /// `low`, `high` or `ultra`.
    pub fn parse(text: &str) -> Option<Detail> {
        Detail::ALL.into_iter().find(|d| d.name() == text)
    }

    /// Its [`Detail::parse`] name.
    pub fn name(self) -> &'static str {
        match self {
            Detail::Low => "low",
            Detail::High => "high",
            Detail::Ultra => "ultra",
        }
    }
}

/// The dynamic reflections' resolution ([`Enhance::reflection_scale`]), percent of the full one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReflectionScale {
    #[default]
    Half,
    ThreeQuarters,
    Full,
}

impl ReflectionScale {
    /// The choices offered, in the launcher's order.
    pub const ALL: [ReflectionScale; 3] =
        [ReflectionScale::Half, ReflectionScale::ThreeQuarters, ReflectionScale::Full];

    /// `50`, `75` or `100`.
    pub fn parse(text: &str) -> Option<ReflectionScale> {
        ReflectionScale::ALL.into_iter().find(|s| s.name() == text)
    }

    /// Its [`ReflectionScale::parse`] name.
    pub fn name(self) -> &'static str {
        match self {
            ReflectionScale::Half => "50",
            ReflectionScale::ThreeQuarters => "75",
            ReflectionScale::Full => "100",
        }
    }

    /// The share of the full resolution.
    pub fn fraction(self) -> f32 {
        match self {
            ReflectionScale::Half => 0.5,
            ReflectionScale::ThreeQuarters => 0.75,
            ReflectionScale::Full => 1.0,
        }
    }
}

/// The screen-space reflections ([`ScreenReflection`](super::reflection::ScreenReflection)): high (4 rays a pixel,
/// 64 steps a ray), medium (2 and 48), low (1 and 32, grainier), or off for the reflection probes and the sky alone.
/// The costliest pass in the wet: 5 to 6.5 ms at 1080p where a road fills the view at high (2026-10-26).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reflections {
    #[default]
    High,
    Medium,
    Low,
    Off,
}

impl Reflections {
    /// The choices offered, in the launcher's order.
    pub const ALL: [Reflections; 4] = [Reflections::High, Reflections::Medium, Reflections::Low, Reflections::Off];

    /// `high`, `medium`, `low` or `off`.
    pub fn parse(text: &str) -> Option<Reflections> {
        Reflections::ALL.into_iter().find(|r| r.name() == text)
    }

    /// Its [`Reflections::parse`] name.
    pub fn name(self) -> &'static str {
        match self {
            Reflections::High => "high",
            Reflections::Medium => "medium",
            Reflections::Low => "low",
            Reflections::Off => "off",
        }
    }

    /// The rays a pixel and the depth pyramid's cells each visits at most (`SSR_RAYS` in `shader.wgsl`,
    /// `SSR_ITERATIONS` in `ssr.wgsl`); none when off.
    pub fn rays(self) -> Option<[u32; 2]> {
        match self {
            Reflections::High => Some([4, 64]),
            Reflections::Medium => Some([2, 48]),
            Reflections::Low => Some([1, 32]),
            Reflections::Off => None,
        }
    }
}

/// The frame's anti-aliasing: temporal, or one sample a pixel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AntiAliasing {
    /// One sample a pixel, jittered from frame to frame and gathered over the frames ([`crate::taa`]; ours): soft
    /// edges, the cut-outs' included, at about the cost of [`AntiAliasing::Off`].
    #[default]
    Taa,
    /// One sample a pixel, the cut-outs alpha-tested as in 1.02: cheaper, with jagged edges.
    Off,
}

impl AntiAliasing {
    /// The choices offered, in the launcher's order.
    pub const ALL: [AntiAliasing; 2] = [AntiAliasing::Taa, AntiAliasing::Off];

    /// `taa` or `off`.
    pub fn parse(text: &str) -> Option<AntiAliasing> {
        AntiAliasing::ALL.into_iter().find(|a| a.name() == text)
    }

    /// Its [`AntiAliasing::parse`] name.
    pub fn name(self) -> &'static str {
        match self {
            AntiAliasing::Taa => "taa",
            AntiAliasing::Off => "off",
        }
    }
}

/// What `viewer --debug-view` draws on the cabin's interior-set faces in the in-car view where `cabin_day_lit`
/// runs: one term of the cabin's light instead of the shaded colour, as a display grey past the exposure and the
/// tone curve (`cabin.wgsl` `cabin_debug`, passed through in `post.wgsl`). Presentation only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DebugView {
    /// The shaded colour, as without the flag.
    #[default]
    Off,
    /// The vertex's open sky share, `1 - v.specular.z`.
    Sky,
    /// The per-vertex near openness, `1 - v.sky.z` (`car::cabin::NEAR`).
    Near,
    /// The screen-space contact shading the cabin reads (`cabin_contact`).
    Contact,
    /// The cabin's irradiance, as a luminance mapped so a face lit like open sky reads mid-grey.
    Light,
    /// The albedo a face shades with (`cabin_albedo`), its luminance.
    Albedo,
    /// The sun on a face past the glass and the shadows (`cabin_sun`): what of `Light` is a sun patch.
    Sun,
}

impl DebugView {
    /// The `--debug-view` modes, [`DebugView`] without [`DebugView::Off`].
    pub const MODES: [&'static str; 6] =
        ["cabin-sky", "cabin-near", "cabin-contact", "cabin-light", "cabin-albedo", "cabin-sun"];

    /// The mode `text` names, `None` without one.
    pub fn parse(text: &str) -> Option<DebugView> {
        Some(match text {
            "cabin-sky" => DebugView::Sky,
            "cabin-near" => DebugView::Near,
            "cabin-contact" => DebugView::Contact,
            "cabin-light" => DebugView::Light,
            "cabin-albedo" => DebugView::Albedo,
            "cabin-sun" => DebugView::Sun,
            _ => return None,
        })
    }

    /// `DEBUG_VIEW` in `cabin.wgsl` and `post.wgsl`: 0 off, else the mode's number.
    pub(crate) fn code(self) -> u32 {
        self as u32
    }
}

impl Enhance {
    pub const NAMES: [&str; 6] = ["blur", "grass", "grass-light", "relief", "wet", "windscreen"];

    /// A comma-separated list of [`Enhance::NAMES`], or `all` (every one but the grass and `blur`). Removed names, of
    /// additions always drawn now (our lighting, the cabin's light, the soft decals, the flowing water, the
    /// anisotropic filtering, the soft car shadow, our tyre marks, the particles, the volumetric fog), are taken and
    /// ignored, so that old replays' command lines still load.
    pub fn parse(list: &str) -> Option<Enhance> {
        let mut enhance = Enhance::default();
        for name in list.split(',') {
            match name {
                "all" => enhance = Enhance { relief: true, wet: true, windscreen: true, ..enhance },
                "blur" => enhance.motion_blur = true,
                "grass" => enhance.grass = Some(crate::grass::Level::Dense),
                "grass-light" => enhance.grass = Some(crate::grass::Level::Light),
                "relief" => enhance.relief = true,
                "wet" => enhance.wet = true,
                "windscreen" => enhance.windscreen = true,
                // Removed switches, still in old replays' saved commands.
                "anisotropy" | "cabin" | "contact" | "decals" | "lighting" | "marks" | "particles" | "volumetrics"
                | "water" => {}
                _ => return None,
            }
        }
        Some(enhance)
    }
}

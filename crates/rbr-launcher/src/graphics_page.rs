//! The Graphics page: the renderer's quality, the render scale, the motion blur and the upscaled textures.

use egui::ComboBox;
use rbr_render::mirrors::Rate;
use rbr_render::options::{named, Args};
use rbr_render::renderer::{AntiAliasing, CockpitLighting, Detail, Enhance, ReflectionScale, Reflections};

use crate::kit;
use crate::pages::{combo, Choice};
use crate::responsive;
use crate::settings::keys::{choice, on_off, on_off_word, text, Keys, Line};
use crate::settings_page::label_cell;
use crate::Form;

/// The page's choices: the presets' ([`Quality`]), then what those leave alone. The renderer's additions (`viewer --enhance`), the wet roads (`--enhance wet` and
/// `--reflections`), the detail (`--detail`), the cockpit's light (`--cockpit-lighting`), the mirrors (`--mirrors`) and how often and how sharp the reflections
/// update (`--reflection-rate`, `--reflection-res`). Each is kept under its own key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Graphics {
    pub grass: Grass,
    /// The windscreen as glass from inside (`windscreen`).
    pub windscreen: bool,
    /// The near roads' relief (`relief`).
    pub relief: bool,
    pub wet_roads: WetRoads,
    pub detail: Detail,
    pub cockpit_lighting: CockpitLighting,
    pub mirrors: bool,
    /// How often the dynamic reflections update (`--reflection-rate`).
    pub reflection_rate: Rate,
    /// Their resolution (`--reflection-res`).
    pub reflection_scale: ReflectionScale,
    /// The motion blur (`blur`): a taste, off unless asked for.
    pub motion_blur: bool,
    /// The render scale, percent, one of [`RENDER_SCALES`].
    pub render_scale: u32,
    /// The frame's anti-aliasing (`--anti-aliasing`), off only at a full render scale ([`RENDER_CHOICES`]).
    pub anti_aliasing: AntiAliasing,
    /// The car's and the stage's textures upscaled (`--upscale-textures`), where the upscaler is installed.
    pub upscale_textures: bool,
}

impl Graphics {
    pub fn read(&self, keys: &Keys) -> Self {
        // `mirrors` was a rate too, before the reflections had their own keys: on, at that one. Its `off` is the
        // mirrors', not the reflections'.
        let mirrors = |word: &str| match word {
            "off" => Some(false),
            "on" => Some(true),
            _ => named(&Rate::ALL, Rate::name, word).map(|_| true),
        };
        let rate = |key| keys.one_of(key, &Rate::ALL, Rate::name);
        let mirrors_rate = || rate("mirrors").filter(|rate| !rate.off());
        Graphics {
            grass: keys.choice("grass").unwrap_or(self.grass),
            windscreen: keys.on_off("windscreen").unwrap_or(self.windscreen),
            relief: keys.on_off("road_relief").unwrap_or(self.relief),
            wet_roads: keys.choice("wet_roads").unwrap_or(self.wet_roads),
            detail: keys.choice("detail").unwrap_or(self.detail),
            cockpit_lighting: keys.choice("cockpit_lighting").unwrap_or(self.cockpit_lighting),
            mirrors: keys.parsed("mirrors", mirrors).unwrap_or(self.mirrors),
            reflection_rate: rate("reflection_updates").or_else(mirrors_rate).unwrap_or(self.reflection_rate),
            reflection_scale: keys
                .one_of("reflection_resolution", &ReflectionScale::ALL, ReflectionScale::name)
                .unwrap_or(self.reflection_scale),
            motion_blur: keys.on_off("motion_blur").unwrap_or(self.motion_blur),
            render_scale: keys.offered("render_scale", &RENDER_SCALES).unwrap_or(self.render_scale),
            anti_aliasing: keys
                .one_of("anti_aliasing", &AntiAliasing::ALL, AntiAliasing::name)
                .unwrap_or(self.anti_aliasing),
            upscale_textures: keys.on_off("upscale_textures").unwrap_or(self.upscale_textures),
        }
    }

    /// The viewer's flags for the additions, the frame and the reflections. The anti-aliasing goes off only at full
    /// size: below it the temporal one must upscale.
    pub fn args(&self) -> [Args; 3] {
        let additions = self.enhance_list();
        let full = self.render_scale == 100;
        [
            Args::default().value("--enhance", (!additions.is_empty()).then_some(additions)),
            Args::default()
                .value("--render-scale", (!full).then(|| f64::from(self.render_scale) / 100.0))
                .value("--anti-aliasing", (full && self.anti_aliasing == AntiAliasing::Off).then_some("off"))
                .changed("--reflections", self.wet_roads.reflections(), Reflections::name)
                .changed("--detail", self.detail, Detail::name)
                .changed("--cockpit-lighting", self.cockpit_lighting, CockpitLighting::name),
            Args::default()
                .value("--mirrors", Some(on_off_word(self.mirrors)))
                .value("--reflection-rate", Some(self.reflection_rate.name()))
                .value("--reflection-res", Some(self.reflection_scale.name())),
        ]
    }

    /// The `viewer --enhance` list of the additions that are on (empty with none).
    fn enhance_list(&self) -> String {
        let on = |name: &str| match name {
            "blur" => self.motion_blur,
            "grass" => self.grass == Grass::Dense,
            "grass-light" => self.grass == Grass::Light,
            "relief" => self.relief,
            "windscreen" => self.windscreen,
            "wet" => self.wet_roads != WetRoads::Off,
            _ => false,
        };
        Enhance::NAMES.into_iter().filter(|name| on(name)).collect::<Vec<_>>().join(",")
    }

    /// The frame's, the reflections' and the additions'.
    pub fn lines(&self) -> [Vec<Line>; 3] {
        [
            vec![
                ("render_scale", text(self.render_scale)),
                ("anti_aliasing", text(self.anti_aliasing.name())),
                ("wet_roads", choice(self.wet_roads)),
                ("detail", choice(self.detail)),
                ("cockpit_lighting", choice(self.cockpit_lighting)),
                ("upscale_textures", on_off(self.upscale_textures)),
            ],
            vec![
                ("mirrors", on_off(self.mirrors)),
                ("reflection_updates", text(self.reflection_rate.name())),
                ("reflection_resolution", text(self.reflection_scale.name())),
            ],
            vec![
                ("grass", choice(self.grass)),
                ("windscreen", on_off(self.windscreen)),
                ("motion_blur", on_off(self.motion_blur)),
                ("road_relief", on_off(self.relief)),
            ],
        ]
    }
}

/// A new install's choices: the Ultra preset.
pub const DEFAULT_GRAPHICS: Graphics = Quality::Ultra.graphics();

impl Default for Graphics {
    /// A new install's choices.
    fn default() -> Self {
        DEFAULT_GRAPHICS
    }
}

/// Our grass by the road (`--enhance grass-light` or `grass`, [`rbr_render::grass::Level`]): none, light (half the
/// clumps, to 100 m) or dense (all of them, to 300 m).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grass {
    Off,
    Light,
    Dense,
}

impl Choice for Grass {
    const ALL: &[Self] = &[Grass::Dense, Grass::Light, Grass::Off];
    fn name(self) -> &'static str {
        match self {
            Grass::Off => "off",
            Grass::Light => "light",
            Grass::Dense => "dense",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Grass::Off => "Off",
            Grass::Light => "Light",
            Grass::Dense => "Dense",
        }
    }
}

/// The wet roads: as in 1.02, or our film and puddles (`--enhance wet`) reflecting the baked stage and sky (low), and
/// the scenery on screen too, on the wet roads and the water (medium and high, `--reflections`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WetRoads {
    Off,
    Low,
    Medium,
    High,
}

impl WetRoads {
    /// The choices offered, in the launcher's order.
    pub const ALL: [WetRoads; 4] = [WetRoads::High, WetRoads::Medium, WetRoads::Low, WetRoads::Off];

    /// The viewer's screen-space reflections for it.
    pub fn reflections(self) -> Reflections {
        match self {
            WetRoads::Off | WetRoads::Low => Reflections::Off,
            WetRoads::Medium => Reflections::Medium,
            WetRoads::High => Reflections::High,
        }
    }
}

impl Choice for WetRoads {
    const ALL: &[Self] = &WetRoads::ALL;
    fn name(self) -> &'static str {
        match self {
            WetRoads::Off => "off",
            WetRoads::Low => "low",
            WetRoads::Medium => "medium",
            WetRoads::High => "high",
        }
    }
    fn label(self) -> &'static str {
        match self {
            WetRoads::Off => "Off",
            WetRoads::Low => "Low",
            WetRoads::Medium => "Medium",
            WetRoads::High => "High",
        }
    }
}

impl Choice for Detail {
    const ALL: &[Self] = &Detail::ALL;
    fn name(self) -> &'static str {
        Detail::name(self)
    }
    fn label(self) -> &'static str {
        match self {
            Detail::Low => "Low",
            Detail::High => "Normal",
            Detail::Ultra => "Sharper shadows",
        }
    }
}

impl Choice for CockpitLighting {
    const ALL: &[Self] = &CockpitLighting::ALL;
    fn name(self) -> &'static str {
        CockpitLighting::name(self)
    }
    fn label(self) -> &'static str {
        match self {
            CockpitLighting::Low => "Low",
            CockpitLighting::High => "High",
        }
    }
}

/// The Quality section's presets (their cost: `notes/renderer.md` "Cost on an M3 Pro").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Our lighting at low detail ([`Detail::Low`]) and the cockpit's light low, without grass, the roads' relief, the wet roads, the windscreen's glass, the
    /// mirrors or the live reflections ([`Rate::OFF`]: the car reflects the probes baked at load).
    Low,
    /// Our lighting, light grass and every addition but the windscreen's glass; the wet roads without the scenery's
    /// reflections, the reflections updated every third frame at half size, the cockpit's light low.
    Medium,
    High,
    /// High with the Ultra detail and dense grass.
    Ultra,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra];

    /// Starting preset for a new install by GPU adapter type (`wgpu::DeviceType`): discrete GPUs start on High,
    /// integrated GPUs on Medium (M3 Pro hits 50–80 fps at 1080p Medium; users can drop to Low or raise to High/Ultra),
    /// and software/unknown adapters on Low.
    pub const fn for_device(device_type: wgpu::DeviceType) -> Quality {
        match device_type {
            wgpu::DeviceType::DiscreteGpu => Quality::High,
            wgpu::DeviceType::IntegratedGpu => Quality::Medium,
            wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Cpu | wgpu::DeviceType::Other => Quality::Low,
        }
    }

    /// Its choices.
    pub const fn graphics(self) -> Graphics {
        let high = Graphics {
            grass: Grass::Light,
            windscreen: true,
            relief: true,
            wet_roads: WetRoads::High,
            detail: Detail::High,
            cockpit_lighting: CockpitLighting::High,
            mirrors: true,
            reflection_rate: Rate::ALL[1],
            reflection_scale: ReflectionScale::ThreeQuarters,
            motion_blur: false,
            render_scale: 100,
            anti_aliasing: AntiAliasing::Taa,
            upscale_textures: false,
        };
        match self {
            Quality::Low => Graphics {
                detail: Detail::Low,
                cockpit_lighting: CockpitLighting::Low,
                grass: Grass::Off,
                windscreen: false,
                relief: false,
                wet_roads: WetRoads::Off,
                mirrors: false,
                reflection_rate: Rate::OFF,
                reflection_scale: ReflectionScale::Half,
                ..high
            },
            Quality::Medium => Graphics {
                windscreen: false,
                wet_roads: WetRoads::Low,
                cockpit_lighting: CockpitLighting::Low,
                reflection_rate: Rate::ALL[2],
                reflection_scale: ReflectionScale::Half,
                ..high
            },
            Quality::High => high,
            Quality::Ultra => Graphics {
                detail: Detail::Ultra,
                grass: Grass::Dense,
                reflection_rate: Rate::ALL[0],
                reflection_scale: ReflectionScale::Full,
                ..high
            },
        }
    }

    /// Its choices over `kept`, whose own stay where no preset has one.
    pub const fn over(self, kept: Graphics) -> Graphics {
        let Graphics { motion_blur, render_scale, anti_aliasing, upscale_textures, .. } = kept;
        Graphics { motion_blur, render_scale, anti_aliasing, upscale_textures, ..self.graphics() }
    }

    /// Whether `keys` set any of a preset's choices: Low and Ultra share none, so one that is set changes either.
    pub fn saved(keys: &Keys) -> bool {
        [Quality::Low, Quality::Ultra].iter().any(|q| Quality::of(q.graphics().read(keys)) != Some(*q))
    }

    /// The preset `graphics` are, if any.
    pub fn of(graphics: Graphics) -> Option<Quality> {
        Quality::ALL.into_iter().find(|q| q.over(graphics) == graphics)
    }

    fn label(self) -> &'static str {
        match self {
            Quality::Low => "Low",
            Quality::Medium => "Medium",
            Quality::High => "High",
            Quality::Ultra => "Ultra",
        }
    }
}

/// The render scales the Graphics page offers, percent of the window's width and height (`viewer --render-scale`): below
/// 100 the frame is drawn smaller and the temporal anti-aliasing upscales it, for
/// high refresh rates at 1440p and above. 100, the first, is the default.
pub const RENDER_SCALES: [u32; 5] = [100, 87, 75, 67, 50];

/// The render scale dropdown's choices: each scale with its anti-aliasing (`viewer --anti-aliasing`). Below 100
/// the temporal anti-aliasing must stay on to upscale; at 100 it either resolves the jittered frame or draws each
/// pixel as it is.
pub const RENDER_CHOICES: [(u32, AntiAliasing); 6] = [
    (100, AntiAliasing::Taa),
    (100, AntiAliasing::Off),
    (87, AntiAliasing::Taa),
    (75, AntiAliasing::Taa),
    (67, AntiAliasing::Taa),
    (50, AntiAliasing::Taa),
];

/// A render scale choice's label.
fn scale_label((percent, anti_aliasing): (u32, AntiAliasing)) -> String {
    match (percent, anti_aliasing) {
        (100, AntiAliasing::Taa) => "100% (TAA)".into(),
        (100, AntiAliasing::Off) => "100% (no TAA)".into(),
        (percent, _) => format!("{percent}%"),
    }
}

/// A reflection rate's label.
fn rate_label(rate: Rate) -> &'static str {
    match rate.every() {
        0 => "Off",
        1 => "Every frame",
        2 => "Every 2nd frame",
        _ => "Every 3rd frame",
    }
}

/// A reflection resolution's label.
fn reflection_scale_label(scale: ReflectionScale) -> &'static str {
    match scale {
        ReflectionScale::Half => "50 %",
        ReflectionScale::ThreeQuarters => "75 %",
        ReflectionScale::Full => "100 %",
    }
}

impl Form {
    /// The Graphics page: the renderer's quality and its presets on the left, what they leave alone on the right.
    pub fn graphics_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("graphics").auto_shrink([false, false]).show(ui, |ui| {
            kit::body(ui, |ui| {
                responsive::stacks(ui, responsive::PANE, |ui, group| match group {
                    0 => self.quality(ui),
                    _ => self.rendering(ui),
                });
            })
        });
    }

    /// The Rendering group, which the presets leave alone: the render scale, the motion blur and the upscaled textures.
    fn rendering(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Rendering", None);
        let can_upscale = crate::upscaler::available();
        kit::panel(ui, |rows| {
            let tip = "Draws the 3D view at this share of the window's size, which the temporal anti-aliasing \
                       upscales to it over the frames: faster, for high refresh rates at 1440p and above; the lower, \
                       the softer, and fast-moving edges grow rougher. 100% (no TAA) draws each pixel as it is: the \
                       sharpest stills and cheapest frames, but jagged edges, shimmering cut-outs and no motion blur";
            let mut choice = (self.graphics.render_scale, self.graphics.anti_aliasing);
            rows.row("Render scale", |ui| {
                combo(ui, "render scale", None, &mut choice, &RENDER_CHOICES, scale_label).on_hover_text(tip);
            });
            (self.graphics.render_scale, self.graphics.anti_aliasing) = choice;

            let tip = "Blurs what moves across the screen over a 1/120 s shutter: the road and the verges at speed, \
                       the scenery in a fast turn of the view. The car and the cockpit stay sharp. About 0.1 ms a \
                       frame at 1080p, 0.4 ms at 4K. The presets leave it as it is";
            let taa = self.graphics.anti_aliasing == AntiAliasing::Taa;
            rows.disabled_if(!taa, |rows| {
                rows.switch_row("Motion blur at speed", None, &mut self.graphics.motion_blur).on_hover_text(tip)
            })
            .on_disabled_hover_text(
                "Needs the temporal anti-aliasing (render scale 100% (TAA)): without its \
                                       history there is nothing to gather",
            );

            let tip = if self.upscaler {
                "Upscales the car's and the stage's textures 4x (to at most 4096 texels a side), so the bonnet, the \
                 livery, the cockpit, the gravel and the signs stay sharp up close. The first drive with \
                 a car or on a stage waits while they are made; then they are kept and load at once"
            } else if can_upscale {
                "Needs the upscaler, about 50 MB: Download upscaler… gets it"
            } else {
                "Needs the upscaler, which Real-ESRGAN does not build for this platform"
            };
            if self.upscaler {
                rows.switch_row("Upscaled textures", None, &mut self.graphics.upscale_textures).on_hover_text(tip);
                if self.upscaler_cache_shown() {
                    rows.full(|ui| ui.horizontal_wrapped(|ui| self.upscaler_cache_ui(ui)).inner);
                }
            } else if can_upscale {
                rows.full(|ui| {
                    label_cell(ui, 130.0, "Upscaled textures").on_hover_text(tip);
                    ui.vertical(|ui| self.upscaler_download_ui(ui));
                });
            } else {
                rows.disabled_if(true, |rows| {
                    rows.switch_row(
                        "Upscaled textures",
                        Some("Not available on this platform"),
                        &mut self.graphics.upscale_textures,
                    )
                    .on_disabled_hover_text(tip)
                });
            }
        });
    }

    /// The Quality section: the presets, then each choice with its tip on hover.
    fn quality(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Quality", None);
        let g = &mut self.graphics;
        kit::panel(ui, |rows| {
            let tip = "Sets the choices below. Low: the sky, sun and shadows at low detail, cockpit lighting low, no live reflections, nothing else. Medium: all but Windscreen, with light grass, \
                       wet roads at low, cockpit lighting low, the reflections every third frame at 50 %. High: all but Sharper shadows, \
                       with light grass, the reflections every 2nd frame at 75 %. Ultra: all, with dense grass, \
                       the reflections every frame at 100 %. The choices under Rendering stay \
                       as they are";
            rows.row("Preset", |ui| {
                ComboBox::from_id_salt("preset")
                    .selected_text(Quality::of(*g).map_or("Custom", Quality::label))
                    .show_ui(ui, |ui| {
                        for preset in Quality::ALL {
                            if ui.selectable_label(Quality::of(*g) == Some(preset), preset.label()).clicked() {
                                *g = preset.over(*g);
                            }
                        }
                    })
                    .response
                    .on_hover_text(tip);
            });

            let tip = "In wet weather, a film of water and puddles on the roads, the ground about them soaked. Low: \
                       they reflect the stage's baked reflections and the sky. Medium and High: also the scenery on \
                       screen, on the wet roads and on rivers and lakes, Medium grainier. Off: the game's wet roads. \
                       Each step up costs more frame time in the rain";
            rows.row("Wet roads", |ui| {
                combo(ui, "wet roads", None, &mut g.wet_roads, &WetRoads::ALL, WetRoads::label).on_hover_text(tip);
            });

            let tip = "Stones, grain and snow lumps on the road near the car, by its surface: lit by the sun and the \
                       headlights, the stones hiding the gaps behind them. About 0.1 ms a frame at 1080p";
            rows.switch_row("Road surface relief", None, &mut g.relief).on_hover_text(tip);

            let tip = "In the cockpit: the windscreen as real glass, a faint dust film and specks the sun lights up, \
                       wiper scratches and dried water spots. A fraction of a millisecond a frame";
            rows.switch_row("Windscreen glass effects", None, &mut g.windscreen).on_hover_text(tip);

            let tip = "A field of grass blades over the grassy ground within 40 m of the road, swaying in the wind, \
                       made on the graphics card every frame. Light: half the blades, as thick to about 40 m of the \
                       camera and fading out by 100 m; about 0.2 GB of video memory. Dense: all of them, as thick to \
                       about 200 m and fading out by 300 m; about 0.25 GB. Costly, Dense the most";
            rows.row("Grass by the road", |ui| {
                combo(ui, "grass", None, &mut g.grass, Grass::ALL, Grass::label).on_hover_text(tip);
            });

            let tip = "How fine the sky, sun and shadows are drawn. Low, for weak GPUs: softer sun shadows (half the \
                       texels) and fewer steps in the clouds and the ambient occlusion. Sharper shadows, for strong \
                       GPUs: sun shadows at twice the texels (sharper shadows of posts, cables and trunks), some more \
                       frame time, and video memory on long stages";
            rows.row("Lighting detail", |ui| {
                combo(ui, "detail", None, &mut g.detail, &Detail::ALL, Detail::label).on_hover_text(tip);
            });

            let tip = "The car's own shadow inside the cockpit: the sun patches through the windows. High: their edges \
                       soft. Low, for weak GPUs: harder, slightly stepped edges, most seen with a low sun. About 0.25 ms \
                       a frame at 1080p on a weak GPU, only in the cockpit view";
            rows.row("Cockpit lighting", |ui| {
                combo(
                    ui,
                    "cockpit lighting",
                    None,
                    &mut g.cockpit_lighting,
                    &CockpitLighting::ALL,
                    CockpitLighting::label,
                )
                .on_hover_text(tip);
            });

            let tip = "In the cockpit: the rear-view and door mirrors show the stage, the car and the cars behind. \
                       Costly in the rain, which they draw too. Off: they only reflect the sky. How often and how \
                       sharp: the two choices below";
            rows.switch_row("Mirrors", None, &mut g.mirrors).on_hover_text(tip);

            let tip = "How often the reflections update: the mirrors (each in turn) and the surroundings the car's \
                       paint and glass reflect. Every frame is the smoothest and costs the most. Off: no live reflections, \
                       the car reflects the stage as it was captured at load and the mirrors are off";
            rows.row("Reflection updates", |ui| {
                combo(ui, "reflection updates", None, &mut g.reflection_rate, &Rate::ALL, rate_label)
                    .on_hover_text(tip);
            });

            let tip = "How sharp the reflections are: the mirrors' images, the surroundings in \
                       the car's paint and glass (a cube of 128, 192 or 256 texels), and at 100 % the wet roads' \
                       reflections at full size (50 and 75 %: half). At 100 % the cockpit's bonnet and chrome mirror \
                       the surroundings as the outside view does. Costs frame time and video memory";
            rows.row("Reflection resolution", |ui| {
                combo(
                    ui,
                    "reflection resolution",
                    None,
                    &mut g.reflection_scale,
                    &ReflectionScale::ALL,
                    reflection_scale_label,
                )
                .on_hover_text(tip);
            });
        });
        ui.add_space(4.0);
        kit::hint(
            ui,
            "Our lighting's detail and additions. The stage's own meshes and textures always draw in full; sharp \
             distant textures, soft decals, flowing water, the soft car shadow and realistic tyre marks are always on.",
        );
        // Before the next group when they are one above the other.
        ui.add_space(14.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_enhance_list_names_what_the_viewer_takes() {
        assert_eq!(Quality::Low.graphics().enhance_list(), "");
        assert_eq!(DEFAULT_GRAPHICS.enhance_list(), "grass,relief,wet,windscreen");
        // Ultra is every addition.
        assert_eq!(Enhance::parse(&Quality::Ultra.graphics().enhance_list()), Enhance::parse("all,grass"));
        for preset in Quality::ALL {
            assert_eq!(Quality::of(preset.graphics()), Some(preset));
        }
        assert_eq!(Quality::of(Graphics { grass: Grass::Off, ..DEFAULT_GRAPHICS }), None);
        // The motion blur is off until asked for, and no preset's business.
        let blurred = Graphics { motion_blur: true, ..Quality::Low.graphics() };
        assert_eq!(blurred.enhance_list(), "blur");
        assert_eq!(Quality::of(blurred), Some(Quality::Low));
        assert!(Quality::High.over(blurred).motion_blur);
        assert_eq!(Quality::for_device(wgpu::DeviceType::DiscreteGpu), Quality::High);
        assert_eq!(Quality::for_device(wgpu::DeviceType::IntegratedGpu), Quality::Medium);
        assert_eq!(Quality::for_device(wgpu::DeviceType::Cpu), Quality::Low);
        assert_eq!(Quality::for_device(wgpu::DeviceType::VirtualGpu), Quality::Low);
        assert_eq!(Quality::for_device(wgpu::DeviceType::Other), Quality::Low);
    }

    #[test]
    fn the_frame_is_whole_and_anti_aliased_unless_chosen() {
        let args = |render_scale, anti_aliasing| {
            let [_, args, _] = Graphics { render_scale, anti_aliasing, ..Quality::High.graphics() }.args();
            args.0.join(" ")
        };
        assert_eq!(args(100, AntiAliasing::Taa), "");
        assert_eq!(args(67, AntiAliasing::Taa), "--render-scale 0.67");
        assert_eq!(args(87, AntiAliasing::Taa), "--render-scale 0.87");
        assert_eq!(args(100, AntiAliasing::Off), "--anti-aliasing off");
        assert_eq!(args(75, AntiAliasing::Off), "--render-scale 0.75");
    }
}

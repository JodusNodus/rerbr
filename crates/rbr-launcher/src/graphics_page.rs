//! The Graphics page: the renderer's quality, the render scale, the motion blur and the upscaled textures.

use egui::ComboBox;
use rbr_lang::t;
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
            Grass::Off => t!("common.off"),
            Grass::Light => t!("graphics.grass.light"),
            Grass::Dense => t!("graphics.grass.dense"),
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
            WetRoads::Off => t!("common.off"),
            WetRoads::Low => t!("common.low"),
            WetRoads::Medium => t!("common.medium"),
            WetRoads::High => t!("common.high"),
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
            Detail::Low => t!("common.low"),
            Detail::High => t!("graphics.detail.normal"),
            Detail::Ultra => t!("graphics.detail.sharper_shadows"),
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
            CockpitLighting::Low => t!("common.low"),
            CockpitLighting::High => t!("common.high"),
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
            Quality::Low => t!("common.low"),
            Quality::Medium => t!("common.medium"),
            Quality::High => t!("common.high"),
            Quality::Ultra => t!("graphics.preset.ultra"),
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
        (100, AntiAliasing::Taa) => t!("graphics.scale_taa").into(),
        (100, AntiAliasing::Off) => t!("graphics.scale_no_taa").into(),
        (percent, _) => format!("{percent}%"),
    }
}

/// A reflection rate's label.
fn rate_label(rate: Rate) -> &'static str {
    match rate.every() {
        0 => t!("common.off"),
        1 => t!("graphics.rate.every_frame"),
        2 => t!("graphics.rate.every_2nd"),
        _ => t!("graphics.rate.every_3rd"),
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
        kit::group_label(ui, t!("graphics.rendering"), None);
        let can_upscale = crate::upscaler::available();
        kit::panel(ui, |rows| {
            let tip = t!("graphics.render_scale_tip");
            let mut choice = (self.graphics.render_scale, self.graphics.anti_aliasing);
            rows.row(t!("graphics.render_scale"), |ui| {
                combo(ui, "render scale", None, &mut choice, &RENDER_CHOICES, scale_label).on_hover_text(tip);
            });
            (self.graphics.render_scale, self.graphics.anti_aliasing) = choice;

            let tip = t!("graphics.motion_blur_tip");
            let taa = self.graphics.anti_aliasing == AntiAliasing::Taa;
            rows.disabled_if(!taa, |rows| {
                rows.switch_row(t!("graphics.motion_blur"), None, &mut self.graphics.motion_blur).on_hover_text(tip)
            })
            .on_disabled_hover_text(t!("graphics.motion_blur_needs_taa"));

            let tip = if self.upscaler {
                t!("graphics.upscaler_tip")
            } else if can_upscale {
                t!("graphics.upscaler_needed")
            } else {
                t!("graphics.upscaler_not_built")
            };
            if self.upscaler {
                rows.switch_row(t!("graphics.upscaled_textures"), None, &mut self.graphics.upscale_textures)
                    .on_hover_text(tip);
                if self.upscaler_cache_shown() {
                    rows.full(|ui| ui.horizontal_wrapped(|ui| self.upscaler_cache_ui(ui)).inner);
                }
            } else if can_upscale {
                rows.full(|ui| {
                    label_cell(ui, 130.0, t!("graphics.upscaled_textures")).on_hover_text(tip);
                    ui.vertical(|ui| self.upscaler_download_ui(ui));
                });
            } else {
                rows.disabled_if(true, |rows| {
                    rows.switch_row(
                        t!("graphics.upscaled_textures"),
                        Some(t!("graphics.not_available")),
                        &mut self.graphics.upscale_textures,
                    )
                    .on_disabled_hover_text(tip)
                });
            }
        });
    }

    /// The Quality section: the presets, then each choice with its tip on hover.
    fn quality(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, t!("graphics.quality"), None);
        let g = &mut self.graphics;
        kit::panel(ui, |rows| {
            let tip = t!("graphics.preset.tip");
            rows.row(t!("graphics.preset.title"), |ui| {
                ComboBox::from_id_salt("preset")
                    .selected_text(Quality::of(*g).map_or(t!("common.custom"), Quality::label))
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

            let tip = t!("graphics.wet_roads_tip");
            rows.row(t!("graphics.wet_roads"), |ui| {
                combo(ui, "wet roads", None, &mut g.wet_roads, &WetRoads::ALL, WetRoads::label).on_hover_text(tip);
            });

            let tip = t!("graphics.relief_tip");
            rows.switch_row(t!("graphics.relief"), None, &mut g.relief).on_hover_text(tip);

            let tip = t!("graphics.windscreen_tip");
            rows.switch_row(t!("graphics.windscreen"), None, &mut g.windscreen).on_hover_text(tip);

            let tip = t!("graphics.grass.tip");
            rows.row(t!("graphics.grass.title"), |ui| {
                combo(ui, "grass", None, &mut g.grass, Grass::ALL, Grass::label).on_hover_text(tip);
            });

            let tip = t!("graphics.detail.tip");
            rows.row(t!("graphics.detail.title"), |ui| {
                combo(ui, "detail", None, &mut g.detail, &Detail::ALL, Detail::label).on_hover_text(tip);
            });

            let tip = t!("graphics.cockpit_lighting_tip");
            rows.row(t!("graphics.cockpit_lighting"), |ui| {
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

            let tip = t!("graphics.mirrors_tip");
            rows.switch_row(t!("graphics.mirrors"), None, &mut g.mirrors).on_hover_text(tip);

            let tip = t!("graphics.reflection_updates_tip");
            rows.row(t!("graphics.reflection_updates"), |ui| {
                combo(ui, "reflection updates", None, &mut g.reflection_rate, &Rate::ALL, rate_label)
                    .on_hover_text(tip);
            });

            let tip = t!("graphics.reflection_resolution_tip");
            rows.row(t!("graphics.reflection_resolution"), |ui| {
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
        kit::hint(ui, t!("graphics.quality_hint"));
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

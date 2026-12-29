//! The Display page's Screen section (ours): what the player drives on, one screen or three like
//! screens side by side, its size and the eye's distance, and whether the in-car views' field of view follows from
//! them ([`Form::matched_fov`]) or is set by hand.
//!
//! As other sims do it (iRacing's monitor setup and its Compute, Le Mans Ultimate's triple tool locking the
//! slider, ACC's view settings), the field of view comes from what the player measures: the diagonal, the radius
//! printed on a curved panel (1800R), and the distance from the eyes to the middle of the screen sitting as they drive.
//! A FOV calculator's inputs (screen size, aspect, distance, single/triple/curved, curve radius, bezel) are the
//! section's rows; the diagram shows the eye and the screens from above, to scale.

use egui::ComboBox;
use rbr_render::coords;
use rbr_render::options::Args;
use rbr_render::triple::{Curved, Rig};

use crate::display_page::slider;
use crate::kit;
use crate::pages::combo;
use crate::settings::keys::{on_off, text, Keys, Line};
use crate::settings_page::note;
use crate::theme::{self, WARN};
use crate::Form;

/// Triple screens (`viewer --triple`): three like screens side by side, the side ones turned towards the player.
/// each screen's diagonal in inches, the frame around each screen's image in millimetres, the eye to the centre screen
/// in centimetres, and the side screens' turn in degrees.
const TRIPLE_DIAGONAL_RANGE: std::ops::RangeInclusive<f32> = 10.0..=65.0;
const TRIPLE_BEZEL_RANGE: std::ops::RangeInclusive<f32> = 0.0..=60.0;
const TRIPLE_DISTANCE_RANGE: std::ops::RangeInclusive<f32> = 30.0..=200.0;
const TRIPLE_ANGLE_RANGE: std::ops::RangeInclusive<f32> = 0.0..=rbr_render::triple::MAX_ANGLE;

/// One flat or curved screen (`viewer --curved`): its diagonal in inches, a curved panel's radius in millimetres (a
/// 1800R's 1800) and the eye to its middle in centimetres.
const SCREEN_DIAGONAL_RANGE: std::ops::RangeInclusive<f32> = 24.0..=65.0;
const SCREEN_RADIUS_RANGE: std::ops::RangeInclusive<f32> = 800.0..=4000.0;
const SCREEN_DISTANCE_RANGE: std::ops::RangeInclusive<f32> = 30.0..=200.0;

/// Millimetres per centimetre per inch: the distance sliders show centimetres or inches, always stored in centimetres.
pub const CM_PER_IN: f32 = 2.54;

/// The curve radii the quick picks offer, millimetres (what the box writes before the R).
pub const QUICK_RADII: [f32; 5] = [1000.0, 1500.0, 1800.0, 2300.0, 3800.0];

/// What the screens are: one flat one, one curved one (`viewer --curved`), or three (`viewer --triple`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screens {
    Single,
    Curved,
    Triple,
}

/// The distance sliders' units (`screen_units`): the values are always stored in centimetres.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ScreenUnits {
    #[default]
    Cm,
    In,
}

impl ScreenUnits {
    /// The `screen_units` key's word.
    pub fn name(self) -> &'static str {
        match self {
            ScreenUnits::Cm => "cm",
            ScreenUnits::In => "in",
        }
    }
}

/// The aspect ratios offered besides Auto (the default): 21:9 is the 3440x1440 panel's 43:18 (shown as 21:9), 24:10
/// the 38" one's.
pub const ASPECTS: [(u32, u32); 8] = [(16, 9), (16, 10), (43, 18), (24, 10), (32, 9), (32, 10), (5, 4), (4, 3)];

/// Parses the `screen_aspect` key's `W:H`.
pub fn parse_aspect(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.split_once(':')?;
    let (w, h): (u32, u32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

/// An aspect's `W:H` as shown: 43:18 as the 21:9 it is sold as.
pub fn aspect_text((w, h): (u32, u32)) -> String {
    match (w, h) {
        (43, 18) => "21:9".to_owned(),
        _ => format!("{w}:{h}"),
    }
}

fn aspect_value((w, h): (u32, u32)) -> f32 {
    w as f32 / h as f32
}

/// The nearest offered aspect to `aspect`: what Auto resolves to.
fn nearest_aspect(aspect: f32) -> (u32, u32) {
    ASPECTS
        .into_iter()
        .min_by(|a, b| {
            let distance = |offered: &(u32, u32)| (aspect_value(*offered) - aspect).abs();
            distance(a).partial_cmp(&distance(b)).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or((16, 9))
}

/// A generic screen filling in the size, aspect and curve: named by those only, never a brand.
pub struct ScreenPreset {
    pub label: &'static str,
    pub diagonal: f32,
    pub aspect: (u32, u32),
    /// The curve's radius, millimetres; none: flat.
    pub radius: Option<f32>,
}

impl ScreenPreset {
    /// Whether the preset is offered for `triple`: the flat 16:9/16:10 ones fitting the triple screens' sizes.
    fn offered(&self, triple: bool) -> bool {
        if !triple {
            return true;
        }
        self.radius.is_none()
            && matches!(self.aspect, (16, 9) | (16, 10))
            && TRIPLE_DIAGONAL_RANGE.contains(&self.diagonal)
    }

    /// Whether the preset is what `diagonal`, `aspect` and the shape (`curved` with `radius`) hold.
    fn matches(&self, diagonal: f32, aspect: Option<(u32, u32)>, curved: bool, radius: f32) -> bool {
        aspect == Some(self.aspect)
            && (diagonal - self.diagonal).abs() < 0.5
            && match self.radius {
                Some(expected) => curved && (radius - expected).abs() < 50.0,
                None => !curved,
            }
    }
}

/// The common screens, by size, aspect and curve only.
pub const PRESETS: [ScreenPreset; 12] = [
    ScreenPreset { label: "24\" 16:9 flat", diagonal: 24.0, aspect: (16, 9), radius: None },
    ScreenPreset { label: "27\" 16:9 flat", diagonal: 27.0, aspect: (16, 9), radius: None },
    ScreenPreset { label: "32\" 16:9 1000R", diagonal: 32.0, aspect: (16, 9), radius: Some(1000.0) },
    ScreenPreset { label: "34\" 21:9 1800R", diagonal: 34.0, aspect: (43, 18), radius: Some(1800.0) },
    ScreenPreset { label: "38\" 24:10 2300R", diagonal: 38.0, aspect: (24, 10), radius: Some(2300.0) },
    ScreenPreset { label: "45\" 21:9 800R", diagonal: 45.0, aspect: (43, 18), radius: Some(800.0) },
    ScreenPreset { label: "49\" 32:9 1000R", diagonal: 49.0, aspect: (32, 9), radius: Some(1000.0) },
    ScreenPreset { label: "49\" 32:9 1800R", diagonal: 49.0, aspect: (32, 9), radius: Some(1800.0) },
    ScreenPreset { label: "57\" 32:9 1000R", diagonal: 57.0, aspect: (32, 9), radius: Some(1000.0) },
    ScreenPreset { label: "42\" TV 16:9 flat", diagonal: 42.0, aspect: (16, 9), radius: None },
    ScreenPreset { label: "48\" TV 16:9 flat", diagonal: 48.0, aspect: (16, 9), radius: None },
    ScreenPreset { label: "55\" TV 16:9 flat", diagonal: 55.0, aspect: (16, 9), radius: None },
];

/// One screen's aspect on a display or window `whole` pixels: all of it with a window a monitor (`per_monitor`),
/// else a third of it.
fn screen_aspect(whole: (u32, u32), per_monitor: bool) -> f32 {
    let aspect = whole.0 as f32 / whole.1.max(1) as f32;
    match per_monitor {
        true => aspect,
        false => aspect / 3.0,
    }
}

/// `degrees` within the viewer's field of view range.
fn in_range(degrees: f32) -> f32 {
    degrees.clamp(*coords::FOV_RANGE_DEGREES.start(), *coords::FOV_RANGE_DEGREES.end())
}

/// What the player drives on.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// Triple screens (`viewer --triple`), of `rig`; the field of view is the centre screen's.
    pub triple: bool,
    pub rig: Rig,
    /// The three monitors' names (left, centre, right, `viewer --triple-monitors`); none: one wide display.
    pub monitors: Option<[String; 3]>,
    /// One curved panel (`viewer --curved`), `panel`; off for a flat screen, which shares its diagonal and distance.
    /// Triple wins when both are on.
    pub curved: bool,
    pub panel: Curved,
    /// The aspect ratio the field-of-view math uses instead of the pixels'; none: Auto.
    pub aspect: Option<(u32, u32)>,
    pub units: ScreenUnits,
    /// The in-car views' field of view follows the screen; else it is the Camera section's.
    pub matched: bool,
}

impl Default for Screen {
    fn default() -> Self {
        Screen {
            triple: false,
            rig: Rig { diagonal: 27.0, bezel: 10.0, distance: 70.0, angle: None },
            monitors: None,
            curved: false,
            panel: Curved { diagonal: 34.0, radius: 1800.0, distance: 70.0 },
            aspect: None,
            units: ScreenUnits::Cm,
            matched: false,
        }
    }
}

impl Screen {
    pub fn read(&self, keys: &Keys) -> Self {
        let angle = |text: &str| match text {
            "auto" => Some(None),
            degrees => degrees.parse().ok().filter(|a| TRIPLE_ANGLE_RANGE.contains(a)).map(Some),
        };
        Screen {
            triple: keys.on_off("triple").unwrap_or(self.triple),
            rig: Rig {
                diagonal: keys.ranged("triple_diagonal", TRIPLE_DIAGONAL_RANGE).unwrap_or(self.rig.diagonal),
                bezel: keys.ranged("triple_bezel", TRIPLE_BEZEL_RANGE).unwrap_or(self.rig.bezel),
                distance: keys.ranged("triple_distance", TRIPLE_DISTANCE_RANGE).unwrap_or(self.rig.distance),
                angle: keys.parsed("triple_angle", angle).unwrap_or(self.rig.angle),
            },
            monitors: keys.parsed("triple_monitors", parse_monitors),
            curved: keys.on_off("curved").unwrap_or(self.curved),
            panel: Curved {
                diagonal: keys.ranged("screen_diagonal", SCREEN_DIAGONAL_RANGE).unwrap_or(self.panel.diagonal),
                radius: keys.ranged("screen_radius", SCREEN_RADIUS_RANGE).unwrap_or(self.panel.radius),
                distance: keys.ranged("screen_distance", SCREEN_DISTANCE_RANGE).unwrap_or(self.panel.distance),
            },
            aspect: keys.parsed("screen_aspect", parse_aspect),
            units: keys
                .one_of("screen_units", &[ScreenUnits::Cm, ScreenUnits::In], ScreenUnits::name)
                .unwrap_or(self.units),
            matched: keys.on_off("fov_from_screen").unwrap_or(self.matched),
        }
    }

    pub fn lines(&self) -> Vec<Line> {
        vec![
            ("triple", on_off(self.triple)),
            ("triple_diagonal", text(self.rig.diagonal)),
            ("triple_bezel", text(self.rig.bezel)),
            ("triple_distance", text(self.rig.distance)),
            ("triple_angle", text(self.rig.angle.map_or_else(|| "auto".to_owned(), |a| a.to_string()))),
            ("triple_monitors", self.picked_monitors().map(|monitors| monitors.join(","))),
            ("curved", on_off(self.curved)),
            ("screen_diagonal", text(self.panel.diagonal)),
            ("screen_radius", text(self.panel.radius)),
            ("screen_distance", text(self.panel.distance)),
            ("screen_aspect", self.aspect.map(|(w, h)| format!("{w}:{h}"))),
            ("screen_units", text(self.units.name())),
            ("fov_from_screen", on_off(self.matched)),
        ]
    }

    /// The viewer's flags: the monitors' names are for a window a monitor, `fullscreen` (without them triple screens
    /// are the one window split in thirds), and a single flat screen takes no aspect.
    pub fn args(&self, fullscreen: bool) -> Args {
        let monitors = self.picked_monitors().filter(|_| self.triple && fullscreen);
        let aspect = self.aspect.filter(|_| self.screens() != Screens::Single);
        Args::default()
            .value("--triple", self.triple.then(|| self.rig.arg()))
            .value("--triple-monitors", monitors.map(|monitors| monitors.join(",")))
            .value("--curved", self.curved_panel().map(|panel| panel.arg()))
            .value("--screen-aspect", aspect.map(|(w, h)| format!("{w}:{h}")))
    }

    /// The screens in use: triple wins over curved when the file has both on.
    pub fn screens(&self) -> Screens {
        match (self.triple, self.curved) {
            (true, _) => Screens::Triple,
            (false, true) => Screens::Curved,
            (false, false) => Screens::Single,
        }
    }

    /// The curved panel, when curved and not triple (`viewer --curved`).
    fn curved_panel(&self) -> Option<Curved> {
        (self.screens() == Screens::Curved).then_some(self.panel)
    }

    /// The three monitors' names once each is picked (`viewer --triple-monitors`).
    fn picked_monitors(&self) -> Option<&[String; 3]> {
        self.monitors.as_ref().filter(|names| names.iter().all(|name| !name.is_empty()))
    }
}

/// Parses `triple_monitors`' `LEFT,CENTRE,RIGHT` names.
fn parse_monitors(text: &str) -> Option<[String; 3]> {
    let monitors: Vec<String> = text.split(',').map(|name| name.trim().to_owned()).collect();
    monitors.try_into().ok().filter(|names: &[String; 3]| names.iter().all(|name| !name.is_empty()))
}

impl Form {
    /// Each triple screen's aspect on the monitor (fullscreen) or the window; 16:9 before the monitor is known.
    fn per_screen_aspect(&self) -> f32 {
        match (self.display.fullscreen, self.monitor) {
            (true, Some(monitor)) => screen_aspect(monitor, self.screen.picked_monitors().is_some()),
            (true, None) => 16.0 / 9.0,
            (false, _) => screen_aspect(self.display.size, false),
        }
    }

    /// The whole monitor's (fullscreen) or window's aspect, for a single or curved screen; 16:9 before the monitor
    /// is known.
    fn whole_aspect(&self) -> f32 {
        match (self.display.fullscreen, self.monitor) {
            (true, Some(monitor)) => screen_aspect(monitor, true),
            (true, None) => 16.0 / 9.0,
            (false, _) => screen_aspect(self.display.size, true),
        }
    }

    /// The aspect the field-of-view math uses for one screen: the chosen one, else the pixels'.
    fn single_aspect(&self) -> f32 {
        self.screen.aspect.map_or_else(|| self.whole_aspect(), aspect_value)
    }

    /// The aspect each triple screen is drawn at: the chosen one, else a third of a spanned display or the monitor's.
    fn triple_screen_aspect(&self) -> f32 {
        self.screen.aspect.map_or_else(|| self.per_screen_aspect(), aspect_value)
    }

    /// The field of view, degrees, that shows the world at its true size from the seat: the whole flat screen's, the
    /// whole curved panel's, or triple screens' centre one's (what `viewer --fov` means for each).
    pub fn screen_fov(&self) -> f32 {
        let fov = match self.screen.screens() {
            Screens::Single => {
                let flat = Rig {
                    diagonal: self.screen.panel.diagonal,
                    bezel: 0.0,
                    distance: self.screen.panel.distance,
                    angle: None,
                };
                flat.true_fov(self.single_aspect())
            }
            Screens::Curved => self.screen.curved_panel().map_or(0.0, |panel| panel.true_fov(self.single_aspect())),
            Screens::Triple => self.screen.rig.true_fov(self.triple_screen_aspect()),
        };
        fov.to_degrees()
    }

    /// The vertical field of view, degrees, from the seat: the screen's (or the triple centre screen's) height over
    /// the distance; a curved panel's middle, by the same formula.
    pub fn screen_fov_vertical(&self) -> f32 {
        let aspect = match self.screen.screens() {
            Screens::Triple => self.triple_screen_aspect(),
            _ => self.single_aspect(),
        };
        let (width, distance) = match self.screen.screens() {
            Screens::Single => {
                let flat = Rig {
                    diagonal: self.screen.panel.diagonal,
                    bezel: 0.0,
                    distance: self.screen.panel.distance,
                    angle: None,
                };
                (flat.width(aspect), self.screen.panel.distance)
            }
            Screens::Curved => {
                (self.screen.curved_panel().map_or(0.0, |panel| panel.width(aspect)), self.screen.panel.distance)
            }
            Screens::Triple => (self.screen.rig.width(aspect), self.screen.rig.distance),
        };
        (2.0 * ((width / aspect) * 0.5 / (distance * 10.0)).atan()).to_degrees()
    }

    /// The in-car views' field of view when it follows the screen ([`Form::screen_fov`] within the viewer's range,
    /// to a tenth of a degree), else `None`: the Camera section's slider.
    pub fn matched_fov(&self) -> Option<f32> {
        self.screen.matched.then(|| (in_range(self.screen_fov()) * 10.0).round() / 10.0)
    }

    /// The in-car views' field of view the drive starts with (`viewer --fov`).
    pub fn drive_fov(&self) -> f32 {
        self.matched_fov().unwrap_or(self.display.fov)
    }

    /// The top-down geometry of the eye and the screens, in millimetres, for the diagram.
    fn diagram(&self) -> ScreenDiagram {
        match self.screen.screens() {
            Screens::Single => {
                flat_diagram(self.screen.panel.diagonal, self.single_aspect(), self.screen.panel.distance)
            }
            Screens::Curved => curved_diagram(
                self.screen.panel.diagonal,
                self.single_aspect(),
                self.screen.panel.radius,
                self.screen.panel.distance,
            ),
            Screens::Triple => triple_diagram(&self.screen.rig, self.triple_screen_aspect()),
        }
    }

    /// The Screen section: the setup and shape, the screens' size, aspect and distance, and the field of view
    /// matched to them or set by hand.
    pub(crate) fn screen_fields(&mut self, ui: &mut egui::Ui) {
        kit::group_label(ui, "Screen", None);
        let triple = self.screen.screens() == Screens::Triple;
        kit::panel(ui, |rows| {
            let tip = "Single: one screen, flat or curved, ultrawides too. Triple: three like screens side by \
                       side, the side ones turned towards you";
            rows.row("Setup", |ui| {
                let mut triple = self.screen.triple;
                let options = [(false, "Single"), (true, "Triple")];
                if kit::segmented(ui, "screen setup", &mut triple, &options).on_hover_text(tip).changed() {
                    self.screen.triple = triple;
                    self.screen.matched |= triple;
                }
            });
            if !self.screen.triple {
                let tip = "Flat: one flat screen, ultrawides too. Curved: the picture is pre-bent to match your \
                           panel's curve, so straight lines stay straight and the edges don't stretch, as through a \
                           window. Needs the right size, radius and distance";
                rows.row("Shape", |ui| {
                    let mut curved = self.screen.curved;
                    let options = [(false, "Flat"), (true, "Curved")];
                    if kit::segmented(ui, "screen shape", &mut curved, &options).on_hover_text(tip).changed() {
                        self.screen.curved = curved;
                        self.screen.matched |= curved;
                    }
                });
            }
            self.common_rows(rows, triple);
            self.aspect_row(rows, triple);
            match self.screen.screens() {
                Screens::Single => self.flat_rows(rows, false),
                Screens::Curved => self.flat_rows(rows, true),
                Screens::Triple => self.triple_rows(rows),
            }

            let tip = "Match my screen: the in-car views show the world at its true size, from your screens' size \
                       and your distance to them. Manual: the Camera section's slider";
            rows.row("Field of view", |ui| {
                let options = [(true, "Match my screen"), (false, "Manual")];
                kit::segmented(ui, "field of view from the screen", &mut self.screen.matched, &options)
                    .on_hover_text(tip);
            });
            let diagram = self.diagram();
            rows.full(|ui| paint_diagram(ui, &diagram));
            rows.hint(&self.fov_text());
        });
        let hint = match self.screen.screens() {
            Screens::Single => "Measure from your eyes to the middle of the screen, sitting as you drive.",
            Screens::Curved => {
                "Corrects the curve's distortion, measured from your eyes to the panel's middle: straight lines \
                 stay straight and the edges keep their size. Sit with your eyes level with its middle; the radius \
                 is on the box, 1800R is 1800 mm."
            }
            Screens::Triple => {
                "The field of view is the centre screen's. Measure from your eyes to the centre screen, sitting as you \
                 drive."
            }
        };
        ui.add_space(4.0);
        kit::hint(ui, hint);
    }

    /// The common screens' combo: picking one fills in the size, aspect and curve; "Custom" when the fields match
    /// none. Triple offers the flat 16:9/16:10 ones fitting its sizes.
    fn common_rows(&mut self, rows: &mut kit::Rows<'_>, triple: bool) {
        let diagonal = if triple { self.screen.rig.diagonal } else { self.screen.panel.diagonal };
        // Triple screens stay flat: the shape plays no part in the match.
        let curved = !triple && self.screen.curved;
        let matched = PRESETS
            .iter()
            .filter(|preset| preset.offered(triple))
            .find(|preset| preset.matches(diagonal, self.screen.aspect, curved, self.screen.panel.radius));
        let tip = "A generic screen filling in the size, aspect and curve below";
        rows.row("Common screens", |ui| {
            ComboBox::from_id_salt("common screens")
                .selected_text(matched.map_or("Custom", |preset| preset.label))
                .show_ui(ui, |ui| {
                    for preset in PRESETS.iter().filter(|preset| preset.offered(triple)) {
                        let picked = matched.is_some_and(|found| std::ptr::eq(found, preset));
                        if ui.selectable_label(picked, preset.label).clicked() {
                            if triple {
                                self.screen.rig.diagonal = preset.diagonal;
                            } else {
                                self.screen.panel.diagonal = preset.diagonal;
                                self.screen.curved = preset.radius.is_some();
                                if let Some(radius) = preset.radius {
                                    self.screen.panel.radius = radius;
                                }
                            }
                            self.screen.aspect = Some(preset.aspect);
                        }
                    }
                })
                .response
                .on_hover_text(tip);
        });
    }

    /// The aspect ratio the field-of-view math uses: Auto (the default: today's behaviour, from the monitor's pixels
    /// when fullscreen and known, else the window, 16:9 before the monitor is known) or one of the offered ratios.
    /// It applies to whichever setup is active: one screen, or each triple screen.
    fn aspect_row(&mut self, rows: &mut kit::Rows<'_>, triple: bool) {
        let resolved = match triple {
            true => self.triple_screen_aspect(),
            false => self.single_aspect(),
        };
        let auto = format!("Auto ({})", aspect_text(nearest_aspect(resolved)));
        let options: Vec<Option<(u32, u32)>> = [None].into_iter().chain(ASPECTS.map(Some)).collect();
        rows.row("Aspect ratio", |ui| {
            combo(ui, "screen aspect", None, &mut self.screen.aspect, &options, |aspect| {
                aspect.map_or_else(|| auto.clone(), aspect_text)
            })
            .on_hover_text(
                "The screens' shape for the field of view: Auto reads it from the pixels, or pick the panel's own",
            );
        });
    }

    /// What the field of view is, or would be matched to the screens: across and high, with the viewer clamp, the
    /// triple side angle and the unknown monitor noted.
    fn fov_text(&self) -> String {
        let (across, high) = (self.screen_fov(), self.screen_fov_vertical());
        let limited = if in_range(across) != across {
            format!(" (the viewer takes {:.0}°)", in_range(across))
        } else {
            String::new()
        };
        let side = match (self.screen.screens(), self.screen.rig.angle) {
            (Screens::Triple, None) => {
                format!(
                    ", side screens turned {:.0}°",
                    self.screen.rig.side_angle(self.triple_screen_aspect()).to_degrees()
                )
            }
            _ => String::new(),
        };
        let unknown = if self.display.fullscreen && self.monitor.is_none() {
            ", taking a 16:9 monitor until it is known"
        } else {
            ""
        };
        match self.screen.matched {
            true => format!("{across:.0}° across, {high:.0}° high from your seat{limited}{side}{unknown}"),
            false if self.screen.screens() == Screens::Single => {
                "Set in the Camera section. Match my screen works it out from its size and your distance".into()
            }
            false => {
                format!(
                    "Your screens' true field of view is {across:.0}° across, {high:.0}° high{side}{unknown}; the \
                     Camera section sets it by hand"
                )
            }
        }
    }

    /// A single screen's or a curved panel's size and distance, and the panel's radius.
    fn flat_rows(&mut self, rows: &mut kit::Rows<'_>, curved: bool) {
        rows.row("Screen size", |ui| {
            slider(ui, &mut self.screen.panel.diagonal, SCREEN_DIAGONAL_RANGE, " in", "The screen's diagonal")
        });
        if curved {
            let tip = "The curve's radius, on the box or in the manual: a 1800R panel is 1800 mm";
            rows.row("Curve radius", |ui| {
                slider(ui, &mut self.screen.panel.radius, SCREEN_RADIUS_RANGE, " mm", tip);
            });
            rows.full(|ui| {
                ui.horizontal_wrapped(|ui| {
                    for radius in QUICK_RADII {
                        let picked = (self.screen.panel.radius - radius).abs() < 0.5;
                        if ui.selectable_label(picked, format!("{radius:.0}R")).on_hover_text(tip).clicked() {
                            self.screen.panel.radius = radius;
                        }
                    }
                });
            });
        }
        rows.row("Distance", |ui| {
            let tip = "From your eyes to the middle of the screen, sitting as you drive";
            distance_slider(ui, &mut self.screen.panel.distance, SCREEN_DISTANCE_RANGE, &mut self.screen.units, tip);
        });
    }

    /// Triple screens' size, bezel, distance and side angle, and the monitors they are on.
    fn triple_rows(&mut self, rows: &mut kit::Rows<'_>) {
        let auto_degrees = Rig { angle: None, ..self.screen.rig }.side_angle(self.triple_screen_aspect()).to_degrees();
        let names = self.monitors.clone();
        rows.row("Screen size", |ui| {
            slider(ui, &mut self.screen.rig.diagonal, TRIPLE_DIAGONAL_RANGE, " in", "Each screen's diagonal")
        });
        rows.row("Bezel", |ui| {
            let tip = "The frame around each screen's image: two of them part neighbouring images";
            slider(ui, &mut self.screen.rig.bezel, TRIPLE_BEZEL_RANGE, " mm", tip)
        });
        rows.row("Distance", |ui| {
            let tip = "From your eyes to the centre screen, sitting as you drive";
            distance_slider(ui, &mut self.screen.rig.distance, TRIPLE_DISTANCE_RANGE, &mut self.screen.units, tip);
        });

        let tip = "How far each side screen is turned towards you from the centre screen's plane. Auto faces their \
                   middles at your eyes at this distance";
        let mut auto = self.screen.rig.angle.is_none();
        let mut degrees = self.screen.rig.angle.unwrap_or(auto_degrees);
        rows.row("Side angle", |ui| {
            ui.add_enabled_ui(!auto, |ui| {
                slider(ui, &mut degrees, TRIPLE_ANGLE_RANGE, "°", tip);
            });
            if ui.checkbox(&mut auto, "Auto").on_hover_text(tip).changed() {
                self.screen.rig.angle = if auto { None } else { Some(degrees) };
            }
        });
        if !auto {
            self.screen.rig.angle = Some(degrees);
        }

        let tip = "One borderless fullscreen window a monitor, or one window split in thirds on a spanned display \
                   such as NVIDIA Surround or AMD Eyefinity";
        let mut three = self.screen.monitors.is_some();
        rows.row("Displays", |ui| {
            let options = [(false, "One wide display (Surround / Eyefinity)"), (true, "Three monitors")];
            if kit::segmented(ui, "triple displays", &mut three, &options).on_hover_text(tip).changed() {
                self.screen.monitors = three.then(|| {
                    [
                        names.first().cloned().unwrap_or_default(),
                        names.get(1).cloned().unwrap_or_default(),
                        names.get(2).cloned().unwrap_or_default(),
                    ]
                });
            }
        });
        if let Some(monitors) = &mut self.screen.monitors {
            for (slot, side) in monitors.iter_mut().zip(["Left", "Centre", "Right"]) {
                let mut options = names.clone();
                if !slot.is_empty() && !options.contains(slot) {
                    options.push(slot.clone());
                }
                rows.row(side, |ui| {
                    ComboBox::from_id_salt(("triple monitor", side))
                        .selected_text(if slot.is_empty() { "Pick one" } else { slot.as_str() })
                        .show_ui(ui, |ui| {
                            for name in &options {
                                ui.selectable_value(slot, name.clone(), name);
                            }
                        });
                });
            }
            if names.len() < 3 {
                note(rows, WARN, &format!("{} of 3 monitors connected", names.len()));
            }
        }
    }
}

/// A distance slider in `units` (a centimetre/inches toggle beside it): `value` is always stored in centimetres;
/// the inches range is the centimetre range converted.
fn distance_slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    units: &mut ScreenUnits,
    tip: &str,
) {
    let mut picked = *units;
    kit::segmented(ui, "screen distance units", &mut picked, &[(ScreenUnits::Cm, "cm"), (ScreenUnits::In, "in")])
        .on_hover_text("The distance in centimetres or inches; always stored in centimetres");
    *units = picked;
    match picked {
        ScreenUnits::Cm => slider(ui, value, range, " cm", tip),
        ScreenUnits::In => {
            let inches = range.start() / CM_PER_IN..=range.end() / CM_PER_IN;
            let mut shown = *value / CM_PER_IN;
            ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(80.0, 140.0);
            ui.add(egui::Slider::new(&mut shown, inches).step_by(0.5).fixed_decimals(1).suffix(" in"))
                .on_hover_text(tip);
            *value = (shown * CM_PER_IN).clamp(*range.start(), *range.end());
        }
    }
}

/// A top-down view of the eye and the screens, in millimetres: the eye at the origin looking along +y, each screen
/// a polyline left to right, and the field-of-view wedge from the eye to the outer ends.
struct ScreenDiagram {
    screens: Vec<Vec<[f32; 2]>>,
    wedge: [[f32; 2]; 2],
}

/// A flat screen's line and the wedge to its ends.
fn flat_diagram(diagonal: f32, aspect: f32, distance_cm: f32) -> ScreenDiagram {
    let flat = Rig { diagonal, bezel: 0.0, distance: distance_cm, angle: None };
    let (half, depth) = (flat.width(aspect) / 2.0, distance_cm * 10.0);
    ScreenDiagram { screens: vec![vec![[-half, depth], [half, depth]]], wedge: [[-half, depth], [half, depth]] }
}

/// A curved panel's arc, sampled, and the wedge to its ends.
fn curved_diagram(diagonal: f32, aspect: f32, radius: f32, distance_cm: f32) -> ScreenDiagram {
    let panel = Curved { diagonal, radius, distance: distance_cm };
    let depth = distance_cm * 10.0;
    let half_angle = panel.width(aspect) / 2.0 / radius;
    let arc: Vec<[f32; 2]> = (-12..=12)
        .map(|n| n as f32 / 12.0 * half_angle)
        .map(|angle| [radius * angle.sin(), depth - radius * (1.0 - angle.cos())])
        .collect();
    let wedge = [*arc.first().unwrap_or(&[0.0, depth]), *arc.last().unwrap_or(&[0.0, depth])];
    ScreenDiagram { screens: vec![arc], wedge }
}

/// Three screens with their bezels and side angle, and the wedge over the outer ends.
fn triple_diagram(rig: &Rig, aspect: f32) -> ScreenDiagram {
    let (width, depth) = (rig.width(aspect), rig.distance * 10.0);
    let (sin, cos) = rig.side_angle(aspect).sin_cos();
    let centre = vec![[-width / 2.0, depth], [width / 2.0, depth]];
    // Each side screen hinges on the centre's outer frame edge, turned towards the player.
    let side = |left: bool| {
        let sign = if left { -1.0 } else { 1.0 };
        let hinge = [sign * (width / 2.0 + rig.bezel), depth];
        vec![hinge, [hinge[0] + sign * width * cos, depth - width * sin]]
    };
    let (left, right) = (side(true), side(false));
    let wedge = [*last_point(&left), *last_point(&right)];
    ScreenDiagram { screens: vec![left, centre, right], wedge }
}

fn last_point(line: &[[f32; 2]]) -> &[f32; 2] {
    line.last().unwrap_or(&[0.0, 0.0])
}

/// The diagram, about 260x120 px: the screens to scale in the text colour, the field-of-view wedge in the accent,
/// the eye a dot at the bottom. The geometry is [`flat_diagram`], [`curved_diagram`] and [`triple_diagram`].
fn paint_diagram(ui: &mut egui::Ui, diagram: &ScreenDiagram) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(260.0, 120.0), egui::Sense::hover());
    response.on_hover_text("From above: your eye (the dot) and the screens, with the field of view");
    if !ui.is_rect_visible(rect) {
        return;
    }
    let mut half = 1.0f32;
    let mut depth = 1.0f32;
    for line in &diagram.screens {
        for &[x, y] in line {
            half = half.max(x.abs());
            depth = depth.max(y);
        }
    }
    let pad = 10.0;
    let scale = ((rect.width() - 2.0 * pad) / (2.0 * half)).min((rect.height() - 2.0 * pad) / depth);
    let at = |x: f32, y: f32| egui::pos2(rect.center().x + x * scale, rect.bottom() - pad - y * scale);
    let painter = ui.painter_at(rect);
    let eye = at(0.0, 0.0);
    let wedge = egui::Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.75));
    for end in &diagram.wedge {
        painter.line_segment([eye, at(end[0], end[1])], wedge);
    }
    let screen = egui::Stroke::new(2.0, theme::TEXT);
    for line in &diagram.screens {
        for pair in line.windows(2) {
            painter.line_segment([at(pair[0][0], pair[0][1]), at(pair[1][0], pair[1][1])], screen);
        }
    }
    painter.circle_filled(eye, 3.0, theme::TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triple_monitors_go_once_all_three_are_picked() {
        let mut screen = Screen { monitors: Some(["DP-1", "", "DP-2"].map(str::to_owned)), ..Screen::default() };
        assert_eq!(screen.picked_monitors(), None);
        screen.monitors = Some(["DP-1", "DP-3", "DP-2"].map(str::to_owned));
        assert_eq!(screen.picked_monitors(), screen.monitors.as_ref());
    }

    /// Triple screens are `--triple` with the rig's text, and `--triple-monitors` with the three names when fullscreen; a
    /// curved panel `--curved` with its own, unless triple; a chosen aspect goes with either, not with a single flat screen.
    #[test]
    fn the_viewer_is_told_of_the_screens_in_use() {
        let monitors = Some(["HDMI-1", "DP-1", "HDMI-2"].map(str::to_owned));
        let single = Screen { monitors, aspect: Some((32, 9)), ..Screen::default() };
        let args = |screen: &Screen, fullscreen| screen.args(fullscreen).0.join(" ");
        assert_eq!(args(&single, true), "");
        let triple = Screen { triple: true, curved: true, ..single.clone() };
        assert_eq!(
            args(&triple, true),
            "--triple 27,10,70,auto --triple-monitors HDMI-1,DP-1,HDMI-2 --screen-aspect 32:9"
        );
        let turned = Screen { rig: Rig { angle: Some(45.0), ..triple.rig }, aspect: None, ..triple };
        assert_eq!(args(&turned, false), "--triple 27,10,70,45");
        assert_eq!(args(&Screen { monitors: None, ..turned }, true), "--triple 27,10,70,45");
        let curved = Screen { curved: true, ..single };
        assert_eq!(args(&curved, true), "--curved 34,1800,70 --screen-aspect 32:9");
        assert_eq!(args(&Screen { aspect: None, ..curved }, true), "--curved 34,1800,70");
    }

    #[test]
    fn a_triple_screen_is_a_third_of_a_spanned_display() {
        let wide = 16.0 / 9.0;
        assert!((screen_aspect((5760, 1080), false) - wide).abs() < 1e-6);
        assert!((screen_aspect((1920, 1080), true) - wide).abs() < 1e-6);
    }

    #[test]
    fn the_aspect_key_is_auto_or_width_by_height() {
        assert_eq!(parse_aspect("32:9"), Some((32, 9)));
        assert_eq!(parse_aspect(" 16 : 9 "), Some((16, 9)));
        assert_eq!(aspect_text((32, 9)), "32:9");
        for bad in ["", "auto", "16", "16x9", "0:9", "16:0", "-16:9", "a:b", "16:9:3"] {
            assert_eq!(parse_aspect(bad), None, "{bad}");
        }
    }

    #[test]
    fn auto_resolves_to_the_nearest_offered_aspect() {
        assert_eq!(nearest_aspect(16.0 / 9.0), (16, 9));
        assert_eq!(nearest_aspect(3440.0 / 1440.0), (43, 18));
        assert_eq!(aspect_text((43, 18)), "21:9");
        assert_eq!(nearest_aspect(32.0 / 9.0), (32, 9));
    }

    #[test]
    fn the_presets_match_their_fields_and_triple_takes_the_flat_ones() {
        let curved = &PRESETS[6];
        assert_eq!(curved.label, "49\" 32:9 1000R");
        assert!(curved.matches(49.0, Some((32, 9)), true, 1000.0));
        assert!(!curved.matches(49.0, Some((32, 9)), true, 1800.0));
        assert!(!curved.matches(49.0, Some((32, 9)), false, 1000.0));
        assert!(!curved.matches(49.0, None, true, 1000.0));
        assert!(!curved.matches(48.0, Some((32, 9)), true, 1000.0));
        let flat = &PRESETS[1];
        assert!(flat.matches(27.0, Some((16, 9)), false, 1800.0));
        assert!(!flat.matches(27.0, Some((16, 9)), true, 1800.0));
        let offered: Vec<&str> =
            PRESETS.iter().filter(|preset| preset.offered(true)).map(|preset| preset.label).collect();
        assert_eq!(
            offered,
            ["24\" 16:9 flat", "27\" 16:9 flat", "42\" TV 16:9 flat", "48\" TV 16:9 flat", "55\" TV 16:9 flat"]
        );
        assert_eq!(PRESETS.iter().filter(|preset| preset.offered(false)).count(), PRESETS.len());
    }

    #[test]
    fn a_27_inch_16_by_9_at_70_cm_is_46_across_27_high() {
        let diagram = flat_diagram(27.0, 16.0 / 9.0, 70.0);
        assert_eq!(diagram.screens.len(), 1);
        let line = &diagram.screens[0];
        assert!((line[1][0] - line[0][0] - 597.7).abs() < 0.1, "{line:?}");
        assert_eq!(diagram.wedge, [line[0], line[1]]);
        let across = 2.0 * ((597.7f32 / 2.0) / 700.0).atan().to_degrees();
        let high = 2.0 * ((597.7f32 / (16.0 / 9.0) / 2.0) / 700.0).atan().to_degrees();
        assert!((across - 46.2).abs() < 0.1, "{across}");
        assert!((high - 27.0).abs() < 0.1, "{high}");
    }

    #[test]
    fn a_curved_arc_sits_on_its_circle_with_the_middle_furthest() {
        let diagram = curved_diagram(49.0, 32.0 / 9.0, 1800.0, 70.0);
        assert_eq!(diagram.screens.len(), 1);
        let arc = &diagram.screens[0];
        assert_eq!(arc.len(), 25);
        // Symmetric about the middle, the middle at the measuring distance.
        assert!((arc[0][0] + arc[24][0]).abs() < 1e-3, "{arc:?}");
        assert_eq!(arc[12], [0.0, 700.0]);
        assert!(arc[0][1] < 700.0, "the edges come towards the eye");
        // Every point on the circle of the radius about the panel middle's centre.
        for &[x, y] in arc {
            let off = (x.hypot(y - (700.0 - 1800.0)) - 1800.0).abs();
            assert!(off < 0.01, "{off} mm off the arc at {x}, {y}");
        }
        assert_eq!(diagram.wedge, [arc[0], arc[24]]);
    }

    #[test]
    fn triple_screens_hinge_past_their_bezels_turned_to_the_eye() {
        let rig = Rig { diagonal: 27.0, bezel: 10.0, distance: 70.0, angle: None };
        let aspect = 16.0 / 9.0;
        let diagram = triple_diagram(&rig, aspect);
        assert_eq!(diagram.screens.len(), 3);
        let width = rig.width(aspect);
        let (left, centre, right) = (&diagram.screens[0], &diagram.screens[1], &diagram.screens[2]);
        assert_eq!(*centre, vec![[-width / 2.0, 700.0], [width / 2.0, 700.0]]);
        // The side screens hinge past the bezel, turned towards the player, mirroring each other.
        assert_eq!(right[0], [width / 2.0 + 10.0, 700.0]);
        assert_eq!(left[0], [-right[0][0], 700.0]);
        assert_eq!(*left, right.iter().map(|&[x, y]| [-x, y]).collect::<Vec<_>>());
        assert!(right[1][1] < 700.0, "turned towards the eye: {right:?}");
        let turned = (right[1][0] - right[0][0]) / width;
        let angle = rig.side_angle(aspect);
        assert!((turned - angle.cos()).abs() < 1e-5, "{turned}");
        assert_eq!(diagram.wedge, [left[1], right[1]]);
    }
}

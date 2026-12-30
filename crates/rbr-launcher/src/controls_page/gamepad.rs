//! Gamepad steering under Controls. Only the steering settings belong to the bindings file.

mod charts;

use egui::{Align, DragValue, Layout, RichText, Ui};
use rbr_gameplay::steering::{self, Feel, Settings, Stick};
use rbr_lang::t;

use super::{meter, seconds_row};
use crate::kit::{self, Rows};
use crate::responsive;
use crate::theme::{mono, GOOD, PROGRESS, TEXT_2, TEXT_LABEL};

fn reset_stick(settings: &mut Settings) {
    *settings = Settings { keys: settings.keys, ..Settings::default() };
}

pub(super) fn entry(ui: &mut Ui, settings: &mut Settings) -> bool {
    if kit::group_label(ui, t!("controls.gamepad.title"), Some(t!("controls.gamepad.defaults"))) {
        reset_stick(settings);
    }
    let open = kit::panel(ui, |rows| {
        let clicked =
            rows.row(t!("controls.gamepad.stick_steering"), |ui| ui.button(t!("controls.gamepad.configure")).clicked());
        rows.hint(&t!(
            "controls.gamepad.summary",
            feel = feel_text(settings.stick.feel()).0,
            inner = format_args!("{:.0}", settings.stick_dead_zone),
            outer = format_args!("{:.0}", 100.0 - settings.stick_saturation),
        ));
        clicked
    });
    ui.add_space(14.0);
    if kit::group_label(ui, t!("controls.gamepad.keyboard_steering"), Some(t!("controls.gamepad.defaults"))) {
        settings.keys = Settings::default().keys;
    }
    kit::panel(ui, |rows| {
        seconds_row(rows, t!("controls.gamepad.key_turn_time"), &mut settings.keys.rise, t!("controls.turn_tip"));
        seconds_row(rows, t!("controls.gamepad.key_return_time"), &mut settings.keys.fall, t!("controls.return_tip"));
    });
    open
}

pub(crate) struct Gamepad {
    pub(crate) open: bool,
    pub(crate) advanced: bool,
    /// The player's own values a feel replaced, to go back to while the launcher runs.
    custom: Option<Stick>,
    manual: bool,
    travel: f32,
    speed: f32,
    slip: f32,
    by_slip: bool,
    test_start: Option<f64>,
}

impl Default for Gamepad {
    fn default() -> Self {
        Self {
            open: false,
            advanced: false,
            custom: None,
            manual: false,
            travel: 65.0,
            speed: 90.0,
            slip: 0.0,
            by_slip: false,
            test_start: None,
        }
    }
}

impl Gamepad {
    pub(super) fn ui(&mut self, ui: &mut Ui, settings: &mut Settings, pad: Option<f32>) {
        if pad.is_none() {
            ui.ctx().request_repaint_after(super::RESCAN);
        }
        ui.spacing_mut().item_spacing.y = 3.0;
        let live = pad.filter(|_| !self.manual);
        ui.horizontal(|ui| {
            if live.is_some() {
                kit::status_dot(ui, GOOD, t!("controls.gamepad.live_stick"));
            } else {
                kit::status_dot(ui, PROGRESS, t!("controls.gamepad.manual_preview"));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kit::link(ui, t!("controls.gamepad.back")).clicked() {
                    self.open = false;
                }
            });
        });
        ui.add_space(8.0);
        let gap = ui.spacing().item_spacing.x;
        let stacked = ui.available_width() < 2.0 * 324.0 + responsive::GAP;
        ui.spacing_mut().item_spacing.x = responsive::GAP;
        responsive::stacks(ui, 324.0, |ui, group| {
            ui.spacing_mut().item_spacing.x = gap;
            if group == 0 {
                if kit::group_label(ui, t!("controls.gamepad.steering"), Some(t!("controls.gamepad.defaults"))) {
                    reset_stick(settings);
                }
                kit::panel(ui, |rows| self.basic(rows, settings));
                if self.advanced {
                    advanced(ui, &mut settings.stick);
                }
                self.test_input(ui, pad.is_some(), live);
                if stacked {
                    ui.add_space(14.0);
                }
            } else {
                self.charts(ui, settings, live);
            }
        });
    }

    fn basic(&mut self, rows: &mut Rows, settings: &mut Settings) {
        self.feel(rows, &mut settings.stick);
        rows.full(|ui| {
            ui.vertical(|ui| {
                ui.add_space(9.0);
                ui.label(RichText::new(t!("controls.gamepad.response")).color(TEXT_LABEL));
                response_slider(ui, &mut settings.stick.curve);
                let half = self.response(settings.stick).target(active(settings, 0.5)) * 100.0;
                kit::hint(
                    ui,
                    &t!(
                        "controls.gamepad.half_stick",
                        lock = format_args!("{half:.1}"),
                        speed = format_args!("{:.0}", self.speed),
                        slip = deg(self.slip)
                    ),
                );
                ui.add_space(10.0);
            });
        });
        percent(
            rows,
            t!("controls.gamepad.inner_deadzone"),
            &mut settings.stick_dead_zone,
            50.0,
            t!("controls.gamepad.inner_deadzone_tip"),
        );
        // Keep the existing saturation field on disk and in the drive.
        let mut outer = 100.0 - settings.stick_saturation;
        if percent(
            rows,
            t!("controls.gamepad.outer_deadzone"),
            &mut outer,
            50.0,
            t!("controls.gamepad.outer_deadzone_tip"),
        ) {
            settings.stick_saturation = 100.0 - outer;
        }
        rows.switch_row(
            t!("controls.gamepad.advanced"),
            Some(t!("controls.gamepad.advanced_hint")),
            &mut self.advanced,
        );
    }

    /// The feel's choice. "Custom" shows while a value is the player's own or one can be brought back.
    fn feel(&mut self, rows: &mut Rows, stick: &mut Stick) {
        rows.full(|ui| {
            ui.vertical(|ui| {
                ui.add_space(9.0);
                ui.label(RichText::new(t!("controls.gamepad.feel")).color(TEXT_LABEL));
                ui.add_space(4.0);
                let now = stick.feel();
                let mut chosen = now;
                let options = [Some(Feel::Direct), Some(Feel::Balanced), Some(Feel::Smooth), None]
                    .map(|feel| (feel, feel_text(feel).0));
                let shown = if now.is_none() || self.custom.is_some() { 4 } else { 3 };
                if kit::segmented(ui, "steering feel", &mut chosen, &options[..shown]).changed() {
                    if now.is_none() {
                        self.custom = Some(*stick);
                    }
                    *stick = match (chosen, self.custom) {
                        (Some(feel), _) => stick.with_feel(feel),
                        (None, Some(custom)) => Stick { curve: stick.curve, ..custom },
                        (None, None) => *stick,
                    };
                }
                ui.add_space(4.0);
                kit::hint(ui, feel_text(stick.feel()).1);
                ui.add_space(10.0);
            });
        });
    }

    fn test_input(&mut self, ui: &mut Ui, connected: bool, live: Option<f32>) {
        ui.add_space(14.0);
        let switch =
            if live.is_some() { t!("controls.gamepad.use_manual") } else { t!("controls.gamepad.use_gamepad") };
        if kit::group_label(ui, t!("controls.gamepad.test_input"), connected.then_some(switch)) {
            self.manual = !self.manual;
        }
        kit::panel(ui, |rows| {
            if let Some(x) = live {
                rows.row(t!("controls.gamepad.stick_travel"), |ui| {
                    ui.label(RichText::new(format!("{:+.1} %", x * 100.0)).font(mono(12.0)));
                    meter(ui, Some(x), true, true);
                });
            } else {
                simulated(
                    rows,
                    t!("controls.gamepad.stick_travel"),
                    &mut self.travel,
                    100.0,
                    " %",
                    t!("controls.gamepad.stick_travel_tip"),
                );
            }
            simulated(
                rows,
                t!("controls.gamepad.forward_speed"),
                &mut self.speed,
                350.0,
                " km/h",
                t!("controls.gamepad.forward_speed_tip"),
            );
            simulated(
                rows,
                t!("controls.gamepad.slip_angle"),
                &mut self.slip,
                90.0,
                "°",
                t!("controls.gamepad.slip_angle_tip"),
            );
            rows.hint(if live.is_some() {
                t!("controls.gamepad.test_live")
            } else if connected {
                t!("controls.gamepad.test_manual")
            } else {
                t!("controls.gamepad.test_unbound")
            });
        });
    }

    fn response(&self, stick: Stick) -> steering::Response {
        stick.preview(steering::fade_speed_mps(self.speed), self.slip)
    }
}

/// A feel's name and what it does; `None` is the player's own values.
fn feel_text(feel: Option<Feel>) -> (&'static str, &'static str) {
    match feel {
        Some(Feel::Direct) => (t!("controls.gamepad.feel_direct"), t!("controls.gamepad.feel_direct_hint")),
        Some(Feel::Balanced) => (t!("controls.gamepad.feel_balanced"), t!("controls.gamepad.feel_balanced_hint")),
        Some(Feel::Smooth) => (t!("controls.gamepad.feel_smooth"), t!("controls.gamepad.feel_smooth_hint")),
        None => (t!("common.custom"), t!("controls.gamepad.feel_custom_hint")),
    }
}

fn active(settings: &Settings, travel: f32) -> f32 {
    let (inner, saturation) = settings.stick_shares();
    steering::deadzones(travel, inner, saturation)
}

fn simulated(rows: &mut Rows, label: &str, value: &mut f32, max: f32, unit: &str, help: &str) {
    rows.row(label, |ui| {
        ui.add(
            DragValue::new(value)
                .range(0.0..=max)
                .speed(max / 250.0)
                .max_decimals(usize::from(max != 350.0))
                .suffix(unit),
        )
        .on_hover_text(help);
        meter(ui, Some(*value / max), false, true);
    });
}

fn percent(rows: &mut Rows, label: &str, value: &mut f32, max: f32, help: &str) -> bool {
    rows.row(label, |ui| {
        ui.add(DragValue::new(value).range(0.0..=max).speed(0.5).max_decimals(1).suffix(" %"))
            .on_hover_text(help)
            .changed()
    })
}

fn deg(v: f32) -> String {
    let s = format!("{:.1}", v + 0.0);
    format!("{}°", s.strip_suffix(".0").unwrap_or(&s))
}

fn response_slider(ui: &mut Ui, curve: &mut f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 44.0 - 2.0 * ui.spacing().item_spacing.x).max(0.0);
        charts::icon(ui, false);
        ui.visuals_mut().selection.bg_fill = PROGRESS;
        ui.visuals_mut().widgets.inactive.bg_fill = crate::theme::TEXT;
        ui.visuals_mut().widgets.hovered.bg_fill = crate::theme::TEXT;
        ui.visuals_mut().widgets.active.bg_fill = crate::theme::TEXT;
        // Showing the slider must not round a value set between its steps.
        ui.add(
            egui::Slider::new(curve, 0.0..=1.0)
                .clamping(egui::SliderClamping::Edits)
                .show_value(false)
                .step_by(0.005)
                .handle_shape(egui::style::HandleShape::Circle)
                .trailing_fill(true),
        )
        .on_hover_text(t!("controls.gamepad.response_tip"));
        charts::icon(ui, true);
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("controls.gamepad.linear")).size(12.0).color(TEXT_2));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(t!("controls.gamepad.soft_centre")).size(12.0).color(TEXT_2));
        });
    });
    ui.add_space(4.0);
}

fn advanced(ui: &mut Ui, stick: &mut Stick) {
    ui.add_space(14.0);
    kit::group_label(ui, t!("controls.gamepad.steering_time"), None);
    kit::panel(ui, |rows| {
        seconds_row(rows, t!("controls.gamepad.stick_turn_time"), &mut stick.rates.rise, t!("controls.turn_tip"));
        seconds_row(rows, t!("controls.gamepad.stick_return_time"), &mut stick.rates.fall, t!("controls.return_tip"));
    });
    ui.add_space(14.0);
    kit::group_label(ui, t!("controls.gamepad.fade_and_release"), None);
    kit::panel(ui, |rows| {
        let mut fade = stick.fade * 100.0;
        if percent(
            rows,
            t!("controls.gamepad.speed_fade"),
            &mut fade,
            *steering::FADE_RANGE.end(),
            t!("controls.gamepad.speed_fade_tip"),
        ) {
            stick.fade = fade / 100.0;
        }
        rows.disabled_if(stick.fade == 0.0, |rows| {
            rows.row(t!("controls.gamepad.fade_speed"), |ui| {
                let mut speed = steering::fade_speed_kmh(stick.fade_speed);
                let drag = DragValue::new(&mut speed)
                    .range(steering::FADE_SPEED_KMH_RANGE)
                    .speed(1.0)
                    .fixed_decimals(0)
                    .suffix(" km/h");
                if ui.add(drag).on_hover_text(t!("controls.gamepad.fade_speed_tip")).changed() {
                    stick.fade_speed = steering::fade_speed_mps(speed);
                }
            });
        });
        rows.row(t!("controls.gamepad.release_angle"), |ui| {
            ui.add(
                DragValue::new(&mut stick.slip_angle)
                    .range(steering::SLIP_ANGLE_RANGE)
                    .speed(0.5)
                    .max_decimals(1)
                    .suffix("°"),
            )
            .on_hover_text(t!("controls.gamepad.release_angle_tip"));
        });
        if stick.fade == 0.0 {
            rows.hint(t!("controls.gamepad.fade_off"));
        } else {
            rows.hint(&t!("controls.gamepad.fade_on", slip = deg(stick.slip_angle)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, FullOutput, Pos2, RawInput, Rect, Shape};

    /// Exercise the actual widgets with a synthetic bound stick. Locate controls by their rendered labels.
    fn frame(
        page: &mut Gamepad,
        settings: &mut Settings,
        pad: Option<f32>,
        click: Option<Pos2>,
        ctx: &egui::Context,
    ) -> FullOutput {
        let mut draw = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(960.0, 1100.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                if page.open {
                    page.ui(ui, settings, pad)
                } else if entry(ui, settings) {
                    page.open = true;
                }
            });
            out.textures_delta.clear();
            out
        };
        if let Some(pos) = click {
            draw(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                draw(vec![Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }]);
            }
        }
        draw(vec![])
    }

    fn labels<'a>(out: &'a FullOutput, label: &'a str) -> impl Iterator<Item = Pos2> + 'a {
        out.shapes.iter().filter_map(move |s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.rect.center().to_vec2()),
            _ => None,
        })
    }

    #[test]
    fn stick_and_keyboard_defaults_are_independent() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut page = Gamepad::default();
        let mut settings = Settings::default();
        settings.keys.rise = 6.0;
        settings.stick.fade = 0.25;
        settings.stick_saturation = 76.0;
        let out = frame(&mut page, &mut settings, None, None, &ctx);
        let buttons: Vec<_> = labels(&out, "Defaults").collect();
        assert_eq!(buttons.len(), 2);
        frame(&mut page, &mut settings, None, Some(buttons[1]), &ctx);
        assert_eq!(settings.keys, Settings::default().keys);
        assert_eq!(settings.stick.fade, 0.25);
        assert_eq!(settings.stick_saturation, 76.0);
        settings.keys.fall = 9.0;
        frame(&mut page, &mut settings, None, Some(buttons[0]), &ctx);
        assert_eq!(settings.keys.fall, 9.0);
        assert_eq!(settings, Settings { keys: settings.keys, ..Default::default() });
    }

    #[test]
    fn a_feel_is_picked_and_the_player_s_own_values_come_back() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut page = Gamepad { open: true, ..Default::default() };
        let mut settings = Settings::default();
        let out = frame(&mut page, &mut settings, None, None, &ctx);
        assert!(labels(&out, "Custom").next().is_none());
        settings.stick.slip_angle = 25.0;
        settings.stick.curve = 0.5;
        let own = settings;
        let out = frame(&mut page, &mut settings, None, None, &ctx);
        let smooth = labels(&out, "Smooth").next().unwrap();
        let out = frame(&mut page, &mut settings, None, Some(smooth), &ctx);
        assert_eq!((settings.stick.feel(), settings.stick.curve), (Some(Feel::Smooth), 0.5));
        let custom = labels(&out, "Custom").next().unwrap();
        frame(&mut page, &mut settings, None, Some(custom), &ctx);
        assert_eq!(settings, own);
    }

    #[test]
    fn live_stick_and_manual_preview_leave_settings_and_manual_travel_intact() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut page = Gamepad { open: true, advanced: true, ..Default::default() };
        let mut settings = Settings::default();
        settings.stick.curve = 0.9999;
        settings.stick.fade = 0.0;
        let saved = settings;
        let out = frame(&mut page, &mut settings, Some(-0.5), None, &ctx);
        assert!(labels(&out, "25.0% lock").next().is_some());
        let manual = labels(&out, "Use manual input").next().unwrap();
        frame(&mut page, &mut settings, Some(-0.5), Some(manual), &ctx);
        assert!(page.manual);
        let out = frame(&mut page, &mut settings, Some(-0.5), None, &ctx);
        assert!(labels(&out, "44.4% lock").next().is_some());
        assert_eq!(page.travel, 65.0);
        let tick = labels(&out, "75%").nth(1).unwrap();
        frame(&mut page, &mut settings, None, Some(tick - egui::vec2(0.0, 30.0)), &ctx);
        assert!((page.travel - 75.0).abs() < 0.5);
        assert_eq!(settings, saved);
    }
}

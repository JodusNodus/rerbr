//! The gamepad preview. Horizontal coordinates are fractions of the plot, vertical ones are shares of full lock.

use egui::{pos2, vec2, Align, Align2, Layout, Mesh, Painter, Pos2, Rect, RichText, Sense, Shape, Ui};
use rbr_gameplay::steering::{self, Settings, Stick};
use rbr_lang::t;

use super::{active, deg, Gamepad};
use crate::kit;
use crate::theme::{medium, mono, LINE, LINK, PANEL, PROGRESS, TEXT_2, TEXT_SOFT, WARN};

impl Gamepad {
    pub(super) fn charts(&mut self, ui: &mut Ui, settings: &Settings, live: Option<f32>) {
        let travel = live.map_or(self.travel / 100.0, f32::abs);
        let response = self.response(settings.stick);
        let target = |x| response.target(active(settings, x));
        let lock = target(travel);
        heading(
            ui,
            t!("controls.gamepad.steering_response"),
            &t!("controls.gamepad.percent_lock", percent = format_args!("{:.1}", lock * 100.0)),
        );
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                legend(ui, t!("controls.gamepad.steering_lock"), false);
                let (r, _) = ui.allocate_exact_size(vec2(15.0, 10.0), Sense::hover());
                shade(ui.painter(), r);
                caption(ui, t!("controls.gamepad.deadzones"));
            });
            let plot = Plot::new(ui, 146.0, 4, live.is_none(), |x| format!("{:.0}%", x * 100.0));
            let (inner, saturation) = settings.stick_shares();
            shade(&plot.pen, Rect::from_min_max(plot.rect.min, plot.point(inner, 0.0)));
            shade(&plot.pen, Rect::from_min_max(plot.point(saturation, 1.0), plot.rect.max));
            plot.curve(target);
            plot.marker(travel, lock);
            if let Some(x) = plot.drag {
                self.travel = (x * 1000.0).round() / 10.0;
            }
            footer(
                ui,
                t!("controls.gamepad.stick_travel"),
                &t!(
                    "controls.gamepad.test_point",
                    travel = format_args!("{:.1}", travel * 100.0),
                    speed = format_args!("{:.0}", self.speed),
                    slip = deg(self.slip)
                ),
            );
            // Always a line, so that the charts below stay in place while a value is dragged.
            let speed = format!("{:.0}", self.speed);
            kit::hint(
                ui,
                &match (response.lock * 100.0).round() {
                    100.0 => t!("controls.gamepad.full_lock_at", speed = speed),
                    lock => t!("controls.gamepad.lock_limited_at", percent = lock, speed = speed),
                },
            );
        });

        ui.add_space(14.0);
        let now = ui.input(|i| i.time);
        if kit::group_label(ui, t!("controls.gamepad.turn_and_return"), Some(t!("controls.gamepad.test"))) {
            self.test_start = Some(now);
        }
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                legend(ui, t!("controls.gamepad.steering_lock"), false);
                legend(ui, t!("controls.gamepad.stick_input"), true);
            });
            let pulse = Pulse::new(settings.stick, lock / response.lock);
            let plot = Plot::new(ui, 86.0, 2, false, |x| format!("{} s", (x * pulse.duration * 100.0).round() / 100.0));
            let at = |t, y| plot.point(t / pulse.duration, y);
            let input = [
                at(0.0, 0.0),
                at(0.0, travel),
                at(pulse.release, travel),
                at(pulse.release, 0.0),
                at(pulse.duration, 0.0),
            ];
            plot.pen.extend(Shape::dashed_line(&input, (1.3, TEXT_SOFT), 5.0, 4.0));
            plot.line(vec![
                at(0.0, 0.0),
                at(pulse.up, lock),
                at(pulse.release, lock),
                at(pulse.release + pulse.down, 0.0),
                at(pulse.duration, 0.0),
            ]);
            if let Some(start) = self.test_start {
                let t = (now - start) as f32;
                if t < pulse.duration {
                    plot.marker(t / pulse.duration, pulse.at(t) * lock);
                    ui.ctx().request_repaint();
                } else {
                    self.test_start = None;
                }
            }
        });
        if self.advanced {
            ui.add_space(14.0);
            heading(ui, t!("controls.gamepad.available_lock"), &format!("{:.1}%", response.lock * 100.0));
            panel(ui, |ui| self.lock_chart(ui, settings.stick));
        }
    }

    fn lock_chart(&mut self, ui: &mut Ui, stick: Stick) {
        ui.horizontal(|ui| {
            let fixed = if self.by_slip {
                t!("controls.gamepad.at_speed", speed = format_args!("{:.0}", self.speed))
            } else {
                t!("controls.gamepad.at_slip", slip = deg(self.slip))
            };
            legend(ui, &fixed, false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                kit::segmented(
                    ui,
                    "lock axis",
                    &mut self.by_slip,
                    &[(true, t!("controls.gamepad.slip")), (false, t!("controls.gamepad.speed"))],
                );
            });
        });
        let (label, value, text, max) = if self.by_slip {
            (t!("controls.gamepad.slip_angle"), self.slip, deg(self.slip), 90.0)
        } else {
            (t!("controls.gamepad.forward_speed"), self.speed, format!("{:.0} km/h", self.speed), 350.0)
        };
        let plot = Plot::new(ui, 120.0, 4, true, |x| format!("{}", x * max));
        plot.curve(|x| {
            let (speed, slip) = if self.by_slip { (self.speed, x * max) } else { (x * max, self.slip) };
            stick.preview(steering::fade_speed_mps(speed), slip).lock
        });
        plot.marker(value / max, self.response(stick).lock);
        footer(ui, label, &text);
        if let Some(x) = plot.drag {
            if self.by_slip {
                self.slip = (x * max * 10.0).round() / 10.0;
            } else {
                self.speed = (x * max).round();
            }
        }
    }
}

/// Time for a step from centre to the requested share of available lock, a short hold, then a return to centre.
struct Pulse {
    up: f32,
    release: f32,
    down: f32,
    duration: f32,
}

impl Pulse {
    fn new(stick: Stick, share: f32) -> Self {
        let up = share / stick.rates.rise;
        let down = share / stick.rates.fall;
        let release = (((up + 0.12) * 10.0).ceil() / 10.0).max(0.5);
        let duration = (((release + down + 0.08) * 5.0).ceil() / 5.0).max(1.0);
        Self { up, release, down, duration }
    }

    fn at(&self, t: f32) -> f32 {
        if t < self.up {
            t / self.up
        } else if t <= self.release {
            1.0
        } else if t < self.release + self.down {
            1.0 - (t - self.release) / self.down
        } else {
            0.0
        }
    }
}

fn heading(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).family(medium()).color(TEXT_2));
        right(ui, value);
    });
    ui.add_space(2.0);
}

fn caption(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).size(12.0).color(TEXT_SOFT));
}

fn right(ui: &mut Ui, value: &str) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(value).font(mono(12.0)).color(TEXT_SOFT));
    });
}

fn footer(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        caption(ui, label);
        right(ui, value);
    });
}

fn panel(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    kit::panel(ui, |rows| {
        rows.full(|ui| {
            ui.vertical(|ui| {
                ui.add_space(9.0);
                draw(ui);
                ui.add_space(8.0);
            });
        });
    });
}

fn legend(ui: &mut Ui, label: &str, dashed: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 12.0), Sense::hover());
    let points = [rect.left_center(), rect.right_center()];
    if dashed {
        ui.painter().extend(Shape::dashed_line(&points, (1.0, TEXT_SOFT), 3.0, 2.0));
    } else {
        ui.painter().line_segment(points, (1.5, PROGRESS));
    }
    caption(ui, label);
    ui.add_space(5.0);
}

fn shade(pen: &Painter, r: Rect) {
    if r.width() <= 0.0 {
        return;
    }
    let p = pen.with_clip_rect(r);
    p.rect_filled(r, 0, WARN.gamma_multiply(0.09));
    let mut x = r.left() - r.height();
    while x < r.right() {
        p.line_segment([pos2(x, r.bottom()), pos2(x + r.height(), r.top())], (1.0, WARN.gamma_multiply(0.36)));
        x += 6.0;
    }
}

pub(super) fn icon(ui: &mut Ui, soft: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(22.0, 16.0), Sense::hover());
    ui.painter()
        .add(Shape::line(vec![r.left_top(), r.left_bottom(), r.right_bottom()], (1.0, TEXT_2.gamma_multiply(0.4))));
    let points = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            r.left_bottom() + vec2(r.width() * t, -r.height() * if soft { t * t } else { t })
        })
        .collect();
    ui.painter().add(Shape::line(points, (1.5, LINK)));
}

struct Plot {
    pen: Painter,
    rect: Rect,
    drag: Option<f32>,
}

impl Plot {
    fn new(ui: &mut Ui, height: f32, rows: usize, interactive: bool, tick: impl Fn(f32) -> String) -> Self {
        let (bounds, _) = ui.allocate_exact_size(vec2(ui.available_width(), height + 42.0), Sense::hover());
        let rect = Rect::from_min_max(bounds.min + vec2(39.0, 15.0), bounds.max - vec2(20.0, 27.0));
        let pen = ui.painter().clone();
        let drag = if interactive {
            let r = ui
                .interact(rect.expand(5.0), ui.auto_id_with("plot"), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                .on_hover_text(t!("controls.gamepad.drag_tip"));
            r.interact_pointer_pos()
                .filter(|_| rect.width() > 0.0)
                .map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0))
        } else {
            None
        };
        let plot = Self { pen, rect, drag };
        for i in 0..=rows {
            let y = i as f32 / rows as f32;
            let at = plot.point(0.0, y);
            plot.pen.hline(rect.x_range(), at.y, (1.0, LINE));
            plot.pen.text(at - vec2(6.0, 0.0), Align2::RIGHT_CENTER, format!("{:.0}%", y * 100.0), mono(11.0), TEXT_2);
        }
        for i in 0..=4 {
            let x = i as f32 / 4.0;
            let at = plot.point(x, 0.0);
            plot.pen.vline(at.x, rect.y_range(), (1.0, LINE));
            plot.pen.text(at + vec2(0.0, 5.0), Align2::CENTER_TOP, tick(x), mono(11.0), TEXT_2);
        }
        plot
    }

    fn point(&self, x: f32, y: f32) -> Pos2 {
        self.rect.left_bottom() + vec2(x * self.rect.width(), -y * self.rect.height())
    }

    fn curve(&self, f: impl Fn(f32) -> f32) {
        let points = (0..=200)
            .map(|i| {
                let x = i as f32 / 200.0;
                self.point(x, f(x))
            })
            .collect();
        self.line(points);
    }

    fn line(&self, points: Vec<Pos2>) {
        let mut fill = Mesh::default();
        for (i, &p) in points.iter().enumerate() {
            fill.colored_vertex(p, PROGRESS.gamma_multiply(0.16));
            fill.colored_vertex(pos2(p.x, self.rect.bottom()), PROGRESS.gamma_multiply(0.02));
            if i > 0 {
                let j = i as u32 * 2;
                fill.add_triangle(j - 2, j - 1, j);
                fill.add_triangle(j, j - 1, j + 1);
            }
        }
        self.pen.add(fill);
        self.pen.add(Shape::line(points, (1.8, PROGRESS)));
    }

    fn marker(&self, x: f32, y: f32) {
        let p = self.point(x, y);
        for line in [[self.point(x, 0.0), self.point(x, 1.0)], [self.point(0.0, y), p]] {
            self.pen.extend(Shape::dashed_line(&line, (1.0, PROGRESS.gamma_multiply(0.7)), 3.0, 3.0));
        }
        self.pen.circle_filled(p, 5.5, PANEL);
        self.pen.circle_filled(p, 3.2, PROGRESS);
    }
}

//! The Car setup page's editor of one area: the area's diagram, then each value as a track over its range with the
//! comparison's tick and the stretch between them, its − and + steps (the game's), the number, and the difference.
//! The per-wheel areas edit an axle's two wheels together until they are set apart.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, DragValue, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
};
use rbr_gameplay::setup::{Area, Bounds, Range, Setup, Unit, DIFF_MAPS, MAP_POINTS};
use rbr_lang::t;

use super::charts::{self, Damper, Spring, BASE, DIFF, FRONT, REAR};
use super::values::{edit, find, map_name, values, wheel, Field, WHEEL_AREAS};
use super::SetupPage;
use crate::pages::combo;

/// A value that is not an axle's.
const NEUTRAL: Color32 = Color32::from_rgb(150, 205, 170);
/// A track's width and height.
const TRACK: egui::Vec2 = vec2(160.0, 18.0);
/// The width of the rows' names (an axle, a wheel).
const NAME: f32 = 84.0;

/// A row's name: an axle, or its left (`side` 0) or right wheel.
fn row_name(axle: usize, side: Option<usize>) -> &'static str {
    match (axle, side) {
        (0, None) => t!("setup.row.front"),
        (0, Some(0)) => t!("setup.row.front_left"),
        (0, Some(_)) => t!("setup.row.front_right"),
        (_, None) => t!("setup.row.rear"),
        (_, Some(0)) => t!("setup.row.rear_left"),
        (_, Some(_)) => t!("setup.row.rear_right"),
    }
}

/// What the area sets, under its title.
fn about(area: Area) -> &'static str {
    match area {
        Area::Tyres => t!("setup.about.tyres"),
        Area::Springs => t!("setup.about.springs"),
        Area::Dampers => t!("setup.about.dampers"),
        Area::Geometry => t!("setup.about.geometry"),
        Area::RollBars => t!("setup.about.roll_bars"),
        Area::Brakes => t!("setup.about.brakes"),
        Area::Differentials => t!("setup.about.differentials"),
        Area::Gears => t!("setup.about.gears"),
    }
}

/// The rule of thumb of the value `key` (general, not measured on this car), or what it does where NGP's code says so
/// (`rbr_physics::spring_damper::step`, `rbr_physics::vcu::locks`) or the i20 on the pads shows it, one value changed:
/// - pressure: NGP's factor scales the tyre's stiffness, and 1.8 to 2.6 bar move the limits 1.1 % at most;
/// - ride height: +10 mm of spring length or platform lifts the car about 10 mm, the helper's length 0.4 mm a mm, its
///   rate (5 or 20 N/mm) nothing, as it is closed at rest;
/// - roll bars: at the limit of the steady circle the car slides 13.1°, 10.7° with the front bar doubled, 13.5° with the
///   rear's; under braking in the turn they work the other way round (24°, 33° and 15°), so the hints say "in a steady
///   corner";
/// - brakes: 55 to 70 % on the front moves the slide under braking by less than 1°, the centre diff locking.
///
/// Not checked: the diffs' "less turn-in" (mixed under braking), what is said of the response, the top mount (0.17° of
/// camber a slot on the i20's front).
fn hint(key: &str) -> &'static str {
    match key {
        "Pressure" => t!("setup.hint.pressure"),
        "SpringLength" => t!("setup.hint.spring_length"),
        "SpringStiffness" => t!("setup.hint.spring_rate"),
        "HelperSpringLength" => t!("setup.hint.helper_spring_length"),
        "HelperSpringStiffness" => t!("setup.hint.helper_spring_rate"),
        "DampingBump" => t!("setup.hint.slow_bump"),
        "DampingRebound" => t!("setup.hint.rebound"),
        "DampingBumpHighSpeed" => t!("setup.hint.fast_bump"),
        "BumpHighSpeedBreak" => t!("setup.hint.fast_bump_from"),
        "TopMountSlot" => t!("setup.hint.top_mount"),
        "SteeringRodLength" => t!("setup.hint.toe_rod"),
        "StrutPlatformHeight" => t!("setup.hint.platform_height"),
        "WheelAxisInclination" => t!("setup.hint.axis_inclination"),
        "MaxSteeringLock" => t!("setup.hint.steering_lock"),
        "FrontRollBarStiffness" => t!("setup.hint.front_anti_roll_bar"),
        "RearRollBarStiffness" => t!("setup.hint.rear_anti_roll_bar"),
        "MaxBrakePressureFront" | "MaxBrakePressureRear" => t!("setup.hint.brake_pressure"),
        "CenterDiffHandbrakeRelease" => t!("setup.hint.handbrake_release"),
        "CenterDiffMaxTorque" | "FrontDiffMaxTorque" | "RearDiffMaxTorque" => t!("setup.hint.diff_torque"),
        "LeftFootBrakeThreshold" => t!("setup.hint.left_foot_brake_threshold"),
        _ => "",
    }
}

/// The difference of `now` from `base` as shown, `None` when they are the same: with the unit's decimals, or more
/// when those round it to nothing.
fn difference(unit: Unit, now: f32, base: f32) -> Option<String> {
    (now != base)
        .then(|| format!("{} {}", signed((now - base) * unit.scale, unit.decimals), unit.suffix).trim_end().to_owned())
}

/// `value` with a sign and `decimals` decimals, or up to 3 more when those show 0.
fn signed(value: f32, decimals: usize) -> String {
    let places =
        (decimals..=decimals + 3).find(|&d| (value * 10f32.powi(d as i32)).abs() >= 0.5).unwrap_or(decimals + 3);
    format!("{value:+.places$}")
}

/// The track: the range, the value's fill and knob, the comparison's tick and the stretch between them. A drag or
/// click takes the game's steps toward the pointer (`range` is not fixed).
fn track(ui: &mut Ui, value: &mut f32, base: f32, range: Range, color: Color32) {
    let (rect, response) = ui.allocate_exact_size(TRACK, Sense::click_and_drag());
    let rail = rect.shrink2(vec2(7.0, 0.0));
    let span = range.max - range.min;
    let x_of = |v: f32| rail.left() + rail.width() * ((v - range.min) / span).clamp(0.0, 1.0);
    if let Some(p) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        *value = range.toward(*value, range.min + span * ((p.x - rail.left()) / rail.width()).clamp(0.0, 1.0));
    }
    let painter = ui.painter_at(rect.expand(2.0));
    let y = rect.center().y;
    let bar = Rect::from_min_max(pos2(rail.left(), y - 3.0), pos2(rail.right(), y + 3.0));
    painter.rect_filled(bar, CornerRadius::same(3), ui.visuals().extreme_bg_color);
    let (at, was) = (x_of(*value), x_of(base));
    let fill = Rect::from_min_max(bar.left_top(), pos2(at, bar.bottom()));
    painter.rect_filled(fill, CornerRadius::same(3), color.gamma_multiply(0.45));
    let differs = base != *value;
    if differs {
        let stretch = Rect::from_min_max(pos2(at.min(was), y - 1.5), pos2(at.max(was), y + 1.5));
        painter.rect_filled(stretch, CornerRadius::ZERO, DIFF);
        painter.line_segment([pos2(was, y - 7.0), pos2(was, y + 7.0)], Stroke::new(2.0, BASE));
    }
    let knob = if response.hovered() || response.dragged() { 7.5 } else { 6.5 };
    let ring = if differs { DIFF } else { ui.visuals().widgets.inactive.fg_stroke.color };
    painter.circle(pos2(at, y), knob, color, Stroke::new(1.5, ring));
}

/// A value's controls: − track + number difference; a value the car's options fix is only shown. Whether it
/// changed.
fn controls(ui: &mut Ui, field: &Field, value: &mut f32, base: f32, color: Color32) -> bool {
    let (unit, range) = (field.spec.unit, field.range);
    if field.fixed() {
        ui.label(RichText::new(t!("setup.fixed_value", value = unit.show(*value))).weak());
        return false;
    }
    let before = *value;
    if ui.small_button("−").clicked() {
        *value = range.down(*value);
    }
    track(ui, value, base, range, color);
    if ui.small_button("+").clicked() {
        *value = range.up(*value);
    }
    let mut shown = *value * unit.scale;
    let field = DragValue::new(&mut shown)
        .range(range.min * unit.scale..=range.max * unit.scale)
        .speed(range.step * unit.scale)
        .fixed_decimals(unit.decimals)
        .suffix(format!(" {}", unit.suffix).trim_end().to_owned());
    if ui.add_sized([96.0, 20.0], field).changed() {
        *value = range.toward(*value, shown / unit.scale);
    }
    let text = RichText::new(difference(unit, *value, base).unwrap_or_default()).color(DIFF).size(12.0);
    ui.add_sized([86.0, 20.0], egui::Label::new(text))
        .on_hover_text(t!("setup.compared_value", value = unit.show(base)));
    *value != before
}

/// A value's title line: its label (its range on hover) and its hint.
fn title(ui: &mut Ui, field: &Field) {
    let (spec, range) = (&field.spec, field.range);
    let [min, max, step] = [range.min, range.max, range.step].map(|v| spec.unit.show(v));
    let span = if range.wrap {
        t!("setup.range_wraps", min = min, max = max, step = step)
    } else {
        t!("setup.range", min = min, max = max, step = step)
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(spec.label()).strong()).on_hover_text(span);
        ui.label(RichText::new(hint(&spec.key)).color(crate::theme::TEXT_2).size(12.0));
    });
}

/// A row's name (an axle, a wheel) in its colour, in a column of its own.
fn name(ui: &mut Ui, text: &str, color: Color32) {
    ui.allocate_ui_with_layout(vec2(NAME, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(NAME);
        ui.label(RichText::new(text).color(color));
    });
}

/// A balance between front and rear: the bar split at the front's share, the comparison's tick.
fn balance(ui: &mut Ui, what: &str, front: f32, base: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(360.0_f32.min(ui.available_width()), 26.0), Sense::hover());
    let painter = ui.painter_at(rect.expand(3.0));
    let share = if front.is_finite() { front.clamp(0.0, 1.0) } else { 0.5 };
    let radius = CornerRadius::same(4);
    painter.rect_filled(rect, radius, REAR.gamma_multiply(0.55));
    let split = Rect::from_min_max(rect.left_top(), pos2(rect.left() + rect.width() * share, rect.bottom()));
    painter.rect_filled(split, radius, FRONT.gamma_multiply(0.7));
    painter.rect_stroke(rect, radius, ui.visuals().widgets.noninteractive.bg_stroke, StrokeKind::Inside);
    let differs = base.is_finite() && base != share;
    if differs {
        let x = rect.left() + rect.width() * base.clamp(0.0, 1.0);
        painter.line_segment([pos2(x, rect.top() - 3.0), pos2(x, rect.bottom() + 3.0)], Stroke::new(2.0, DIFF));
    }
    let (font, text) = (FontId::proportional(12.5), Color32::from_gray(235));
    let front_text = t!("setup.percent_front", percent = format_args!("{:.0}", 100.0 * share));
    painter.text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, front_text, font.clone(), text);
    let rear_text = t!("setup.percent_rear", percent = format_args!("{:.0}", 100.0 * (1.0 - share)));
    painter.text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, rear_text, font, text);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(what).weak().size(12.0));
        if differs {
            let delta = t!(
                "setup.balance_difference",
                points = signed(100.0 * (share - base), 1),
                compared = format_args!("{:.0}", 100.0 * base)
            );
            ui.label(RichText::new(delta).color(DIFF).size(12.0));
        }
    });
}

/// The front's share of `front + rear`.
fn share(front: f32, rear: f32) -> f32 {
    front / (front + rear)
}

impl SetupPage {
    pub(super) fn area_ui(&mut self, ui: &mut Ui) {
        let area = self.area;
        let (now, base) = (values(&self.draft), values(&self.base));
        let inside: Vec<usize> = (0..self.fields.len()).filter(|&i| self.fields[i].spec.area == area).collect();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(area.name())
                    .font(egui::FontId::new(16.0, crate::theme::semibold()))
                    .color(crate::theme::TEXT),
            );
            if inside.iter().any(|&i| now[i] != base[i]) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let back = crate::kit::link(ui, t!("setup.reset_area")).on_hover_text(t!("setup.reset_area_tip"));
                    if back.clicked() {
                        edit(&mut self.draft, &self.base, |now, base| inside.iter().for_each(|&i| now[i] = base[i]));
                    }
                });
            }
        });
        ui.label(RichText::new(about(area)).color(crate::theme::TEXT_2));
        ui.add_space(6.0);
        self.diagram(ui, area);
        ui.add_space(8.0);
        match area {
            Area::Gears => self.gears_ui(ui),
            _ if WHEEL_AREAS.contains(&area) => self.wheel_rows(ui, area),
            _ => self.rows(ui, area),
        }
        if area == Area::Differentials {
            ui.add_space(10.0);
            self.maps_ui(ui);
        }
    }

    /// The area's diagram, above its values.
    fn diagram(&self, ui: &mut Ui, area: Area) {
        let (draft, base) = (&self.draft, &self.base);
        match area {
            Area::Springs => {
                let spring = |s: &Setup, w: usize| {
                    let c = &s.corners[w];
                    Spring {
                        length: c.spring_length,
                        rate: c.spring_stiffness,
                        helper_length: c.helper_spring_length,
                        helper_rate: c.helper_spring_stiffness,
                    }
                };
                let rate = |s: &Setup| {
                    let c = &s.corners;
                    share(c[0].spring_stiffness + c[1].spring_stiffness, c[2].spring_stiffness + c[3].spring_stiffness)
                };
                let (now, was) = ([spring(draft, 0), spring(draft, 2)], [spring(base, 0), spring(base, 2)]);
                charts::springs(ui, now, was, vec2(320.0, 220.0));
                balance(ui, t!("setup.balance.spring_rate"), rate(draft), rate(base));
            }
            Area::Dampers => {
                let damper = |s: &Setup, w: usize| {
                    let c = &s.corners[w];
                    Damper {
                        bump: c.bump,
                        rebound: c.rebound,
                        fast_bump: c.fast_bump,
                        fast_from: c.fast_bump_threshold,
                    }
                };
                let (now, was) = ([damper(draft, 0), damper(draft, 2)], [damper(base, 0), damper(base, 2)]);
                charts::dampers(ui, now, was, vec2(ui.available_width().min(520.0), 230.0));
            }
            Area::Geometry => {
                let camber = |s: &Setup| s.corners.map(|c| c.axis_inclination);
                charts::camber(ui, camber(draft), camber(base), vec2(320.0, 220.0));
                ui.label(RichText::new(t!("setup.camber_note")).weak().size(12.0));
            }
            Area::RollBars => {
                let bars = |s: &Setup| share(s.front_roll_bar, s.rear_roll_bar);
                balance(ui, t!("setup.balance.anti_roll"), bars(draft), bars(base));
            }
            Area::Brakes => {
                let brakes = |s: &Setup| share(s.front_brake_pressure, s.rear_brake_pressure);
                balance(ui, t!("setup.balance.brakes"), brakes(draft), brakes(base));
            }
            Area::Tyres | Area::Differentials | Area::Gears => {}
        }
    }

    /// The values of an area without wheels (the diff maps' knots left out), one row each.
    fn rows(&mut self, ui: &mut Ui, area: Area) {
        let fields = &self.fields;
        edit(&mut self.draft, &self.base, |now, base| {
            for (i, field) in fields.iter().enumerate() {
                let spec = &field.spec;
                if spec.area != area || spec.index.is_some() || !matches!(spec.bounds, Bounds::Triple(_)) {
                    continue;
                }
                title(ui, field);
                let color = match spec.key.as_str() {
                    key if key.contains("Front") => FRONT,
                    key if key.contains("Rear") => REAR,
                    _ => NEUTRAL,
                };
                ui.horizontal(|ui| {
                    ui.add_space(NAME);
                    controls(ui, field, &mut now[i], base[i], color);
                });
                ui.add_space(6.0);
            }
        });
    }

    /// The values of an area per wheel: a row per axle while its wheels are set together and agree, else per wheel.
    fn wheel_rows(&mut self, ui: &mut Ui, area: Area) {
        let fields = &self.fields;
        let linked = &mut self.linked[WHEEL_AREAS.iter().position(|a| *a == area).unwrap_or(0)];
        let mut join = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("setup.set_together")).weak());
            for (axle, linked) in linked.iter_mut().enumerate() {
                let on = *linked;
                let tip = if on { t!("setup.set_apart_tip") } else { t!("setup.set_together_tip") };
                if ui.selectable_label(on, row_name(axle, None)).on_hover_text(tip).clicked() {
                    *linked = !on;
                    join = (!on).then_some(axle);
                }
            }
        });
        ui.add_space(4.0);
        let keys: Vec<&str> =
            fields.iter().filter(|f| f.spec.area == area && f.spec.index == Some(0)).map(|f| &f.spec.key[..]).collect();
        edit(&mut self.draft, &self.base, |now, base| {
            if let Some(axle) = join {
                for key in &keys {
                    if let Some((i, j)) = wheel(fields, area, key, axle * 2).and_then(|i| Some((i, fields[i].pair?))) {
                        now[j] = now[i];
                    }
                }
            }
            for key in &keys {
                let Some(first) = wheel(fields, area, key, 0) else { continue };
                title(ui, &fields[first]);
                for axle in 0..2 {
                    let Some(left) = wheel(fields, area, key, axle * 2) else { continue };
                    let color = [FRONT, REAR][axle];
                    let rows: Vec<(&str, usize, Option<usize>)> = match fields[left].pair {
                        Some(right) if linked[axle] && now[left] == now[right] => {
                            vec![(row_name(axle, None), left, Some(right))]
                        }
                        right => [Some(left), right]
                            .into_iter()
                            .enumerate()
                            .filter_map(|(side, i)| Some((row_name(axle, Some(side)), i?, None)))
                            .collect(),
                    };
                    for (text, i, also) in rows {
                        ui.horizontal(|ui| {
                            name(ui, text, color);
                            if controls(ui, &fields[i], &mut now[i], base[i], color) {
                                also.into_iter().for_each(|j| now[j] = now[i]);
                            }
                        });
                    }
                }
                ui.add_space(6.0);
            }
        });
    }

    /// The diff maps: one at a time, its pedal and speed curves dragged, its knots as numbers below.
    fn maps_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("setup.lock_map")).strong());
            for (m, map_name) in (0..DIFF_MAPS.len()).map(|m| (m, map_name(m))) {
                let differs = self.draft.diff_maps[m] != self.base.diff_maps[m];
                let text = if differs {
                    RichText::new(format!("{map_name} •")).color(DIFF)
                } else {
                    RichText::new(map_name)
                };
                if ui.selectable_label(self.map == m, text).clicked() {
                    self.map = m;
                }
            }
        });
        let m = self.map;
        let range_of = |key: &str| {
            let at = find(&self.fields, &format!("{}{key}_00", DIFF_MAPS[m]));
            at.map_or(Range { min: 0.0, max: 0.0, step: 0.0, wrap: false }, |i| self.fields[i].range)
        };
        let (lock, factor) = (range_of("DiffThrottle"), range_of("SpeedMapFactor"));
        let d = &self.draft;
        let torque = [d.center_diff_torque, d.center_diff_torque, d.front_diff_torque, d.rear_diff_torque][m];
        let width = ui.available_width();
        let wide = width >= 760.0;
        let size = if wide { vec2((width - 12.0) / 2.0, 220.0) } else { vec2(width.min(520.0), 220.0) };
        let (map, base) = (&mut self.draft.diff_maps[m], &self.base.diff_maps[m]);
        let layout =
            if wide { egui::Layout::left_to_right(egui::Align::Min) } else { egui::Layout::top_down(egui::Align::Min) };
        ui.with_layout(layout, |ui| {
            charts::pedal_locks(ui, map, base, lock, torque, size);
            charts::speed_locks(ui, map, base, factor, size);
        });
        egui::CollapsingHeader::new(t!("setup.map_knots")).id_salt("setup-map-knots").show(ui, |ui| self.knots_ui(ui));
    }

    fn knots_ui(&mut self, ui: &mut Ui) {
        let fields = &self.fields;
        let map: Vec<usize> = (0..fields.len())
            .filter(|&i| fields[i].spec.area == Area::Differentials && fields[i].spec.index == Some(self.map))
            .collect();
        edit(&mut self.draft, &self.base, |now, base| {
            egui::Grid::new("setup-map").num_columns(MAP_POINTS + 1).spacing([6.0, 6.0]).show(ui, |ui| {
                ui.label(t!("setup.knots_pedal"));
                for n in 0..MAP_POINTS {
                    ui.label(format!("{}", n * 10));
                }
                ui.end_row();
                let names = [
                    t!("setup.knots_throttle"),
                    t!("setup.knots_brake"),
                    t!("setup.knots_speed"),
                    t!("setup.knots_speed_factor"),
                ];
                for (row, row_name) in map.chunks(MAP_POINTS).zip(names) {
                    ui.label(format!("{row_name} ({})", fields[row[0]].spec.unit.suffix));
                    for &i in row {
                        let (unit, range) = (fields[i].spec.unit, fields[i].range);
                        let mut shown = now[i] * unit.scale;
                        let cell = DragValue::new(&mut shown)
                            .range(range.min * unit.scale..=range.max * unit.scale)
                            .speed(range.step * unit.scale)
                            .fixed_decimals(unit.decimals);
                        let response = ui.add_enabled(!fields[i].fixed(), cell);
                        if now[i] != base[i] {
                            let mark = Stroke::new(1.0, DIFF);
                            ui.painter().rect_stroke(
                                response.rect.expand(1.0),
                                CornerRadius::same(3),
                                mark,
                                StrokeKind::Outside,
                            );
                        }
                        if response.changed() {
                            now[i] = range.toward(now[i], shown / unit.scale);
                        }
                    }
                    ui.end_row();
                }
            });
        });
    }

    /// The drop gear: a card per option with its teeth and ratio, the ratio's bar against the longest.
    fn gears_ui(&mut self, ui: &mut Ui) {
        let Some(field) = find(&self.fields, "DropGearId").map(|i| &self.fields[i]) else { return };
        let range = field.range;
        let gears = self.car.as_ref().map_or(&[][..], |c| &c.gears[..]);
        let ids: Vec<u32> = (range.min as u32..=range.max as u32).collect();
        let ratio = |id: u32| gears.iter().find(|g| g.0 == id).filter(|g| g.2 > 0.0).map(|&(_, p, g)| p / g);
        let teeth = |id: u32| gears.iter().find(|g| g.0 == id).map_or(format!("{id}"), |&(_, p, g)| format!("{p}:{g}"));
        let longest = ids.iter().filter_map(|&id| ratio(id)).fold(0.0_f32, f32::max);
        if ids.len() > 12 || longest <= 0.0 {
            // Without the teeth, or with very many options: the plain list.
            ui.horizontal(|ui| {
                ui.label(t!("setup.value.drop_gear"));
                ui.add_enabled_ui(!field.fixed(), |ui| {
                    combo(ui, "drop-gear", None, &mut self.draft.drop_gear, &ids, teeth)
                });
            });
            return;
        }
        ui.label(RichText::new(t!("setup.value.drop_gear")).strong());
        if field.fixed() {
            ui.label(RichText::new(t!("setup.fixed")).weak());
        }
        ui.add_space(4.0);
        let mut pick = None;
        for id in ids {
            let (on, was) = (self.draft.drop_gear == id, self.base.drop_gear == id);
            let (rect, response) = ui.allocate_exact_size(vec2(440.0, 30.0), Sense::click());
            let visuals = ui.visuals();
            let fill = match (on, response.hovered() && !field.fixed()) {
                (true, _) => visuals.selection.bg_fill,
                (false, true) => visuals.widgets.hovered.weak_bg_fill,
                (false, false) => visuals.faint_bg_color,
            };
            let ring = if was && !on { Stroke::new(1.5, DIFF) } else { Stroke::NONE };
            let painter = ui.painter();
            painter.rect(rect, CornerRadius::same(5), fill, ring, StrokeKind::Inside);
            let r = ratio(id).unwrap_or(0.0);
            let bar = Rect::from_min_size(rect.left_top() + vec2(130.0, 11.0), vec2(220.0 * r / longest, 8.0));
            painter.rect_filled(bar, CornerRadius::same(2), FRONT.gamma_multiply(if on { 1.0 } else { 0.5 }));
            let text = if on { Color32::WHITE } else { visuals.text_color() };
            let left = rect.left_center();
            painter.text(left + vec2(10.0, 0.0), Align2::LEFT_CENTER, teeth(id), FontId::proportional(14.0), text);
            painter.text(
                left + vec2(64.0, 0.0),
                Align2::LEFT_CENTER,
                format!("{r:.2}:1"),
                FontId::proportional(12.0),
                text,
            );
            if was && !on {
                let at = rect.right_center() - vec2(10.0, 0.0);
                painter.text(at, Align2::RIGHT_CENTER, t!("setup.compared"), FontId::proportional(11.0), DIFF);
            }
            if response.clicked() && !field.fixed() {
                pick = Some(id);
            }
            ui.add_space(2.0);
        }
        if let Some(id) = pick {
            self.draft.drop_gear = id;
        }
    }
}

/// Each per-wheel area's axles ([`WHEEL_AREAS`]) set together where the setup's left and right all agree.
pub(super) fn linked_for(setup: &Setup, fields: &[Field]) -> [[bool; 2]; 4] {
    let list = values(setup);
    WHEEL_AREAS.map(|area| {
        let apart = |axle: usize| {
            fields.iter().enumerate().any(|(i, f)| {
                f.spec.area == area && f.spec.index == Some(axle * 2) && f.pair.is_some_and(|j| list[j] != list[i])
            })
        };
        [!apart(0), !apart(1)]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `ui` in a fixed area at the top left for each pass's pointer events.
    fn passes(passes: &[Vec<egui::Event>], mut draw: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        for events in passes {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 100.0))),
                events: events.clone(),
                ..Default::default()
            };
            let mut output = ctx.run_pass(input, |ctx| {
                egui::Area::new(egui::Id::unique("track")).fixed_pos(egui::Pos2::ZERO).show(ctx, |ui| draw(ui));
            });
            output.textures_delta.clear();
        }
    }

    fn click(x: f32) -> Vec<Vec<egui::Event>> {
        let pos = egui::pos2(x, TRACK.y / 2.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![vec![], vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], vec![]]
    }

    /// A click on the track takes the game's steps toward it: three quarters along 0..1 by 0.1 from 0.2 is 0.7 or
    /// 0.8, never a value between the steps.
    #[test]
    fn a_click_on_the_track_steps_toward_it() {
        let range = Range { min: 0.0, max: 1.0, step: 0.1, wrap: false };
        let mut value = 0.2;
        let x = 7.0 + (TRACK.x - 14.0) * 0.75;
        passes(&click(x), |ui| track(ui, &mut value, 0.2, range, FRONT));
        let steps = (value - 0.2) / 0.1;
        assert!((steps - steps.round()).abs() < 1e-4 && (0.69..=0.81).contains(&value), "{value}");
        assert_eq!(value, range.toward(0.2, 0.75));
    }

    #[test]
    fn a_difference_shows_more_decimals_rather_than_none() {
        assert_eq!(signed(0.6, 0), "+1");
        assert_eq!(signed(0.46, 0), "+0.5");
        assert_eq!(signed(-0.02, 1), "-0.02");
        assert_eq!(signed(0.0001, 0), "+0.000");
    }
}

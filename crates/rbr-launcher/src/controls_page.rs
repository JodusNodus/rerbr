//! The Controls page: the wheel, pedals and shifter first, then the wheel's other buttons and its force feedback, and
//! the keyboard's keys last, collapsed. The launcher opens on it when a wheel is connected and nothing drives from one
//! yet (ours).
//!
//! A binding is set by moving the input on a joystick (`rbr_input::devices`, evdev on Linux): the first button
//! pressed or axis moved from where it was when the capture began (steering and the analog pedal/handbrake actions
//! take a tenth of the axis' range, the rest a quarter). The steering takes an axis only: turning left binds both
//! steering actions to it. Analog actions (throttle, brake, clutch, handbrake) prefer an axis over a button across a
//! short window so gamepads that also report a digital trigger button early in the pull (such as the DualSense Edge)
//! bind their analog trigger axis. Each input keeps the device it came from. A pedal or the steering moving the other
//! way from the game's (a pedal resting at the other end) sets its channel's invert (`input.ini`'s,
//! `Bindings::invert`).

mod gamepad;

use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Align, ComboBox, DragValue, Layout, RichText, Ui};
use rbr_formats::car_pack::SLOT;
use rbr_formats::rsf::settings::{personal, Sources};
use rbr_formats::saves::action_map::Object;
use rbr_formats::saves::edit_text;
use rbr_gameplay::poll::Invert;
use rbr_gameplay::steering;
use rbr_input::bindings::{self, Action, Bindings, Device, PadInput};
use rbr_input::devices::{values, Joysticks};
use rbr_input::ffb;
use rbr_input::shifter::Shifting;
use rbr_input::soft_lock::SoftLock;
use rbr_input::wheel_rotation::{self, Wheel};
use rbr_lang::t;
use rbr_render::hud::ffb_page::smoothing_help;
use winit::keyboard::KeyCode;

use crate::catalog::Car;
use crate::kit::{self, Rows};
use crate::responsive;
use crate::settings_page::{label_cell, row_tip};
use crate::theme::{medium, mono, GOOD, INPUT, LINK, PROGRESS, TEXT, TEXT_2, TEXT_3, TEXT_LABEL, WARN};

/// A device binding being captured: its action, every joystick's values when capture began (`None` for an axis that
/// had not reported yet: it rests where it first does, [`Joysticks::first`]), and any button candidate held briefly
/// while waiting to see if an analog axis moves on the same pull.
struct PadCapture {
    action: Action,
    rest: Vec<Vec<(Object, Option<f32>)>>,
    pending: Option<(Moved, Instant)>,
}

/// A binding being set.
enum Capture {
    Key(Action),
    Pad(PadCapture),
}

/// How long an analog action holds a newly pressed button before committing it, so a trigger's digital button
/// (`BTN_TL2`/`BTN_TR2`) does not beat its analog axis (`ABS_Z`/`ABS_RZ`) during the start of a pull.
const AXIS_PREFER_WINDOW: Duration = Duration::from_millis(200);

/// The wheel and pedals rows.
const WHEEL: [Action; 5] = [Action::SteerLeft, Action::Throttle, Action::Brake, Action::Clutch, Action::Handbrake];

/// The shifter rows.
const SHIFTER: [Action; 10] = [
    Action::GearUp,
    Action::GearDown,
    Action::Reverse,
    Action::Gear1,
    Action::Gear2,
    Action::Gear3,
    Action::Gear4,
    Action::Gear5,
    Action::Gear6,
    Action::Gear7,
];

/// How the wheel's, the shifter's and the buttons' rows name an action.
fn row_label(action: Action) -> &'static str {
    match action {
        Action::SteerLeft => t!("controls.row.steering"),
        Action::Throttle => t!("controls.row.throttle"),
        Action::Brake => t!("controls.row.brake"),
        Action::Clutch => t!("controls.row.clutch"),
        Action::Handbrake => t!("controls.row.handbrake"),
        Action::GearUp => t!("controls.row.shift_up"),
        Action::GearDown => t!("controls.row.shift_down"),
        Action::Reverse => t!("controls.row.reverse"),
        Action::Gear1 => t!("controls.row.gear_1"),
        Action::Gear2 => t!("controls.row.gear_2"),
        Action::Gear3 => t!("controls.row.gear_3"),
        Action::Gear4 => t!("controls.row.gear_4"),
        Action::Gear5 => t!("controls.row.gear_5"),
        Action::Gear6 => t!("controls.row.gear_6"),
        Action::Gear7 => t!("controls.row.gear_7"),
        Action::Pause => t!("controls.row.pause"),
        Action::Restart => t!("controls.row.restart"),
        Action::CallForHelp => t!("controls.row.call_for_help"),
        Action::LookBack => t!("controls.row.look_back"),
        Action::Camera => t!("controls.row.change_camera"),
        Action::Wipers => t!("controls.row.wipers"),
        Action::Headlights => t!("controls.row.headlights"),
        Action::GaugeMode => t!("controls.row.gauge_mode"),
        Action::Ignition => t!("controls.row.ignition"),
        Action::Neutral => t!("controls.row.neutral"),
        Action::SteerRight => action.label(),
    }
}

/// How often the joysticks are looked for again while nothing is being set (a wheel plugged in).
const RESCAN: Duration = Duration::from_secs(2);

/// The force feedback: on or off, the strength, the direction, the smoothing and NGP's sensitivity per surface. The
/// strength and the smoothing are written to the settings file at once, as the pause
/// menu's Force feedback page does while driving.
fn ffb_ui(rows: &mut Rows, ffb: &mut ffb::Options, settings: &Path, read_only: bool) {
    rows.switch_row(t!("controls.force_feedback"), None, &mut ffb.settings.enabled);
    let on = ffb.settings.enabled;
    rows.row(t!("controls.strength"), |ui| {
        ui.add_enabled_ui(on, |ui| {
            let strength =
                ui.add(DragValue::new(&mut ffb.settings.strength).range(0.0..=1.0).speed(0.01).fixed_decimals(2));
            if strength.on_hover_text(t!("controls.strength_tip")).changed() && !read_only {
                write_ffb(settings, "strength", &ffb.settings.strength.to_string());
            }
        });
    });
    rows.disabled_if(!on, |rows| rows.switch_row(t!("controls.inverse"), None, &mut ffb.settings.inverse));
    rows.row(t!("controls.smoothing"), |ui| {
        ui.add_enabled_ui(on, |ui| {
            // "off" at 0, else the milliseconds; typed in with or without the unit.
            let smoothing = DragValue::new(&mut ffb.smoothing)
                .range(ffb::SMOOTHING_RANGE)
                .custom_formatter(
                    |ms, _| if ms == 0.0 { t!("controls.smoothing_off").into() } else { format!("{ms} ms") },
                )
                .custom_parser(|text| match text.trim().trim_end_matches("ms").trim() {
                    off if off == "off" || off == t!("controls.smoothing_off") => Some(0.0),
                    ms => ms.parse().ok(),
                });
            if ui.add(smoothing).on_hover_text(smoothing_help()).changed() && !read_only {
                write_ffb(settings, "smoothing", &ffb.smoothing.to_string());
            }
        });
    });
    rows.hint(t!("controls.strength_tip"));
    rows.full(|ui| {
        ui.add_enabled_ui(on, |ui| {
            ui.label(RichText::new(t!("controls.sensitivity")).color(TEXT_LABEL))
                .on_hover_text(t!("controls.sensitivity_tip"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (value, surface) in ffb.sensitivity.iter_mut().zip(ffb::SURFACES).rev() {
                    ui.add(
                        DragValue::new(value)
                            .range(ffb::SENSITIVITY_RANGE)
                            .prefix(format!("{} ", ffb::surface_label(surface))),
                    )
                    .on_hover_text(t!("controls.sensitivity_tip"));
                }
            });
        });
    });
}

/// Writes `key` (the strength, the smoothing) into the settings file's `[ffb]`, the rest of the file kept.
fn write_ffb(settings: &Path, key: &str, value: &str) {
    if let Err(e) = edit_text(settings, |file| rbr_formats::ini::set_value(file, "ffb", key, value)) {
        eprintln!("launcher: {}: {e}", settings.display());
    }
}

/// Each car's own force-feedback sensitivity (`[ffb_cars]`, `ffb::CarSensitivity`): one row per listed car (its
/// name when a car of `cars` has the key, else the key itself), the Drive page's selected car `car` added with the
/// global values, and RSF's own per-car sensitivities imported. Every edit is written to the settings file at once
/// (the pause menu's Force feedback page writes the same section while driving).
#[allow(clippy::too_many_arguments)]
fn ffb_cars_ui(
    ui: &mut Ui,
    on: bool,
    global: [i32; 3],
    linearity: i32,
    ffb_cars: &mut ffb::CarSensitivity,
    loads: &ffb::Loads,
    cars: &[Car],
    car: usize,
    root: &str,
    settings: &Path,
    read_only: bool,
    ffb_status: &mut Option<String>,
    search: &mut String,
) {
    ui.add_space(14.0);
    let title = RichText::new(t!("controls.ffb_per_car", number = ffb_cars.cars.len()))
        .size(12.0)
        .family(medium())
        .color(TEXT_2);
    egui::CollapsingHeader::new(title).id_salt("ffb-cars").default_open(false).show(ui, |ui| {
        ui.add_enabled_ui(on && !read_only, |ui| {
            kit::hint(ui, t!("controls.ffb_per_car_hint"));
            ui.add_space(4.0);
            let mut changed = false;
            kit::panel(ui, |rows| {
                rows.full(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut *search)
                            .hint_text(t!("controls.search_cars"))
                            .desired_width(ui.available_width()),
                    );
                });
                let search = search.trim().to_lowercase();
                let mut remove: Option<String> = None;
                for (key, values) in ffb_cars.cars.iter_mut() {
                    let name = car_display(key, cars);
                    if !name.to_lowercase().contains(&search) {
                        continue;
                    }
                    rows.full(|ui| {
                        label_cell(ui, 150.0, &name);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button(t!("common.remove")).clicked() {
                                remove = Some(key.clone());
                            }
                            for (k, (value, surface)) in values.iter_mut().zip(ffb::SURFACES).enumerate().rev() {
                                let help = match maxed_out(loads, key, k, *value, linearity) {
                                    Some(n) => {
                                        format!(
                                            "{}\n\n{}",
                                            t!("controls.sensitivity_tip"),
                                            t!("controls.maxed_out", percent = n)
                                        )
                                    }
                                    None => t!("controls.sensitivity_tip").to_owned(),
                                };
                                changed |= ui
                                    .add(
                                        DragValue::new(value)
                                            .range(ffb::SENSITIVITY_RANGE)
                                            .prefix(format!("{} ", ffb::surface_label(surface))),
                                    )
                                    .on_hover_text(help)
                                    .changed();
                            }
                        });
                    });
                }
                if let Some(key) = remove {
                    ffb_cars.cars.remove(&key);
                    changed = true;
                }
                let selected = cars.get(car);
                let key = selected.map(|c| c.key.clone());
                let listed = key.as_ref().is_some_and(|k| ffb_cars.cars.contains_key(k));
                rows.full(|ui| {
                    let name = selected.map(|c| c.name.as_str()).unwrap_or("?");
                    if ui
                        .add_enabled(!listed, egui::Button::new(t!("controls.add_selected_car", name = name)))
                        .on_hover_text(t!("controls.add_selected_car_tip"))
                        .clicked()
                    {
                        if let Some(key) = key.clone() {
                            ffb_cars.cars.insert(key, global);
                            changed = true;
                        }
                    }
                    if ui
                        .add_enabled(has_rsf_settings(root), egui::Button::new(t!("controls.import_from_rsf")))
                        .on_hover_text(t!("controls.import_tip"))
                        .clicked()
                    {
                        let n = import_ffb_cars(root, cars, global, ffb_cars);
                        *ffb_status = Some(t!("controls.imported_from_rsf", count = n));
                        changed |= n > 0;
                    }
                });
                rows.hint(t!("controls.ffb_per_car_help"));
                if let Some(status) = &*ffb_status {
                    rows.hint(status);
                }
            });
            if changed {
                write_ffb_cars(settings, ffb_cars);
            }
        });
    });
}

/// How often the wheel maxed out, percent, at `value` and `linearity`, over car `key`'s tracked driving on `surface`
/// (`ffb::load`), with enough of it.
fn maxed_out(loads: &ffb::Loads, key: &str, surface: usize, value: i32, linearity: i32) -> Option<i32> {
    let load = loads.of(key, surface).filter(|l| l.seconds() >= ffb::load::ADVICE_SECONDS)?;
    load.maxed_out(value, linearity).map(|share| (share * 100.0).round() as i32)
}

/// A per-car key as the player reads it: the car's name when a car of `cars` has the key, else the key itself.
fn car_display(key: &str, cars: &[Car]) -> String {
    cars.iter().find(|car| car.key == key).map(|car| car.name.clone()).unwrap_or_else(|| key.to_owned())
}

/// Writes `cars` into the settings file's `[ffb_cars]` section, the rest of the file kept.
fn write_ffb_cars(settings: &Path, cars: &ffb::CarSensitivity) {
    if let Err(e) = edit_text(settings, |file| cars.replace_in(file)) {
        eprintln!("launcher: {}: {e}", settings.display());
    }
}

/// Whether the game folder `root` holds RSF's files to import from (`rsfdata/`).
fn has_rsf_settings(root: &str) -> bool {
    Path::new(root.trim()).join("rsfdata").is_dir()
}

/// RSF's own per-car sensitivities for the RSF cars of `cars`, resolved as the removed import did (a surface RSF
/// leaves empty filled from the install's global). Adds the cars that differ from `global`, overwriting their
/// entries, and returns how many were added.
fn import_ffb_cars(root: &str, cars: &[Car], global: [i32; 3], ffb_cars: &mut ffb::CarSensitivity) -> usize {
    let root = Path::new(root.trim());
    let sources = Sources::install(root, 0);
    let personal_ini = std::fs::read(root.join("rallysimfans_personal.ini"))
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let mut imported = 0;
    for car in cars {
        let crate::catalog::Physics::Pack(_) = car.physics else { continue };
        let Some(id) = car.rsf_id else { continue };
        let own = Sources { car: personal(&personal_ini, id), ..sources.clone() }.resolve(SLOT).sensitivity;
        if own != global {
            ffb_cars.cars.insert(car.key.clone(), own);
            imported += 1;
        }
    }
    imported
}

/// The rows' label column, the input button's and the live meter's widths.
const ROW_LABEL: f32 = 104.0;
const BUTTON_WIDTH: f32 = 204.0;
/// The narrowest a binding's input button goes before the column itself stacks.
const MIN_BUTTON_WIDTH: f32 = 80.0;
const METER: f32 = 60.0;

/// The other actions a wheel button can drive.
const BUTTONS: [Action; 10] = [
    Action::Pause,
    Action::Restart,
    Action::CallForHelp,
    Action::LookBack,
    Action::Camera,
    Action::Wipers,
    Action::Headlights,
    Action::GaugeMode,
    Action::Ignition,
    Action::Neutral,
];

/// An input that moved: which, and whether its value went up.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Moved {
    input: PadInput,
    up: bool,
}

/// The channel an action's axis drives, as `invert axes` names it.
fn invert_flag(invert: &mut Invert, action: Action) -> Option<&mut bool> {
    Some(match action {
        Action::SteerLeft => &mut invert.steering,
        Action::Throttle => &mut invert.throttle,
        Action::Brake => &mut invert.brake,
        Action::Handbrake => &mut invert.handbrake,
        Action::Clutch => &mut invert.clutch,
        _ => return None,
    })
}

/// Whether `action` can be modulated by an analog axis and should prefer an axis over a button during capture.
fn prefers_axis(action: Action) -> bool {
    matches!(action, Action::Throttle | Action::Brake | Action::Clutch | Action::Handbrake)
}

/// One device object's rest and current values during binding capture.
struct CaptureObject {
    object: Object,
    rest: Option<f32>,
    value: f32,
}

/// Evaluates one poll step of device capture against `devices`. Axes are checked before buttons; on [`prefers_axis`]
/// actions, a button press is held up to [`AXIS_PREFER_WINDOW`] (or until released) so an analog trigger axis moving
/// slightly later in the same pull still wins.
fn step_pad_capture(
    action: Action,
    pending: &mut Option<(Moved, Instant)>,
    now: Instant,
    devices: &[(Device, Vec<CaptureObject>)],
) -> Option<Moved> {
    let steering = action == Action::SteerLeft;
    let prefer_axis = prefers_axis(action);
    let axis_threshold = if steering || prefer_axis { bindings::STEER_MOVE } else { bindings::PRESS };
    for (device, objects) in devices {
        if let Some(moved) = objects.iter().find_map(|&CaptureObject { object, rest, value }| {
            let Object::Axis(_) = object else { return None };
            let r = rest?;
            ((value - r).abs() > axis_threshold)
                .then_some(Moved { input: PadInput { device: *device, object }, up: value > r })
        }) {
            *pending = None;
            return Some(moved);
        }
    }
    if steering {
        return None;
    }
    let moved_button = devices.iter().find_map(|(device, objects)| {
        objects.iter().find_map(|&CaptureObject { object, rest, value }| {
            let Object::Button(_) = object else { return None };
            let r = rest?;
            ((value - r).abs() > bindings::PRESS)
                .then_some(Moved { input: PadInput { device: *device, object }, up: value > r })
        })
    });
    if !prefer_axis {
        return moved_button;
    }
    match *pending {
        None => {
            if let Some(button) = moved_button {
                *pending = Some((button, now));
            }
            None
        }
        Some((candidate, since)) => {
            let still_pressed = devices.iter().any(|(device, objects)| {
                *device == candidate.input.device
                    && objects.iter().any(|&CaptureObject { object, rest, value }| {
                        object == candidate.input.object && rest.is_some_and(|r| (value - r).abs() > bindings::PRESS)
                    })
            });
            if !still_pressed || now.duration_since(since) >= AXIS_PREFER_WINDOW {
                *pending = None;
                Some(candidate)
            } else {
                None
            }
        }
    }
}

/// Sets `action`'s device input; turning left sets both steering actions to the axis. An axis that went up as
/// the input was pressed or turned left is inverted: the game's steering is negative to the left, and its pedals
/// read `(1 - v) / 2`. A button is not.
fn bind(bindings: &mut Bindings, action: Action, moved: Moved) {
    bindings.actions[action as usize].pad = Some(moved.input);
    if action == Action::SteerLeft {
        bindings.actions[Action::SteerRight as usize].pad = Some(moved.input);
    }
    if let Some(flag) = invert_flag(&mut bindings.invert, action) {
        *flag = moved.input.is_axis() && moved.up;
    }
}

/// The action's live value from the joysticks' values, as the drive reads it: the steering -1..1, the rest 0..1.
fn live_value(bindings: &Bindings, action: Action, value: f32) -> f32 {
    if !bindings.get(action).pad.is_some_and(PadInput::is_axis) {
        return value;
    }
    let mut invert = bindings.invert;
    let inverted = invert_flag(&mut invert, action).is_some_and(|f| *f);
    match (action, inverted) {
        (Action::SteerLeft, false) => value,
        (Action::SteerLeft, true) => -value,
        (_, true) => (1.0 + value) / 2.0,
        (_, false) => (1.0 - value) / 2.0,
    }
}

/// Whether nothing drives from a wheel yet: no steering or pedal input bound.
pub fn unbound(bindings: &Bindings) -> bool {
    [Action::SteerLeft, Action::SteerRight, Action::Throttle, Action::Brake]
        .iter()
        .all(|&a| bindings.get(a).pad.is_none())
}

pub struct ControlsPage {
    pub(crate) gamepad: gamepad::Gamepad,
    capture: Option<Capture>,
    /// The page was shown at the first start, for a wheel nothing drives from yet.
    offered: bool,
    /// The joysticks connected, and when they were last looked for. Opened at the first [`ControlsPage::poll`], on the
    /// launcher's main thread (`rbr_input::sdl`): not at the page's making, which tests do on parallel threads.
    joysticks: Option<Joysticks>,
    scanned: Instant,
    /// The wheels whose rotation can be set, as last read, or why the last set failed.
    wheels: Result<Vec<Wheel>, String>,
    /// The last "Import from RSF"'s summary.
    ffb_status: Option<String>,
    /// The per-car force feedback list's search text.
    ffb_search: String,
    /// The force-feedback devices connected when the device list was last opened.
    ffb_devices: Vec<String>,
    /// The last drive's force feedback: the device it drove, or why there was none ([`last_ffb`]).
    ffb_last: Option<Result<String, String>>,
}

impl ControlsPage {
    pub fn new() -> ControlsPage {
        ControlsPage {
            gamepad: gamepad::Gamepad::default(),
            capture: None,
            offered: false,
            joysticks: None,
            scanned: Instant::now(),
            wheels: Ok(wheel_rotation::wheels()),
            ffb_status: None,
            ffb_search: String::new(),
            ffb_devices: Vec::new(),
            ffb_last: None,
        }
    }

    /// Reads the force feedback of the last drive that had it from the drive logs in `logs`.
    pub fn read_last_drive(&mut self, logs: &Path) {
        if let Some(last) = last_ffb(logs) {
            self.ffb_last = Some(last);
        }
    }

    /// Whether a binding is being set: the keys go to it.
    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Whether a joystick is connected.
    pub fn has_pads(&self) -> bool {
        self.joysticks.as_ref().is_some_and(|j| !j.is_empty())
    }

    /// Once: whether to show the page, as a joystick is connected and nothing drives from one yet.
    pub fn offer(&mut self, bindings: &Bindings) -> bool {
        let offer = !self.offered && self.has_pads() && unbound(bindings);
        self.offered |= offer;
        offer
    }

    /// A key pressed while a binding is being set: Escape cancels it, any other bindable key sets a
    /// key binding.
    pub fn key(&mut self, bindings: &mut Bindings, key: KeyCode) {
        match self.capture {
            _ if key == KeyCode::Escape => self.capture = None,
            Some(Capture::Key(action)) if bindings::bindable(key) => {
                bindings.actions[action as usize].key = Some(key);
                self.capture = None;
            }
            _ => {}
        }
    }

    /// Closes the joysticks for the viewer, which has them to itself while it runs: Windows' DirectInput lets one
    /// open of a force-feedback wheel take it exclusively (`rbr_input::ffb`). [`ControlsPage::poll`] opens them again
    /// after.
    pub fn release(&mut self) {
        if let Some(joysticks) = &mut self.joysticks {
            joysticks.close();
        }
    }

    /// Reads the joysticks, and looks for new ones; while a device binding is being set, the first button pressed or
    /// axis moved sets it. While the viewer is `running` they stay closed ([`ControlsPage::release`]).
    pub fn poll(&mut self, bindings: &mut Bindings, running: bool) {
        if running {
            self.release();
            return;
        }
        let joysticks = self.joysticks.get_or_insert_with(Joysticks::connected);
        if self.capture.is_none() && self.scanned.elapsed() >= RESCAN {
            joysticks.rescan();
            self.scanned = Instant::now();
        }
        joysticks.read();
        let Some(Capture::Pad(capture)) = &mut self.capture else { return };
        let devices: Vec<_> = capture
            .rest
            .iter()
            .enumerate()
            .take(joysticks.len())
            .map(|(k, rest)| {
                let (axes, buttons) = joysticks.objects(k);
                let objects = values(joysticks.state(k), axes, buttons)
                    .zip(rest)
                    .map(|((object, value), &(_, r))| {
                        let rest =
                            r.or_else(|| if let Object::Axis(axis) = object { joysticks.first(k, axis) } else { None });
                        CaptureObject { object, rest, value }
                    })
                    .collect();
                (joysticks.device(k), objects)
            })
            .collect();
        if let Some(moved) = step_pad_capture(capture.action, &mut capture.pending, Instant::now(), &devices) {
            bind(bindings, capture.action, moved);
            self.capture = None;
        }
    }

    /// Each joystick's values now.
    fn pad_rest(&self) -> Vec<Vec<(Object, Option<f32>)>> {
        let Some(joysticks) = &self.joysticks else { return Vec::new() };
        (0..joysticks.len())
            .map(|k| {
                let (axes, buttons) = joysticks.objects(k);
                values(joysticks.state(k), axes, buttons)
                    .map(|(object, v)| match object {
                        Object::Axis(axis) => (object, joysticks.first(k, axis).map(|_| v)),
                        _ => (object, Some(v)),
                    })
                    .collect()
            })
            .collect()
    }

    /// The value of a device input now, -1..1 for an axis, 0 or 1 for a button.
    fn read(&self, pad: PadInput) -> Option<f32> {
        let joysticks = self.joysticks.as_ref()?;
        let k = (0..joysticks.len()).find(|&k| joysticks.device(k) == pad.device)?;
        let (axes, buttons) = joysticks.objects(k);
        values(joysticks.state(k), axes, buttons).find(|(o, _)| *o == pad.object).map(|(_, v)| v)
    }

    /// The joysticks connected and the names their bindings show ([`short_name`]).
    fn connected(&self) -> Vec<(Device, String)> {
        let Some(joysticks) = &self.joysticks else { return Vec::new() };
        (0..joysticks.len()).map(|k| (joysticks.device(k), short_name(joysticks.name(k)))).collect()
    }

    /// The joysticks connected: name and id.
    fn pads(&self) -> Vec<String> {
        let Some(joysticks) = &self.joysticks else { return Vec::new() };
        (0..joysticks.len()).map(|k| format!("{} ({})", joysticks.name(k), joysticks.device(k).format())).collect()
    }

    /// The joysticks connected, by their short names ([`short_name`]).
    pub fn pad_names(&self) -> Vec<String> {
        self.connected().into_iter().map(|(_, name)| name).collect()
    }

    /// Follow the same axis pair as the drive. A wheel or an unplugged device leaves the preview manual.
    fn stick_travel(&self, bindings: &Bindings) -> Option<f32> {
        let joysticks = self.joysticks.as_ref()?;
        let pad = bindings.steering_axis()?;
        let Object::Axis(axis) = pad.object else { return None };
        let k = (0..joysticks.len()).find(|&k| joysticks.device(k) == pad.device && !joysticks.lost[k])?;
        let partner = joysticks.stick_partner(k, axis)?;
        let x = live_value(bindings, Action::SteerLeft, self.read(pad)?);
        let y = self.read(PadInput { object: Object::Axis(partner), ..pad })?;
        Some(steering::stick_travel(x, y))
    }

    /// The page: the connected devices, the wheel, the shifter and the force feedback in two columns, the
    /// keyboard and "Reset all" under them.
    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        bindings: &mut Bindings,
        ffb: &mut ffb::Options,
        auto_gears: &mut bool,
        head_gasket: &mut i32,
        ffb_cars: &mut ffb::CarSensitivity,
        ffb_load: &ffb::Loads,
        cars: &[Car],
        car: usize,
        car_lock: Option<u16>,
        physical: bool,
        root: &str,
        settings: &Path,
        read_only: bool,
    ) {
        if self.gamepad.open {
            let travel = self.stick_travel(bindings);
            self.gamepad.ui(ui, &mut bindings.steering, travel);
            return;
        }
        let pads = self.pads();
        if pads.is_empty() {
            ui.label(RichText::new(t!("controls.no_devices")).color(TEXT_2));
        } else {
            kit::status_dot(ui, GOOD, &pads.join(" · "));
        }
        ui.add_space(8.0);
        responsive::stacks(ui, responsive::PANE, |ui, group| match group {
            0 => {
                kit::group_label(ui, t!("controls.steering_and_pedals"), None);
                kit::panel(ui, |rows| {
                    self.pad_rows(rows, bindings, WHEEL);
                    invert_ui(rows, bindings);
                    self.rotation_ui(rows, ffb, cars.get(car).map(|c| (c.name.as_str(), car_lock)));
                    rows.switch_row(
                        t!("controls.rev_lights"),
                        Some(t!("controls.rev_lights_tip")),
                        &mut ffb.rev_lights,
                    );
                });
                ui.add_space(14.0);
                if gamepad::entry(ui, &mut bindings.steering) {
                    self.capture = None;
                    self.gamepad.open = true;
                    // The player's own values are not left hidden.
                    self.gamepad.advanced |= bindings.steering.stick.feel().is_none();
                }
                ui.add_space(14.0);
                kit::group_label(ui, t!("controls.buttons"), None);
                kit::panel(ui, |rows| self.pad_rows(rows, bindings, BUTTONS));
            }
            _ => {
                kit::group_label(ui, t!("controls.shifter"), None);
                kit::panel(ui, |rows| {
                    shifting_ui(rows, &mut bindings.shifting, auto_gears);
                    self.pad_rows(rows, bindings, SHIFTER);
                });
                ui.add_space(4.0);
                kit::hint(ui, t!("controls.shifter_hint"));
                ui.add_space(14.0);
                kit::group_label(ui, t!("common.car"), None);
                kit::panel(ui, |rows| head_gasket_ui(rows, head_gasket));
                ui.add_space(14.0);
                kit::group_label(ui, t!("controls.force_feedback"), None);
                kit::panel(ui, |rows| {
                    ffb_ui(rows, ffb, settings, read_only);
                    self.ffb_device_ui(rows, ffb);
                });
                // On the physical car the force is always the tyres' line, whatever the switch says.
                let (global, linearity) = (ffb.sensitivity, ffb::Model { physical, ..ffb.model() }.linearity());
                let on = ffb.settings.enabled;
                let (status, search) = (&mut self.ffb_status, &mut self.ffb_search);
                ffb_cars_ui(
                    ui, on, global, linearity, ffb_cars, ffb_load, cars, car, root, settings, read_only, status, search,
                );
            }
        });
        ui.add_space(14.0);
        egui::CollapsingHeader::new(RichText::new(t!("controls.keyboard")).size(12.0).family(medium()).color(TEXT_2))
            .id_salt("keyboard")
            .default_open(false)
            .show(ui, |ui| self.keys_ui(ui, bindings));
        ui.add_space(12.0);
        if ui.button(t!("controls.reset_all")).clicked() {
            *bindings = Bindings::default();
            self.capture = None;
        }
    }

    /// A section's device rows.
    fn pad_rows<const N: usize>(&mut self, rows: &mut Rows, bindings: &mut Bindings, list: [Action; N]) {
        let connected = self.connected();
        for action in list {
            self.pad_row(rows, bindings, action, &connected);
        }
    }

    /// An action's device row: its input (click it to set it; named by `connected`) or "Not set", its live value
    /// and Clear or Bind.
    fn pad_row(&mut self, rows: &mut Rows, bindings: &mut Bindings, action: Action, connected: &[(Device, String)]) {
        let binding = bindings.get(action);
        let steering = action == Action::SteerLeft;
        let capturing = matches!(&self.capture, Some(Capture::Pad(c)) if c.action == action);
        let text = if capturing {
            Some(if steering { t!("controls.capture_steering") } else { t!("controls.capture_input") }.to_owned())
        } else if steering {
            Some(steering_label(bindings, connected)).filter(|t| t != "-")
        } else {
            binding.pad.map(|p| pad_label(p, connected))
        };
        let bound = text.is_some();
        let live = binding.pad.and_then(|p| self.read(p)).map(|v| live_value(bindings, action, v));
        let (set, clear) = binding_row(rows, ROW_LABEL, row_label(action), text.as_deref(), capturing, METER, |ui| {
            meter(ui, live, steering, bound)
        });
        if set {
            self.capture = Some(Capture::Pad(PadCapture { action, rest: self.pad_rest(), pending: None }));
        }
        if clear {
            bindings.actions[action as usize].pad = None;
            if steering {
                bindings.actions[Action::SteerRight as usize].pad = None;
            }
        }
    }

    /// Each action's key, and a clear: two columns from 1280 up, one stacked column at 1024.
    fn keys_ui(&mut self, ui: &mut Ui, bindings: &mut Bindings) {
        responsive::stacks(ui, responsive::PANE, |ui, group| {
            kit::panel(ui, |rows| {
                for (k, action) in Action::ALL.into_iter().enumerate() {
                    if k * 2 / Action::ALL.len() != group {
                        continue;
                    }
                    let key = bindings.get(action).key;
                    let capturing = matches!(self.capture, Some(Capture::Key(a)) if a == action);
                    let text = if capturing {
                        Some(t!("controls.capture_key").to_owned())
                    } else {
                        key.map(bindings::key_label)
                    };
                    let (set, clear) =
                        binding_row(rows, 150.0, action.label(), text.as_deref(), capturing, 0.0, |_| {});
                    if set {
                        self.capture = Some(Capture::Key(action));
                    }
                    if clear {
                        bindings.actions[action as usize].key = None;
                    }
                }
            });
        });
    }

    /// The wheel's lock-to-lock rotation: as it is, the same for every car, or each car's own up to the degrees; how
    /// far the player's wheel turns; and what the selected car, `car` (its name and lock), gets from them. Set on the
    /// wheel when changed, and by the viewer when a drive starts.
    fn rotation_ui(&mut self, rows: &mut Rows, ffb: &mut ffb::Options, car: Option<(&str, Option<u16>)>) {
        let mut commit = false;
        row_tip(rows, t!("controls.rotation.title"), t!("controls.rotation.tip"), |ui| {
            commit = rotation_choice(ui, ffb)
        });
        row_tip(rows, t!("controls.lock_stop.title"), t!("controls.lock_stop.tip"), |ui| {
            let mut soft = ffb.wheel_rotation.is_some();
            let mut degrees = ffb.wheel_rotation.unwrap_or(900);
            if soft {
                commit |= degrees_ui(ui, &mut degrees, &format!("{} ", t!("controls.lock_stop.wheel_set_to")));
            }
            let stops = [(false, t!("controls.lock_stop.wheel")), (true, t!("controls.lock_stop.soft_lock"))];
            ComboBox::from_id_salt("lock-stop").selected_text(stops[usize::from(soft)].1).show_ui(ui, |ui| {
                for (s, n) in stops {
                    commit |= ui.selectable_value(&mut soft, s, n).changed();
                }
            });
            ffb.wheel_rotation = soft.then_some(degrees);
        });
        // On the wheel as the drive will: the wheel's own rotation when given, else the rotation.
        if let Some(degrees) = ffb.rotation.filter(|_| commit).map(|r| ffb.wheel_rotation.unwrap_or(r)) {
            self.wheels = wheel_rotation::set(degrees);
        }
        let settable = matches!(&self.wheels, Ok(wheels) if !wheels.is_empty());
        let status = match &self.wheels {
            Ok(wheels) if wheels.is_empty() => t!("controls.lock_stop.no_wheel").to_owned(),
            Ok(wheels) => {
                let turns = |w: &Wheel| t!("controls.lock_stop.wheel_turns", wheel = w.name, degrees = w.degrees);
                wheels.iter().map(turns).collect::<Vec<_>>().join(", ")
            }
            Err(e) => e.clone(),
        };
        rows.hint(&status);
        rows.hint(&rotation_summary(ffb, car, settable));
    }

    /// Which device gets the force (`ffb::Options::device`): the first found or one by name. The devices are looked
    /// for when the list is opened, not on the page's rescan: SDL takes a tenth of a second over it.
    fn ffb_device_ui(&mut self, rows: &mut Rows, ffb: &mut ffb::Options) {
        let on = ffb.settings.enabled;
        row_tip(rows, t!("controls.device"), t!("controls.device_tip"), |ui| {
            ui.add_enabled_ui(on, |ui| {
                let selected = ffb.device.as_deref().unwrap_or(t!("controls.first_found")).to_owned();
                let list = ComboBox::from_id_salt("ffb-device").selected_text(selected).show_ui(ui, |ui| {
                    ui.selectable_value(&mut ffb.device, None, t!("controls.first_found"));
                    for name in &self.ffb_devices {
                        ui.selectable_value(&mut ffb.device, Some(name.clone()), name);
                    }
                    // The one set that is not connected stays in the list.
                    let set = ffb.device.as_deref().filter(|d| !self.ffb_devices.iter().any(|n| ffb::picks(d, n)));
                    if let Some(set) = set {
                        let _ = ui.selectable_label(true, t!("controls.not_connected", device = set));
                    }
                });
                if list.response.clicked() {
                    self.ffb_devices = ffb::devices().unwrap_or_else(|e| {
                        eprintln!("launcher: {e}");
                        Vec::new()
                    });
                }
            });
        });
        // Greyed while the force feedback is off, as the device list above.
        let last = match &self.ffb_last {
            Some(Ok(device)) => Some((t!("controls.last_drive_on", device = device), TEXT_3, None)),
            Some(Err(why)) => Some((t!("controls.last_drive_none").to_owned(), WARN, Some(why.as_str()))),
            None => None,
        };
        if let Some((text, color, why)) = last {
            rows.full(|ui| {
                ui.add_enabled_ui(on, |ui| {
                    let label = ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).wrap());
                    if let Some(why) = why {
                        label.on_hover_text(why);
                    }
                });
            });
        }
    }
}

/// A binding's input as a button (click it to set the binding): mono on the input fill, accent while being set.
/// `width` is what the row leaves it (full width when there is room, less in a narrow column, the text with an
/// ellipsis and the whole on hover).
fn binding_button(ui: &mut Ui, text: &str, capturing: bool, width: f32) -> egui::Response {
    let color = if capturing { LINK } else { TEXT };
    let button = egui::Button::new(RichText::new(text).font(mono(11.5)).color(color))
        .fill(INPUT)
        .truncate()
        .min_size(egui::vec2(width, 24.0));
    ui.add_sized([width, 24.0], button).on_hover_text(text)
}

/// A binding's row: `label`, then `text` as the input button (or "Not set") with `after` beside it unless being
/// set, and Clear or Bind at the right. The button takes what the row leaves past the label, the links and
/// `after_width` (the live meter's width, or 0 without one): full width when there is room, narrower with an
/// ellipsis in a narrow column. Returns whether the binding is to be set and whether to be cleared.
fn binding_row(
    rows: &mut Rows,
    width: f32,
    label: &str,
    text: Option<&str>,
    capturing: bool,
    after_width: f32,
    after: impl FnOnce(&mut Ui),
) -> (bool, bool) {
    let bound = text.is_some();
    let (mut set, mut clear) = (false, false);
    rows.full(|ui| {
        label_cell(ui, width, label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clear = bound && !capturing && kit::link(ui, t!("controls.clear")).clicked();
            if !bound {
                set = kit::link(ui, t!("controls.bind")).clicked();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| match text {
                Some(text) => {
                    let reserved = if capturing { 0.0 } else { after_width };
                    let button = (ui.available_width() - reserved - ui.spacing().item_spacing.x)
                        .clamp(MIN_BUTTON_WIDTH, BUTTON_WIDTH);
                    set |= binding_button(ui, text, capturing, button).clicked();
                    if !capturing {
                        after(ui);
                    }
                }
                None => _ = ui.label(RichText::new(t!("controls.not_set")).color(TEXT_3)),
            });
        });
    });
    (set, clear)
}

/// A live meter of an input (the steering from the middle, the rest from the left); an empty track while it has no
/// reading, nothing on an unbound row.
fn meter(ui: &mut Ui, value: Option<f32>, steering: bool, bound: bool) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(METER, 24.0), egui::Sense::hover());
    if !bound {
        return;
    }
    let track = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 4.0));
    ui.painter().rect_filled(track, 2, INPUT);
    let Some(value) = value else { return };
    if steering {
        let x = track.center().x + value.clamp(-1.0, 1.0) * track.width() / 2.0;
        let marker = egui::Rect::from_center_size(egui::pos2(x, track.center().y), egui::vec2(4.0, 10.0));
        ui.painter().rect_filled(marker, 1, PROGRESS);
        response.on_hover_text(format!("{value:+.2}"));
    } else {
        let mut fill = track;
        fill.set_right(track.left() + track.width() * value.clamp(0.0, 1.0));
        ui.painter().rect_filled(fill, 2, PROGRESS);
        response.on_hover_text(format!("{value:.2}"));
    }
}

/// The pedals' and the steering's inverts (`input.ini`'s `Invert*Axis`), which the set-up sets.
fn invert_ui(rows: &mut Rows, bindings: &mut Bindings) {
    rows.full(|ui| {
        label_cell(ui, ROW_LABEL, t!("controls.invert"));
        ui.horizontal_wrapped(|ui| {
            for action in WHEEL {
                if let Some(flag) = invert_flag(&mut bindings.invert, action) {
                    ui.checkbox(flag, row_label(action)).on_hover_text(t!("controls.invert_tip"));
                }
            }
        });
    })
}

/// The steering's inputs: the axis once when both are on it, else both ([`pad_label`]).
fn steering_label(bindings: &Bindings, connected: &[(Device, String)]) -> String {
    let (left, right) = (bindings.get(Action::SteerLeft).pad, bindings.get(Action::SteerRight).pad);
    let f = |p: Option<PadInput>| p.map_or("-".to_owned(), |p| pad_label(p, connected));
    match (left, right) {
        (None, None) => "-".to_owned(),
        (Some(l), Some(r)) if r == l => f(Some(l)),
        (l, r) => format!("{} / {}", f(l), f(r)),
    }
}

/// A device input as the player reads it: the axis or button first, so a cut label keeps it, then its device's name
/// while connected (`connected`), else its id (`axis 0 · G923 Racing Wheel`).
fn pad_label(pad: PadInput, connected: &[(Device, String)]) -> String {
    let id = pad.device.format();
    let device = connected.iter().find(|(d, _)| *d == pad.device).map_or(id.as_str(), |(_, name)| name);
    format!("{} · {device}", pad.label())
}

/// A device's name without its maker and what it is for: `Logitech G923 Racing Wheel for PlayStation 4 and PC` is
/// `G923 Racing Wheel`, `Thrustmaster T500 RS Gear Shift` is `T500 RS Gear Shift`.
fn short_name(name: &str) -> String {
    let name = name.split(" for ").next().unwrap_or(name).trim();
    // The T500's shifter calls its maker "Thustmaster".
    let makers = [
        "Logitech",
        "Thrustmaster",
        "Thustmaster",
        "Fanatec",
        "Moza",
        "Simucube",
        "Simagic",
        "Cammus",
        "Microsoft",
        "Sony",
    ];
    let rest = makers.iter().find_map(|m| name.strip_prefix(m).and_then(|r| r.strip_prefix(' ')));
    rest.filter(|r| !r.is_empty()).unwrap_or(name).to_owned()
}

/// A rotation's degrees; whether a change is done (typed, or the drag let go), for the wheel's `range`.
fn degrees_ui(ui: &mut Ui, degrees: &mut u16, prefix: &str) -> bool {
    let r = ui.add(DragValue::new(degrees).range(wheel_rotation::DEGREES).speed(5).prefix(prefix).suffix("°"));
    (r.changed() && !r.dragged()) || r.drag_stopped()
}

/// Which rotation the wheel gets, and its degrees; whether the choice settled on a new one.
fn rotation_choice(ui: &mut Ui, ffb: &mut ffb::Options) -> bool {
    let modes = [
        (None, t!("controls.rotation.as_it_is")),
        (Some(false), t!("controls.rotation.same")),
        (Some(true), t!("controls.rotation.each_cars_own")),
    ];
    let mut mode = ffb.rotation.map(|_| ffb.rotation_per_car);
    let mut degrees = ffb.rotation.unwrap_or(900);
    let mut commit = mode.is_some() && degrees_ui(ui, &mut degrees, "");
    let name = modes.iter().find(|(m, _)| *m == mode).map_or("", |(_, n)| n);
    ComboBox::from_id_salt("rotation").selected_text(name).show_ui(ui, |ui| {
        for (m, n) in modes {
            commit |= ui.selectable_value(&mut mode, m, n).changed();
        }
    });
    ffb.rotation = mode.map(|_| degrees);
    ffb.rotation_per_car = mode.unwrap_or(ffb.rotation_per_car);
    commit
}

/// What the selected car, `car` (its name and lock, degrees, when its setup loaded), gets from the rotation settings,
/// worked out as the drive does (`ffb::Options::rotation_for`, `SoftLock::new`); `settable` when a wheel's driver
/// takes the rotation.
fn rotation_summary(ffb: &ffb::Options, car: Option<(&str, Option<u16>)>, settable: bool) -> String {
    let (name, lock) = car.map_or((t!("controls.rotation.this_car"), None), |(n, l)| (n, l));
    let Some(rotation) = ffb.rotation_for(lock) else {
        return t!("controls.rotation.at_wheels_end").to_owned();
    };
    let at = match ffb.wheel_rotation {
        Some(wheel) => rotation.min(wheel),
        None if settable => rotation,
        None => return t!("controls.rotation.pick_soft_lock", degrees = rotation),
    };
    let car_lock = match lock {
        Some(l) => t!("controls.rotation.car_lock", name = name, degrees = l),
        None => t!("controls.rotation.car_lock_unknown", name = name),
    };
    let full_lock = match lock.map(|l| f32::from(l) / f32::from(at)) {
        None => t!("controls.rotation.full_lock", degrees = at),
        Some(r) if (r - 1.0).abs() < 0.01 => t!("controls.rotation.full_lock_true", degrees = at),
        Some(r) if r > 1.0 => {
            t!("controls.rotation.full_lock_quicker", degrees = at, times = format_args!("{r:.2}"))
        }
        Some(r) => t!("controls.rotation.full_lock_slower", degrees = at, times = format_args!("{r:.2}")),
    };
    let end = match SoftLock::new(Some(rotation), ffb.wheel_rotation) {
        Some(soft) => t!("controls.rotation.soft_lock_at", degrees = f32::from(soft.lock) / 2.0),
        None if ffb.wheel_rotation.is_some() => t!("controls.rotation.wheel_too_short").to_owned(),
        None => t!("controls.rotation.wheel_stops").to_owned(),
    };
    format!("{car_lock} {full_lock} {end}")
}

/// How the player shifts, and what goes with it: the automatic gears are simplified shifting's.
fn shifting_ui(rows: &mut Rows, shifting: &mut Shifting, auto_gears: &mut bool) {
    let modes = [
        (Shifting::Simplified, t!("controls.shifting.simplified")),
        (Shifting::Realistic, t!("controls.shifting.realistic")),
    ];
    rows.row(t!("controls.shifting.title"), |ui| kit::segmented(ui, "shifting", shifting, &modes))
        .on_hover_text(t!("controls.shifting.tip"));
    match shifting {
        Shifting::Simplified => {
            rows.hint(t!("controls.shifting.simplified_hint"));
            rows.switch_row(t!("controls.shifting.automatic"), None, auto_gears)
                .on_hover_text(t!("controls.shifting.automatic_tip"));
        }
        Shifting::Realistic => rows.hint(t!("controls.shifting.realistic_hint")),
    }
}

/// NGP's `headGasketDurability` with RSF's "Engine head gasket durability fix" on, as its install has it.
const HEAD_GASKET_FIX: i32 = 10;

/// A rate (per second, `steering::RATE_RANGE`) shown and set as the seconds it takes across the whole lock.
fn seconds_row(rows: &mut Rows, label: &str, rate: &mut f32, help: &str) {
    let (low, high) = (*steering::RATE_RANGE.start(), *steering::RATE_RANGE.end());
    let mut seconds = 1.0 / *rate;
    rows.row(label, |ui| {
        let drag =
            DragValue::new(&mut seconds).range(1.0 / high..=1.0 / low).speed(0.005).fixed_decimals(2).suffix(" s");
        if ui.add(drag).on_hover_text(help).changed() {
            *rate = (100.0 / seconds).round() / 100.0;
        }
    });
}

/// The head gasket fix (NGP's `headGasketDurability`, 1 off).
fn head_gasket_ui(rows: &mut Rows, head_gasket: &mut i32) {
    let mut fix = *head_gasket > 1;
    if rows
        .switch_row(t!("controls.head_gasket"), None, &mut fix)
        .on_hover_text(t!("controls.head_gasket_tip"))
        .changed()
    {
        *head_gasket = if fix { HEAD_GASKET_FIX } else { 1 };
    }
}

/// The force feedback of the newest drive log in `logs` that has it ([`ffb_outcome`]).
fn last_ffb(logs: &Path) -> Option<Result<String, String>> {
    let mut drives: Vec<_> = std::fs::read_dir(logs)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("drive-") && n.ends_with(".log"))
        })
        .collect();
    // The names carry the time (`crash::Watch::start`).
    drives.sort();
    drives.iter().rev().find_map(|log| ffb_outcome(&String::from_utf8_lossy(&std::fs::read(log).ok()?)))
}

/// The device a drive log's force feedback went to, or why there was none (`ffb::LOG_ON`, `ffb::LOG_OFF`).
fn ffb_outcome(log: &str) -> Option<Result<String, String>> {
    log.lines().rev().find_map(|line| {
        line.strip_prefix(ffb::LOG_ON)
            .map(|device| Ok(device.to_owned()))
            .or_else(|| line.strip_prefix(ffb::LOG_OFF).map(|why| Err(why.to_owned())))
    })
}

impl crate::Form {
    /// The Controls page, under the Settings tabs.
    pub fn controls_page(&mut self, ui: &mut Ui) {
        let root = self.game_root();
        let settings = self.paths.settings.clone();
        let (read_only, car) = (self.read_only, self.car);
        let car_lock = self.setup.steering_lock().map(wheel_rotation::car_degrees);
        let physical = self.drive_physics().is_physical();
        egui::ScrollArea::vertical()
            .id_salt(("controls", self.controls.gamepad.open))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                kit::body(ui, |ui| {
                    self.controls.ui(
                        ui,
                        &mut self.bindings,
                        &mut self.ffb,
                        &mut self.options.aids.auto_gears,
                        &mut self.head_gasket,
                        &mut self.ffb_cars,
                        &self.ffb_load,
                        &self.catalog.cars,
                        car,
                        car_lock,
                        physical,
                        &root,
                        &settings,
                        read_only,
                    )
                })
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rotation_summary_says_what_the_car_gets() {
        let options = |rotation, per_car, wheel| ffb::Options {
            rotation,
            rotation_per_car: per_car,
            wheel_rotation: wheel,
            ..ffb::Options::default()
        };
        let say = |o: &ffb::Options, lock: u16, settable| rotation_summary(o, Some(("Fiesta", Some(lock))), settable);
        // Each car's own up to 540, on a wheel set to 900 in its software.
        let own = options(Some(540), true, Some(900));
        assert_eq!(
            say(&own, 450, false),
            "Fiesta: car lock 450°. Full lock at 450°, true to the car. Soft lock at 225° each way."
        );
        assert_eq!(
            say(&own, 720, false),
            "Fiesta: car lock 720°. Full lock at 540°, steering 1.33× quicker than the real car. Soft lock at 270° \
             each way."
        );
        // The same 540 for every car.
        let same = options(Some(540), false, Some(900));
        assert_eq!(
            say(&same, 450, false),
            "Fiesta: car lock 450°. Full lock at 540°, steering 0.83× slower than the real car. Soft lock at 270° \
             each way."
        );
        // A car of 1050 on a 900 wheel: the wheel's end.
        assert_eq!(
            say(&options(Some(1080), true, Some(900)), 1050, false),
            "Fiesta: car lock 1050°. Full lock at 900°, steering 1.17× quicker than the real car. Full lock at your \
             wheel's end."
        );
        // The wheel stops itself: on a driver that takes the rotation, else nothing to go on.
        let set = options(Some(540), true, None);
        assert_eq!(
            say(&set, 450, true),
            "Fiesta: car lock 450°. Full lock at 450°, true to the car. The wheel stops there (as far as it turns)."
        );
        assert_eq!(say(&set, 450, false), "Full lock at your wheel's own end: pick Soft lock to get 450°.");
        assert_eq!(
            say(&options(None, false, Some(900)), 450, true),
            "Full lock at your wheel's own end, whatever it is set to."
        );
    }

    /// A choice picked in "Steering rotation" stays, also from one rotation to the other.
    #[test]
    fn a_picked_rotation_choice_stays() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut ffb = ffb::Options::default();
        let mut click = |label: &str| {
            let mut frame = |events| {
                let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0)));
                let input = egui::RawInput { screen_rect, events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| _ = rotation_choice(ui, &mut ffb));
                out.textures_delta.clear();
                out
            };
            frame(vec![]);
            let at = frame(vec![]).shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.rect.center().to_vec2()),
                _ => None,
            });
            let pos = at.unwrap_or_else(|| panic!("no {label}"));
            frame(vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let button = egui::PointerButton::Primary;
                frame(vec![egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }]);
            }
            (ffb.rotation, ffb.rotation_per_car)
        };
        let (own, same, wheel) = ("Each car's own, up to", "Same for every car", "Wheel as it is");
        let mut shown = wheel;
        for (pick, want) in [(own, (Some(900), true)), (same, (Some(900), false)), (own, (Some(900), true))] {
            click(shown);
            assert_eq!(click(pick), want, "{shown} to {pick}");
            shown = pick;
        }
        click(shown);
        assert_eq!(click(wheel).0, None);
    }

    use rbr_input::bindings::Device;

    const G923: Device = Device { vendor: 0x046d, product: 0xc266, index: 0 };

    /// The per-car hover: each surface with 60 s of driving, at the car's own sensitivity there.
    #[test]
    fn the_per_car_hover_says_how_often_the_wheel_maxed_out() {
        let loads = ffb::Loads::parse(
            "[ffb_load]\nrsf-81 gravel = 0,0,0,0,0,0,0,0,600\nrsf-81 tarmac = 0,600\nrsf-81 snow = 10\n",
        );
        // x 42.5 maxes out at 30 %, not at 100 %; snow has 1 s only.
        assert_eq!(
            (maxed_out(&loads, "rsf-81", 0, 30, 0), maxed_out(&loads, "rsf-81", 1, 100, 0)),
            (Some(100), Some(0))
        );
        assert_eq!((maxed_out(&loads, "rsf-81", 2, 100, 0), maxed_out(&loads, "rsf-1", 0, 100, 0)), (None, None));
    }

    fn moved(object: Object, up: bool) -> Moved {
        Moved { input: PadInput { device: G923, object }, up }
    }

    /// The G923 on Linux: the wheel axis 0, the pedals axes 1 and 2 (going down as pressed), the handbrake a button.
    #[test]
    fn binding_sets_the_inverts_and_the_bars_read_as_the_drive() {
        let mut bindings = Bindings::default();
        assert!(unbound(&bindings));
        bind(&mut bindings, Action::SteerLeft, moved(Object::Axis(0), false));
        assert_eq!(bindings.get(Action::SteerRight).pad, Some(moved(Object::Axis(0), false).input));
        bind(&mut bindings, Action::Throttle, moved(Object::Axis(2), false));
        // A brake pedal that rises as pressed is inverted; a button sets no invert.
        bind(&mut bindings, Action::Brake, moved(Object::Axis(1), true));
        bind(&mut bindings, Action::Handbrake, moved(Object::Button(7), true));
        let i = bindings.invert;
        assert_eq!((i.steering, i.throttle, i.brake, i.handbrake), (false, false, true, false));
        // A button in place of an inverted pedal clears its invert.
        bindings.invert.handbrake = true;
        bind(&mut bindings, Action::Handbrake, moved(Object::Button(7), true));
        assert!(!bindings.invert.handbrake);
        assert!(!unbound(&bindings));
        // The keys stay.
        assert_eq!(bindings.get(Action::Throttle).key, Some(KeyCode::ArrowUp));
        // The bars read as the drive does: the throttle at rest (axis +1) is 0, pressed (-1) is 1.
        assert_eq!(
            (live_value(&bindings, Action::Throttle, 1.0), live_value(&bindings, Action::Throttle, -1.0)),
            (0.0, 1.0)
        );
        assert_eq!(live_value(&bindings, Action::Brake, -1.0), 0.0);
    }

    #[test]
    fn the_steering_shows_once_for_one_axis() {
        let mut bindings = Bindings::default();
        assert_eq!(steering_label(&bindings, &[]), "-");
        bind(&mut bindings, Action::SteerLeft, moved(Object::Axis(0), true));
        assert_eq!(steering_label(&bindings, &[]), "axis 0 · 046d:c266/0");
        let wheel = bindings.get(Action::SteerLeft).pad.unwrap().device;
        let connected = [(wheel, short_name("Logitech G923 Racing Wheel for PlayStation 4 and PC"))];
        assert_eq!(steering_label(&bindings, &connected), "axis 0 · G923 Racing Wheel");
        assert!(bindings.invert.steering);
        bindings.actions[Action::SteerRight as usize].pad = None;
        assert_eq!(steering_label(&bindings, &[]), "axis 0 · 046d:c266/0 / -");
    }

    /// "Import from RSF" takes RSF's per-car sensitivities, filling a surface RSF leaves empty from the install's
    /// global, and only the cars that differ from the launcher's global ones (overwriting their entries).
    #[test]
    fn import_takes_rsf_s_per_car_sensitivities() {
        let root = std::env::temp_dir().join(format!("ffb-import-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("RichardBurnsRally.ini"),
            b"[NGP]\nForceFeedbackSensitivityGravel=280\nForceFeedbackSensitivityTarmac=250\n\
             ForceFeedbackSensitivitySnow=280\n",
        )
        .unwrap();
        std::fs::write(
            root.join("rallysimfans_personal.ini"),
            b"[car88]\nforcefeedbacksensitivitygravel=300\nlogin=secret\n[car87]\n\
             forcefeedbacksensitivitygravel=280\nforcefeedbacksensitivitytarmac=250\nforcefeedbacksensitivitysnow=280\n",
        )
        .unwrap();
        let pack = |id, name: &str| Car {
            slot: 5,
            name: name.into(),
            physics: crate::catalog::Physics::Pack(root.join("pack")),
            key: format!("pack-{}", name.to_lowercase()),
            rsf_id: Some(id),
            ..Car::default()
        };
        let cars = vec![pack(88, "Evo"), pack(87, "Same")];
        let global = [280, 250, 280];
        let mut ffb_cars = ffb::CarSensitivity { cars: [("pack-evo".to_owned(), [1, 2, 3])].into() };
        let n = import_ffb_cars(&root.display().to_string(), &cars, global, &mut ffb_cars);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(n, 1);
        // Car 88's gravel is RSF's own, its other surfaces the install's global; car 87 matches the launcher's
        // global and is left out, and the stale entry is overwritten.
        assert_eq!(ffb_cars.cars, [("pack-evo".to_owned(), [300, 250, 280])].into());
        assert_eq!(car_display("pack-evo", &cars), "Evo");
        assert_eq!(car_display("rsf-1", &cars), "rsf-1");
    }

    #[test]
    fn device_names_drop_the_maker_and_what_they_are_for() {
        assert_eq!(short_name("Logitech G923 Racing Wheel for PlayStation 4 and PC"), "G923 Racing Wheel");
        assert_eq!(short_name("Thrustmaster T500 RS Gear Shift"), "T500 RS Gear Shift");
        assert_eq!(short_name("Thustmaster T500 RS Gear Shift"), "T500 RS Gear Shift");
        assert_eq!(short_name("Logitech"), "Logitech");
        assert_eq!(short_name("Generic USB Joystick"), "Generic USB Joystick");
    }

    #[test]
    fn the_last_drive_names_the_force_feedbacks_device_or_why_none() {
        use super::ffb_outcome;
        let on = "viewer: pack car x\nffb: steering axis: created (effect 0) and running\n\
                  viewer: force feedback on Logitech G29 Driving Force Racing Wheel USB\nstep 1520\n";
        assert_eq!(ffb_outcome(on), Some(Ok("Logitech G29 Driving Force Racing Wheel USB".into())));
        let off = "viewer: no force feedback: no force-feedback device fits: G29 (no constant force)\n";
        assert_eq!(ffb_outcome(off), Some(Err("no force-feedback device fits: G29 (no constant force)".into())));
        assert_eq!(ffb_outcome("viewer: live: 770 drawn frames\n"), None);
    }

    const DUALSENSE: Device = Device { vendor: 0x054c, product: 0x0df2, index: 0 };

    #[test]
    fn analog_capture_prefers_trigger_axis_over_early_digital_button() {
        let t0 = Instant::now();
        let snapshot = |axis_v: f32, button_v: f32| {
            vec![(
                DUALSENSE,
                vec![
                    CaptureObject { object: Object::Axis(5), rest: Some(-1.0), value: axis_v },
                    CaptureObject { object: Object::Button(7), rest: Some(0.0), value: button_v },
                ],
            )]
        };
        let mut pending = None;
        // Frame 0: DualSense asserts BTN_TR2 (button 7) before ABS_RZ (axis 5) crosses threshold.
        assert_eq!(step_pad_capture(Action::Throttle, &mut pending, t0, &snapshot(-0.92, 1.0)), None);
        assert!(pending.is_some());
        // Frame 1 (20 ms later): ABS_RZ passes STEER_MOVE (0.2 from -1.0 -> -0.8); the axis wins.
        let picked =
            step_pad_capture(Action::Throttle, &mut pending, t0 + Duration::from_millis(20), &snapshot(-0.75, 1.0));
        assert_eq!(picked, Some(Moved { input: PadInput { device: DUALSENSE, object: Object::Axis(5) }, up: true }));
        assert!(pending.is_none());
    }

    #[test]
    fn analog_capture_commits_digital_button_on_release_or_after_window() {
        let t0 = Instant::now();
        let snapshot = |button_v: f32| {
            vec![(
                DUALSENSE,
                vec![
                    CaptureObject { object: Object::Axis(5), rest: Some(-1.0), value: -1.0 },
                    CaptureObject { object: Object::Button(1), rest: Some(0.0), value: button_v },
                ],
            )]
        };
        // Quick tap commits immediately upon release without waiting out the full window.
        let mut pending = None;
        assert_eq!(step_pad_capture(Action::Handbrake, &mut pending, t0, &snapshot(1.0)), None);
        let tap = step_pad_capture(Action::Handbrake, &mut pending, t0 + Duration::from_millis(30), &snapshot(0.0));
        assert_eq!(tap, Some(Moved { input: PadInput { device: DUALSENSE, object: Object::Button(1) }, up: true }));

        // Held button commits once AXIS_PREFER_WINDOW elapses.
        let mut pending = None;
        assert_eq!(step_pad_capture(Action::Brake, &mut pending, t0, &snapshot(1.0)), None);
        assert_eq!(
            step_pad_capture(Action::Brake, &mut pending, t0 + Duration::from_millis(100), &snapshot(1.0)),
            None
        );
        let held = step_pad_capture(Action::Brake, &mut pending, t0 + AXIS_PREFER_WINDOW, &snapshot(1.0));
        assert_eq!(held, Some(Moved { input: PadInput { device: DUALSENSE, object: Object::Button(1) }, up: true }));
    }

    #[test]
    fn steering_still_rejects_buttons_and_non_analog_actions_commit_buttons_at_once() {
        let t0 = Instant::now();
        let snapshot = vec![(
            DUALSENSE,
            vec![
                CaptureObject { object: Object::Axis(0), rest: Some(0.0), value: 0.0 },
                CaptureObject { object: Object::Button(5), rest: Some(0.0), value: 1.0 },
            ],
        )];
        let mut pending = None;
        assert_eq!(step_pad_capture(Action::SteerLeft, &mut pending, t0, &snapshot), None);
        let gear = step_pad_capture(Action::GearUp, &mut pending, t0, &snapshot);
        assert_eq!(gear, Some(Moved { input: PadInput { device: DUALSENSE, object: Object::Button(5) }, up: true }));
        assert!(pending.is_none());
    }
}

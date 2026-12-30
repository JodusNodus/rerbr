//! The Settings section's General page: what the player needs to drive (cars, stages, the wheel), the Richard Burns
//! Rally installs (`sources::ui`), the physics with NGP's download, the telemetry, the advanced paths and the programs.

use std::path::PathBuf;

use egui::{Align, Layout, RichText};
use rbr_lang::{t, Language};

use crate::get_page::GetMore;
use crate::kit::{self, Rows};
use crate::pages::Page;
use crate::theme::{GOOD, TEXT_2, TEXT_3, WARN};
use crate::{controls_page, language, settings, Form};

/// The width of a status row's label.
const LABEL: f32 = 84.0;

/// A label of a fixed `width`, so the rows' next cells line up.
pub fn label_cell(ui: &mut egui::Ui, width: f32, text: &str) -> egui::Response {
    ui.allocate_ui_with_layout(egui::vec2(width, 18.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(egui::vec2(width, 18.0));
        ui.add(egui::Label::new(RichText::new(text).color(crate::theme::TEXT_LABEL)).truncate())
    })
    .inner
}

/// [`Rows::row`] with `tip` on the label's hover.
pub fn row_tip<R>(rows: &mut Rows, label: &str, tip: &str, control: impl FnOnce(&mut egui::Ui) -> R) -> R {
    rows.full(|ui| {
        ui.label(RichText::new(label).color(crate::theme::TEXT_LABEL)).on_hover_text(tip);
        ui.with_layout(Layout::right_to_left(Align::Center), control).inner
    })
}

/// A note in a panel row: wrapping, 12, in `color`.
pub fn note(rows: &mut Rows, color: egui::Color32, text: &str) {
    rows.full(|ui| {
        ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).wrap());
    });
}

/// A status row: `label`, ✔ or a warning (a dash while it is not known: `ok` none), `what` beside it, and `actions`
/// right-aligned (added right to left).
fn status_row(
    rows: &mut Rows,
    label: &str,
    ok: Option<bool>,
    what: impl FnOnce(&mut egui::Ui),
    actions: impl FnOnce(&mut egui::Ui),
) {
    rows.full(|ui| {
        label_cell(ui, LABEL, label);
        let (mark, color) = match ok {
            Some(true) => ("✔", GOOD),
            Some(false) => ("⚠", WARN),
            None => ("—", TEXT_3),
        };
        ui.label(RichText::new(mark).color(color));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), what);
        });
    });
}

impl Form {
    /// What the player needs to drive, a row each with its next step beside it, then the Richard Burns Rally installs, the
    /// UDP telemetry and the advanced fields (NGP's DLL, the paths that override the folder's parts); beside them the
    /// physics; pinned, the version and the files' folder.
    pub fn settings_page(&mut self, ui: &mut egui::Ui) {
        kit::footer(ui, "settings footer", |ui| {
            ui.horizontal(|ui| {
                let here = self.here();
                ui.label(RichText::new(format!("ReRBR {}", env!("CARGO_PKG_VERSION"))).size(12.0).color(TEXT_2));
                ui.label(RichText::new("·").color(TEXT_3));
                ui.label(RichText::new(t!("settings.your_files")).size(12.0).color(TEXT_2));
                ui.label(RichText::new(here.display().to_string()).font(crate::theme::mono(11.5)).color(TEXT_2))
                    .on_hover_text(t!("settings.your_files_tip"));
                if kit::link(ui, t!("settings.open")).clicked() {
                    crate::crash::open(here.as_os_str());
                }
                if crate::data_folder::Chooser::offered() {
                    let change =
                        ui.add_enabled_ui(self.child.is_none(), |ui| kit::link(ui, t!("settings.change"))).inner;
                    self.change_folder |= change.on_hover_text(t!("settings.change_tip")).clicked();
                }
            });
        });
        egui::ScrollArea::vertical().id_salt("settings").auto_shrink([false, false]).show(ui, |ui| {
            kit::body(ui, |ui| {
                ui.columns(2, |columns| {
                    self.game_column(&mut columns[0]);
                    self.physics_column(&mut columns[1]);
                });
            })
        });
    }

    /// What a drive needs, a row each with its next step beside it: the cars, the stages and the wheel. Settings and the
    /// first start's last step show it.
    pub fn readiness_panel(&mut self, ui: &mut egui::Ui) {
        let (mut get, mut to_controls) = (None, false);
        let cars = self.catalog.cars.iter().filter(|c| c.unavailable().is_none()).count();
        let stages = self.catalog.maps.len();
        let pads = self.controls.has_pads();
        let set_up = !controls_page::unbound(&self.bindings);
        let names = self.controls.pad_names().join(", ");
        kit::panel(ui, |rows| {
            let cars_text = t!("settings.cars", count = cars);
            let stages_text = t!("settings.stages", count = stages);
            for (label, n, text, button, what) in [
                (t!("common.cars"), cars, cars_text, t!("settings.get_cars"), GetMore::Cars),
                (t!("common.stages"), stages, stages_text, t!("settings.get_stages"), GetMore::Stages),
            ] {
                let text = if n == 0 { t!("settings.none_yet").to_owned() } else { text };
                status_row(
                    rows,
                    label,
                    // A download or an import may be bringing them.
                    (n > 0 || !self.content.busy()).then_some(n > 0),
                    |ui| _ = ui.label(text),
                    |ui| {
                        if ui.button(button).clicked() {
                            get = Some(what);
                        }
                    },
                );
            }
            status_row(
                rows,
                t!("settings.wheel"),
                Some(!pads || set_up),
                |ui| {
                    ui.add(
                        egui::Label::new(match (pads, set_up) {
                            (false, _) => t!("settings.no_wheel").to_owned(),
                            (true, true) => t!("settings.wheel_bound", wheels = names),
                            (true, false) => t!("settings.wheel_unbound", wheels = names),
                        })
                        .wrap(),
                    );
                },
                |ui| {
                    let label = if pads && !set_up { t!("settings.bind") } else { t!("settings.controls") };
                    to_controls = ui.button(label).clicked();
                },
            );
        });
        if let Some(what) = get {
            self.open_get_more(what);
        }
        if to_controls {
            self.page = Page::Controls;
        }
    }

    /// The right column: the physics, with NGP's download, and the force feedback's experiments.
    fn physics_column(&mut self, ui: &mut egui::Ui) {
        let (problem, offered) = (self.ngp_problem.clone(), self.can_download_ngp());
        let physics = &mut self.physics;
        if crate::physics::settings_section(ui, physics, self.session_physics, problem.as_deref(), offered) {
            self.ask_download_ngp();
        }
        self.ngp_download_ui(ui);
        if !self.drive_physics().is_physical() {
            ui.add_space(12.0);
            crate::physics::ffb_section(ui, &mut self.ffb);
        }
    }

    /// The left column: the readiness rows, the game installs, the telemetry and the advanced fields.
    fn game_column(&mut self, ui: &mut egui::Ui) {
        let running = self.child.is_some();
        // The heading says whether something still blocks a drive.
        kit::group_label(
            ui,
            if self.readiness().is_none() { t!("settings.ready") } else { t!("settings.not_ready") },
            None,
        );
        self.readiness_panel(ui);
        ui.add_space(14.0);
        kit::group_label(ui, t!("settings.language"), None);
        kit::panel(ui, |rows| {
            rows.row(t!("settings.language"), |ui| {
                let label = |language: Option<&Language>| {
                    let system = || t!("settings.language_system", language = language::system().name);
                    language.map_or_else(system, |l| l.name.to_owned())
                };
                egui::ComboBox::from_id_salt("language").selected_text(label(self.language)).show_ui(ui, |ui| {
                    for choice in std::iter::once(None).chain(rbr_lang::LANGUAGES.iter().map(Some)) {
                        if ui.selectable_label(choice == self.language, label(choice)).clicked() {
                            self.language = choice;
                            rbr_lang::set(language::of(choice));
                            // The names the lists know the sources by are texts.
                            self.reload = true;
                        }
                    }
                });
            });
        });
        ui.add_space(14.0);
        kit::group_label(ui, "Richard Burns Rally", None);
        self.sources_section(ui);
        let root = self.game_root();
        let logs = self.logs_dir().display().to_string();

        // NGP's UDP telemetry and SimHub's, for dashboards and motion rigs.
        ui.add_space(14.0);
        kit::group_label(ui, t!("settings.telemetry.title"), None);
        let simhub_was_off = self.telemetry.simhub.is_empty();
        kit::panel(ui, |rows| {
            let ngp = (t!("settings.telemetry.ngp"), t!("settings.telemetry.ngp_what"), "127.0.0.1:6776");
            let simhub = (t!("settings.telemetry.simhub"), t!("settings.telemetry.simhub_what"), "127.0.0.1:6778");
            let ngp_sent = |to: &str| t!("settings.telemetry.ngp_sent", address = to);
            let simhub_sent = |to: &str| t!("settings.telemetry.simhub_sent", address = to);
            for (field, (label, help, default), sent) in [
                (&mut self.telemetry.udp, ngp, &ngp_sent as &dyn Fn(&str) -> String),
                (&mut self.telemetry.simhub, simhub, &simhub_sent),
            ] {
                let mut on = !field.trim().is_empty();
                if rows.switch_row(label, Some(help), &mut on).changed() {
                    *field = if on { default.to_owned() } else { String::new() };
                }
                if !on {
                    continue;
                }
                rows.row(t!("settings.telemetry.address"), |ui| {
                    ui.add(egui::TextEdit::singleline(field).font(crate::theme::mono(12.0)).desired_width(180.0));
                });
                match settings::udp_address(field) {
                    Some(to) => rows.hint(&sent(to)),
                    None => note(rows, WARN, t!("settings.telemetry.bad_address")),
                }
            }
        });
        // Now, not at the next drive, so SimHub lists ReRBR before it.
        if simhub_was_off && !self.telemetry.simhub.is_empty() {
            self.register_simhub();
        }

        ui.add_space(14.0);
        let advanced =
            RichText::new(t!("settings.advanced.title")).size(12.0).family(crate::theme::medium()).color(TEXT_2);
        egui::CollapsingHeader::new(advanced).id_salt("Advanced").show(ui, |ui| {
            kit::panel(ui, |rows| {
                let tip = t!("settings.advanced.perf_log_tip");
                let hint = self.perf_log.then(|| t!("settings.advanced.in_folder", folder = logs));
                rows.switch_row(t!("settings.advanced.perf_log"), hint.as_deref(), &mut self.perf_log)
                    .on_hover_text(tip);

                self.ngp_dll.ui(rows, &self.data, &root, !running);
                let hint = |path: &Option<PathBuf>, none: &str| {
                    path.as_ref().map_or(none.to_owned(), |p| p.display().to_string())
                };
                rows.full(|ui| {
                    label_cell(ui, 110.0, t!("settings.advanced.ngp_physics"));
                    let ngp = hint(&self.folder.ngp_physics, t!("settings.advanced.ngp_physics_hint"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ngp_physics)
                            .hint_text(ngp)
                            .font(crate::theme::mono(12.0))
                            .desired_width(ui.available_width()),
                    );
                });
                rows.full(|ui| {
                    label_cell(ui, 110.0, t!("settings.advanced.game_data"));
                    ui.label(
                        RichText::new(self.paths.data.display().to_string())
                            .font(crate::theme::mono(11.5))
                            .color(TEXT_2),
                    );
                });
                for (label, path) in [
                    (t!("settings.advanced.viewer"), &self.paths.viewer),
                    (t!("settings.advanced.physics_program"), &self.paths.standalone),
                ] {
                    let ok = path.is_file();
                    rows.full(|ui| {
                        label_cell(ui, 110.0, label);
                        ui.label(RichText::new(if ok { "✔" } else { "✖" }).color(if ok { GOOD } else { WARN }));
                        ui.label(
                            RichText::new(path.display().to_string()).font(crate::theme::mono(11.5)).color(TEXT_2),
                        );
                    });
                }
            });
            ui.add_space(4.0);
            kit::hint(ui, t!("settings.advanced.what"));
        });
    }
}

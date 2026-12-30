//! Shared setup picker and editor actions. Only the values and the actual file format differ.

use super::*;

impl SetupPage {
    pub(super) fn model_name(&self) -> &'static str {
        if self.phys.is_some() {
            t!("setup.model_physical")
        } else {
            "NGP 7"
        }
    }

    fn surface_name(&self) -> &'static str {
        match self.surface() {
            "tarmac" => t!("common.tarmac"),
            "snow" => t!("common.snow"),
            _ => t!("common.gravel"),
        }
    }

    pub(super) fn changed(&self) -> bool {
        match &self.phys {
            Some(page) => !physical::same_setup(&page.draft, &page.opened),
            None => self.draft != self.opened_values,
        }
    }

    pub(super) fn header(&mut self, ui: &mut Ui, back: &str, subtitle: &str) -> bool {
        let margin = Margin { left: kit::PAGE_LEFT, right: kit::PAGE_RIGHT, top: 16, bottom: 12 };
        Frame::new()
            .inner_margin(margin)
            .show(ui, |ui| {
                let went = kit::link(ui, &format!("‹ {back}")).clicked();
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t!("setup.title")).font(theme::title()).color(theme::TEXT));
                    ui.add_space(6.0);
                    ui.label(RichText::new(self.model_name()).color(theme::LINK));
                    ui.label(
                        RichText::new(format!("·  {}", t!("setup.spec", surface = self.surface_name())))
                            .color(theme::TEXT_LABEL),
                    );
                });
                ui.add_space(2.0);
                ui.label(RichText::new(subtitle).color(theme::TEXT_2));
                ui.add_space(10.0);
                if let Some(e) = self.unavailable() {
                    ui.colored_label(WARN, t!("setup.unavailable", error = e));
                } else {
                    self.controls(ui);
                }
                went
            })
            .inner
    }

    /// Keep a dirty editor on its original setup until the player decides what to do with it.
    fn controls(&mut self, ui: &mut Ui) {
        let changed = self.changed();
        let chosen = self.chosen().map(str::to_owned);
        if chosen != self.opened && !changed {
            self.open(chosen.as_deref());
        }
        let narrow = ui.available_width() < 980.0 || self.season;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t!("setup.setup")).color(theme::TEXT_LABEL));
            let width = (ui.available_width() - 70.0).clamp(110.0, 240.0);
            if let Some(name) = self.pick_ui(ui, "setup-open", width) {
                self.drive_with(name.as_deref());
            }
            if self.season && ui.button(t!("setup.open_championship")).clicked() {
                self.draft = self.setup;
            }
            if changed {
                ui.colored_label(WARN, t!("setup.unsaved")).on_hover_text(t!("setup.unsaved_tip"));
            }
            if !narrow {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.buttons(ui, changed));
            }
        });
        if narrow {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center).with_main_wrap(true), |ui| {
                    self.buttons(ui, changed)
                });
            });
        }
        if changed && self.chosen() != self.opened.as_deref() {
            ui.horizontal_wrapped(|ui| {
                let name = self.open_profile().map_or_else(|| t!("setup.default_setup").to_owned(), Profile::label);
                ui.colored_label(WARN, t!("setup.still_editing", name = name));
                if ui.button(t!("setup.keep_editing")).clicked() {
                    let opened = self.opened.clone();
                    self.drive_with(opened.as_deref());
                }
                if ui.button(t!("setup.discard")).clicked() {
                    let chosen = self.chosen().map(str::to_owned);
                    self.open(chosen.as_deref());
                }
            });
        } else if let Some(e) = &self.load_error {
            let warning = t!("setup.using_default", surface = surface_label(self.surface()), error = e);
            ui.horizontal_wrapped(|ui| {
                if ui.button(t!("setup.retry")).clicked() {
                    self.profiles = self.listed(self.surface());
                    self.drive_chosen();
                }
                ui.colored_label(WARN, warning);
            });
        } else if let Some(p) = self.open_profile().filter(|p| !p.editable()) {
            let tip = if let Some(from) = p.away {
                t!("setup.read_only_away", from = surface_label(from), surface = surface_label(self.surface()))
            } else {
                t!("setup.read_only").to_owned()
            };
            ui.label(RichText::new(tip).color(theme::TEXT_2));
        }
        if self.confirm_delete {
            if let Some(profile) = self.open_profile() {
                let question =
                    t!("setup.delete_question", name = profile.name, surface = surface_label(self.surface()));
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(WARN, question);
                    if ui.button(t!("common.cancel")).clicked() {
                        self.confirm_delete = false;
                    }
                    if ui.button(RichText::new(t!("setup.delete_setup")).color(WARN)).clicked() {
                        self.delete();
                    }
                });
            }
        }
        if self.naming {
            self.save_as(ui);
        }
        if !self.status.is_empty() && !(changed && self.status_saved) {
            ui.label(RichText::new(&self.status).color(theme::TEXT_2));
        }
    }

    /// Right to left. The primary action always works for defaults and read-only setups too.
    fn buttons(&mut self, ui: &mut Ui, changed: bool) {
        let editable = self.open_profile().is_some_and(Profile::editable);
        let primary =
            |label| egui::Button::new(RichText::new(label).color(egui::Color32::WHITE).strong()).fill(theme::ACCENT);
        if editable && ui.add_enabled(changed, primary(t!("setup.save"))).on_hover_text(t!("setup.save_tip")).clicked()
        {
            if let Some(name) = self.opened.clone() {
                self.save(&name, true);
            }
        }
        let copy = if editable { egui::Button::new(t!("setup.save_as")) } else { primary(t!("setup.save_as")) };
        if ui.add(copy).on_hover_text(t!("setup.save_as_tip")).clicked() {
            self.naming = true;
            self.confirm_delete = false;
            self.name.clear();
            ui.memory_mut(|m| m.request_focus(egui::Id::unique("setup-name")));
        }
        if ui
            .add_enabled(self.test_blocker.is_none(), egui::Button::new(t!("setup.test_drive")))
            .on_hover_text(t!("setup.test_drive_tip"))
            .on_disabled_hover_text(self.test_blocker.as_deref().unwrap_or_default())
            .clicked()
        {
            self.test_clicked = true;
        }
        if ui
            .add_enabled(changed, egui::Button::new(t!("setup.revert")))
            .on_hover_text(t!("setup.revert_tip"))
            .clicked()
        {
            if let Some(page) = &mut self.phys {
                page.draft = page.opened.clone();
            } else {
                self.draft = self.opened_values;
            }
        }
        let differs = match &self.phys {
            Some(page) => page.model.as_ref().is_ok_and(|model| !model.is_default(&page.draft)),
            None => self.draft != self.default_values(),
        };
        if ui.add_enabled(differs, egui::Button::new(t!("setup.reset"))).on_hover_text(t!("setup.reset_tip")).clicked()
        {
            if let Some(page) = &mut self.phys {
                if let Ok(model) = &page.model {
                    page.draft = model.default.clone();
                }
            } else {
                self.draft = self.default_values();
            }
        }
        if editable && ui.button(t!("setup.delete")).clicked() {
            self.naming = false;
            self.confirm_delete = true;
        }
    }

    fn save_as(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("setup.new"));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .id(egui::Id::unique("setup-name"))
                    .desired_width(200.0)
                    .hint_text(t!("setup.name")),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let name = valid_name(&self.name).and_then(|n| {
                if self.profiles.iter().any(|p| p.editable() && p.name.eq_ignore_ascii_case(n)) {
                    Err(t!("setup.name_taken").to_owned())
                } else {
                    Ok(n.to_owned())
                }
            });
            let save = ui.add_enabled(name.is_ok(), egui::Button::new(t!("setup.save_and_use"))).clicked() || enter;
            if let (true, Ok(name)) = (save, &name) {
                self.save(name, false);
            }
            if ui.button(t!("common.cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.naming = false;
            }
            if let Err(why) = name {
                if !self.name.is_empty() {
                    ui.colored_label(WARN, why);
                }
            } else {
                let format = if self.phys.is_some() { "Physical (.json)" } else { "NGP (.lsp)" };
                ui.label(RichText::new(format!("{} · {format}", self.surface_name())).color(theme::TEXT_2));
            }
        });
    }

    /// A single picker for Drive and Car setup. Default means the active car spec, even on mixed stages.
    pub(super) fn pick_ui(&self, ui: &mut Ui, id: &str, width: f32) -> Option<Option<String>> {
        let chosen = self.chosen();
        let profile = self.profiles.iter().find(|p| Some(p.id.as_str()) == chosen);
        let default = t!("setup.surface_default", surface = self.surface_name());
        let selected = match &self.load_error {
            Some(_) => RichText::new(t!("setup.default_warning")).color(WARN),
            None => RichText::new(profile.map_or_else(|| default.clone(), Profile::label)),
        };
        let mut pick = None;
        let response = ComboBox::from_id_salt(id).width(width).truncate().selected_text(selected).show_ui(ui, |ui| {
            if ui.selectable_label(chosen.is_none(), &default).clicked() {
                pick = Some(None);
            }
            let mut last = None;
            for p in &self.profiles {
                if last != Some(p.away) {
                    let title = p.away.map_or_else(
                        || t!("setup.saved_setups").to_owned(),
                        |s| t!("setup.from_surface", surface = surface_label(s)),
                    );
                    ui.separator();
                    ui.label(RichText::new(title).color(theme::TEXT_2).size(12.0));
                    last = Some(p.away);
                }
                let item = ui.selectable_label(chosen == Some(&p.id), p.label());
                let from = match p.source {
                    Source::Car => t!("setup.from_car").to_owned(),
                    _ => p.path.display().to_string(),
                };
                if item.on_hover_text(from).clicked() {
                    pick = Some(Some(p.id.clone()));
                }
            }
        });
        let tip = if let Some(e) = &self.load_error {
            t!("setup.load_error_tip", error = e, default = default)
        } else {
            let name = profile.map_or(default, Profile::label);
            format!("{name} · {}\n{}", self.model_name(), t!("setup.remembered_tip"))
        };
        response.response.on_hover_text(tip);
        pick
    }
}

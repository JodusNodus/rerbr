//! Shared setup picker and editor actions. Only the values and the actual file format differ.

use super::*;

impl SetupPage {
    pub(super) fn model_name(&self) -> &'static str {
        if self.phys.is_some() {
            "Experimental (Physical)"
        } else {
            "NGP 7"
        }
    }

    fn surface_name(&self) -> &'static str {
        match self.surface() {
            "tarmac" => "Tarmac",
            "snow" => "Snow",
            _ => "Gravel",
        }
    }

    pub(super) fn changed(&self) -> bool {
        match &self.phys {
            Some(page) => page.draft != page.opened,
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
                    ui.label(RichText::new("Car setup").font(theme::title()).color(theme::TEXT));
                    ui.add_space(6.0);
                    ui.label(RichText::new(self.model_name()).color(theme::LINK));
                    ui.label(RichText::new(format!("·  {} spec", self.surface_name())).color(theme::TEXT_LABEL));
                });
                ui.add_space(2.0);
                ui.label(RichText::new(subtitle).color(theme::TEXT_2));
                ui.add_space(10.0);
                if let Some(e) = self.unavailable() {
                    ui.colored_label(WARN, format!("No setup for this car — {e}"));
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
            ui.label(RichText::new("Setup").color(theme::TEXT_LABEL));
            let width = (ui.available_width() - 70.0).clamp(110.0, 240.0);
            if let Some(name) = self.pick_ui(ui, "setup-open", width) {
                self.drive_with(name.as_deref());
            }
            if self.season && ui.button("Open championship setup").clicked() {
                self.draft = self.setup;
            }
            if changed {
                ui.colored_label(WARN, "Unsaved changes")
                    .on_hover_text("Save your changes to use them on the next drive.");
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
                let name = self.open_profile().map_or_else(|| DEFAULT.to_owned(), Profile::label);
                ui.colored_label(WARN, format!("Still editing {name}"));
                if ui.button("Keep editing").clicked() {
                    let opened = self.opened.clone();
                    self.drive_with(opened.as_deref());
                }
                if ui.button("Discard changes").clicked() {
                    let chosen = self.chosen().map(str::to_owned);
                    self.open(chosen.as_deref());
                }
            });
        } else if let Some(e) = &self.load_error {
            let warning = format!("Using the {} default. {e}", self.surface());
            ui.horizontal_wrapped(|ui| {
                if ui.button("Retry").clicked() {
                    self.profiles = self.folders.scan(self.surface());
                    self.drive_chosen();
                }
                ui.colored_label(WARN, warning);
            });
        } else if let Some(p) = self.open_profile().filter(|p| !p.editable()) {
            let source = if p.imported() { "Imported from NGP" } else { "Read-only setup" };
            let tip = if let Some(from) = p.away {
                format!("{source} · {from} values applied to the {} spec.", self.surface())
            } else {
                format!("{source}.")
            };
            ui.label(RichText::new(format!("{tip} Save as… creates your own copy.")).color(theme::TEXT_2));
        }
        if self.confirm_delete {
            if let Some(profile) = self.open_profile() {
                let question = format!("Delete “{}” from your {} setups?", profile.name, self.surface());
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(WARN, question);
                    if ui.button("Cancel").clicked() {
                        self.confirm_delete = false;
                    }
                    if ui.button(RichText::new("Delete setup").color(WARN)).clicked() {
                        self.delete();
                    }
                });
            }
        }
        if self.naming {
            self.save_as(ui);
        }
        if !self.status.is_empty() && !(changed && self.status.starts_with("saved ")) {
            ui.label(RichText::new(&self.status).color(theme::TEXT_2));
        }
    }

    /// Right to left. The primary action always works for defaults and imported setups too.
    fn buttons(&mut self, ui: &mut Ui, changed: bool) {
        let editable = self.open_profile().is_some_and(Profile::editable);
        let primary =
            |label| egui::Button::new(RichText::new(label).color(egui::Color32::WHITE).strong()).fill(theme::ACCENT);
        if editable
            && ui
                .add_enabled(changed, primary("Save"))
                .on_hover_text("Replace this setup and use it on the next drive")
                .clicked()
        {
            if let Some(name) = self.opened.clone() {
                self.save(&name, true);
            }
        }
        let copy = if editable { egui::Button::new("Save as…") } else { primary("Save as…") };
        if ui.add(copy).on_hover_text("Create a new setup and use it on the next drive").clicked() {
            self.naming = true;
            self.confirm_delete = false;
            self.name = self
                .open_profile()
                .filter(|p| p.imported() && p.away.is_none())
                .map(|p| p.name.clone())
                .unwrap_or_default();
            ui.memory_mut(|m| m.request_focus(egui::Id::unique("setup-name")));
        }
        if ui
            .add_enabled(self.test_blocker.is_none(), egui::Button::new("Test drive"))
            .on_hover_text("Drive these values on the Playground, without saving them")
            .on_disabled_hover_text(self.test_blocker.as_deref().unwrap_or_default())
            .clicked()
        {
            self.test_clicked = true;
        }
        if ui
            .add_enabled(changed, egui::Button::new("Revert"))
            .on_hover_text("Undo all changes since opening this setup")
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
        if ui
            .add_enabled(differs, egui::Button::new("Reset to default"))
            .on_hover_text("Reset the editor to the car’s values for this spec. Save to apply.")
            .clicked()
        {
            if let Some(page) = &mut self.phys {
                if let Ok(model) = &page.model {
                    page.draft = model.default.clone();
                }
            } else {
                self.draft = self.default_values();
            }
        }
        if editable && ui.button("Delete…").clicked() {
            self.naming = false;
            self.confirm_delete = true;
        }
    }

    fn save_as(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("New setup");
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .id(egui::Id::unique("setup-name"))
                    .desired_width(200.0)
                    .hint_text("Setup name"),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let name = valid_name(&self.name).and_then(|n| {
                if self.profiles.iter().any(|p| p.editable() && p.name.eq_ignore_ascii_case(n)) {
                    Err("You already have a setup with this name".to_owned())
                } else {
                    Ok(n.to_owned())
                }
            });
            let save = ui.add_enabled(name.is_ok(), egui::Button::new("Save and use")).clicked() || enter;
            if let (true, Ok(name)) = (save, &name) {
                self.save(name, false);
            }
            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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
        let default = format!("{} default", self.surface_name());
        let selected = match &self.load_error {
            Some(_) => RichText::new("Default ⚠").color(WARN),
            None => RichText::new(profile.map_or_else(|| default.clone(), Profile::label)),
        };
        let mut pick = None;
        let response = ComboBox::from_id_salt(id).width(width).truncate().selected_text(selected).show_ui(ui, |ui| {
            if ui.selectable_label(chosen.is_none(), &default).clicked() {
                pick = Some(None);
            }
            let mut last = None;
            for p in &self.profiles {
                let group = (p.away, p.imported());
                if last != Some(group) {
                    let title = match group {
                        (None, false) => "Saved setups".to_owned(),
                        (None, true) => "Import from NGP".to_owned(),
                        (Some(s), false) => format!("From {s}"),
                        (Some(s), true) => format!("From {s} · NGP"),
                    };
                    ui.separator();
                    ui.label(RichText::new(title).color(theme::TEXT_2).size(12.0));
                    last = Some(group);
                }
                let item = ui.selectable_label(chosen == Some(&p.id), p.label());
                if item.on_hover_text(p.path.display().to_string()).clicked() {
                    pick = Some(Some(p.id.clone()));
                }
            }
        });
        let tip = if let Some(e) = &self.load_error {
            format!("{e}\nUsing the {default}. Pick the default to forget the missing setup.")
        } else {
            let name = profile.map_or(default, Profile::label);
            format!("{name} · {}\nRemembered separately for this car, spec and physics model.", self.model_name())
        };
        response.response.on_hover_text(tip);
        pick
    }
}

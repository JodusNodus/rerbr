//! Stage-result actions and pointer coordinates in the HUD's screen.

use super::{App, PADDLES_WAIT};
use egui::{Pos2, Rect};
use rbr_input::nav::Nav;
use rbr_render::hud::menu::Device;
use rbr_render::hud::results::ResultsMenu;
use std::time::Instant;
use winit::keyboard::KeyCode;

impl App {
    pub fn sync_results(&mut self) {
        if self.results.is_none() && self.menu.is_none() {
            self.results = self.scene.live.as_ref().and_then(|process| ResultsMenu::open(process.menu));
            if self.results.is_some() {
                self.paddles_from = Instant::now() + PADDLES_WAIT;
                self.looking = false;
                // The end page steps the car no more: its last sound would play on.
                self.pause_outputs(true);
            }
        }
    }

    pub fn results_nav(&mut self, nav: Nav) {
        if let Some(item) = self.results.as_mut().and_then(|menu| menu.nav(nav)) {
            self.choose_item(item);
        }
    }

    pub fn results_key(&mut self, code: KeyCode) {
        self.device = Device::Keys;
        if let Some(nav) = Nav::of_key(code).or((code == KeyCode::Escape).then_some(Nav::Back)) {
            self.results_nav(nav);
        } else if let Some(action) = self.bindings.action_for_key(code) {
            self.press(action);
        }
    }

    /// The HUD's screen, the pause menu's, and the pointer, points.
    pub fn pointer_on(&self) -> Option<(Rect, Rect, Pos2)> {
        let (hud, menu, scale) = self.running.layout();
        self.pointer.map(|at| (hud, menu, Pos2::new(at.x as f32, at.y as f32) / scale))
    }

    pub fn results_hover(&mut self) {
        if let Some((screen, _, pointer)) = self.pointer_on() {
            if let Some(menu) = &mut self.results {
                menu.hover(screen, pointer);
            }
        }
    }

    pub fn results_click(&mut self) {
        let item = self.pointer_on().and_then(|(screen, _, pointer)| self.results.as_ref()?.click(screen, pointer));
        if let Some(item) = item {
            self.choose_item(item);
        }
    }
}

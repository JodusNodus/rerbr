//! Blender's default dark theme on egui, from the values Blender itself reports.
//!
//! Measured with `blender --background --python-expr` on 5.2.3 (see the module docs for the exact
//! expressions): `wcol_regular` inner (0.329) / text (0.902) / selected blue (0.278, 0.447, 0.702) /
//! outline (0.239) / roundness 0.4, `panel_back` (0.239), `panel_title` (0.902), the top bar's header
//! (0.094 at 0.702 alpha over the viewport), the status bar's back (0.188), the 3D view's selection
//! orange (0.929, 0.341, 0.0) and active orange (1.0, 0.627, 0.157). The header and status bars are
//! translucent in Blender; here they are the opaque colours they read as over a mid viewport.

use egui::{Color32, CornerRadius, Stroke, Visuals};

/// Blender's panel grey (0.239).
pub const PANEL: Color32 = Color32::from_rgb(61, 61, 61);
/// A resting widget's fill (`wcol_regular` inner, 0.329).
pub const WIDGET: Color32 = Color32::from_rgb(84, 84, 84);
/// Blender's text (0.902).
pub const TEXT: Color32 = Color32::from_rgb(230, 230, 230);
/// The selected blue (`wcol_regular` inner_sel).
pub const SELECTED_BLUE: Color32 = Color32::from_rgb(71, 114, 179);
/// A widget's outline (0.239).
pub const OUTLINE: Color32 = Color32::from_rgb(61, 61, 61);
/// The header bar (the top bar's 0.094 at 0.702 alpha, opaque over a mid viewport).
pub const HEADER: Color32 = Color32::from_rgb(38, 38, 38);
/// The status bar (its back, 0.188).
pub const STATUS: Color32 = Color32::from_rgb(48, 48, 48);
/// The 3D view's selected orange.
pub const SELECT_ORANGE: Color32 = Color32::from_rgb(237, 87, 0);
/// The 3D view's active orange.
pub const ACTIVE_ORANGE: Color32 = Color32::from_rgb(255, 160, 40);
/// Widget corner rounding (`roundness` 0.4 reads as small corners, about 4 px at our sizes).
pub const ROUNDING: CornerRadius = CornerRadius::same(4);

/// Blender's default dark theme as egui [`Visuals`]: dark panels, grey resting widgets, the blue
/// selection, small rounded corners.
pub fn blender_dark() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT);
    visuals.window_fill = PANEL;
    visuals.panel_fill = PANEL;
    visuals.faint_bg_color = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(30, 30, 30);
    visuals.selection.bg_fill = SELECTED_BLUE;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.hyperlink_color = Color32::from_rgb(114, 159, 207);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = ROUNDING;
        widget.bg_stroke = Stroke::new(1.0, OUTLINE);
    }
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = PANEL;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.bg_fill = WIDGET;
    visuals.widgets.inactive.weak_bg_fill = WIDGET;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(100, 100, 100);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(100, 100, 100);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.bg_fill = SELECTED_BLUE;
    visuals.widgets.active.weak_bg_fill = SELECTED_BLUE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.bg_fill = WIDGET;
    visuals.widgets.open.weak_bg_fill = WIDGET;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals
}

/// Puts Blender's default dark theme on `ctx` (the editor's [`crate::edit::Editor::paint`] calls it
/// every frame, so a headless paint and the window agree).
pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals(blender_dark());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_is_dark_with_blenders_panel_grey_and_blue_selection() {
        let visuals = blender_dark();
        assert!(visuals.dark_mode);
        assert_eq!(visuals.panel_fill, PANEL);
        assert_eq!(visuals.window_fill, PANEL);
        assert_eq!(visuals.selection.bg_fill, SELECTED_BLUE);
        assert_eq!(visuals.widgets.inactive.bg_fill, WIDGET);
        assert_eq!(visuals.override_text_color, Some(TEXT));
        assert_eq!(visuals.widgets.inactive.corner_radius, ROUNDING);
    }

    #[test]
    fn apply_puts_the_theme_on_the_context() {
        let ctx = egui::Context::default();
        apply(&ctx);
        assert_eq!(ctx.style_of(egui::Theme::Dark).visuals.panel_fill, PANEL);
    }
}

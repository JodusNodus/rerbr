//! How the pages fit the window: its smallest size, columns that follow the width, and the overflow check the
//! captures run (`--screenshot`, `--screenshot-size WxH`).
//!
//! A page does not pick its column count: it gives the narrowest a column may be and its groups, and [`flow`] puts
//! as many columns as fit side by side.

use egui::{Align, Id, Layout, Rect, Ui};

/// The window's smallest size in points: the pages are made to work from here up, not below.
pub const MIN_WINDOW: (f32, f32) = (1024.0, 640.0);

/// The narrowest a column of cards and rows goes (the controls of a row take about 170 of it).
pub const COLUMN: f32 = 300.0;

/// The narrowest a pane of the settings pages goes (their rows hold wider controls than a card column's).
pub const PANE: f32 = 380.0;

/// The space between columns.
pub const GAP: f32 = 24.0;

/// How many columns of at least `min_column` fit in `width`, at most `groups`.
fn columns_for(width: f32, min_column: f32, groups: usize) -> usize {
    (((width + GAP) / (min_column + GAP)).floor() as usize).clamp(1, groups.max(1))
}

/// `rect` split into `n` columns side by side.
pub(crate) fn split_columns(rect: Rect, n: usize) -> Vec<Rect> {
    // Whole points, so the columns come out equally wide on screen and their cards' pictures equally tall.
    let width = ((rect.width() - GAP * (n - 1) as f32) / n as f32).floor();
    (0..n)
        .map(|k| {
            let left = (rect.left() + k as f32 * (width + GAP)).round();
            Rect::from_min_max(egui::pos2(left, rect.top()), egui::pos2(left + width, rect.bottom()))
        })
        .collect()
}

/// A column of `rect`, scrolling on its own when it overflows.
pub(crate) fn column(ui: &mut Ui, rect: Rect, id: &str, content: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
    let shown = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        content(ui)
    });
    note_overflow(ui.ctx(), shown.content_size.x - shown.inner_rect.width());
}

/// The page's body in as many scrolling columns as fit (it fills the space left, so it goes last in the body; see
/// [`stacks`] for content that follows): each at least `min_column` wide, the `groups` in order and
/// as evenly as whole groups go (3 groups in 2 columns: the first two together). `group` draws group `k`.
pub(crate) fn flow(ui: &mut Ui, id: &str, min_column: f32, groups: usize, mut group: impl FnMut(&mut Ui, usize)) {
    let rect = ui.available_rect_before_wrap();
    let n = columns_for(rect.width(), min_column, groups);
    let (each, extra) = (groups / n, groups % n);
    let mut next = 0;
    for (k, rect) in split_columns(rect, n).into_iter().enumerate() {
        let count = each + usize::from(k < extra);
        column(ui, rect, &format!("{id} {k}"), |ui| {
            for g in next..next + count {
                if g > next {
                    ui.add_space(8.0);
                }
                group(ui, g);
            }
        });
        next += count;
    }
}

/// Two stacks of a scrolling page, `content` drawing stack 0 and then 1: side by side when both are at least
/// `min_column` wide, one above the other otherwise. Unlike [`flow`] the columns move the cursor on, so content can
/// follow them.
pub(crate) fn stacks(ui: &mut Ui, min_column: f32, mut content: impl FnMut(&mut Ui, usize)) {
    if ui.available_width() >= 2.0 * min_column + GAP {
        ui.columns(2, |columns| {
            content(&mut columns[0], 0);
            content(&mut columns[1], 1);
        });
    } else {
        content(ui, 0);
        content(ui, 1);
    }
}

/// The widths by which captured content ran past its space (set by [`note_overflow`], read by the capture).
type Overflows = Vec<f32>;

fn overflow_id() -> Id {
    Id::unique("responsive overflows")
}

/// Notes that `excess` points of content did not fit its width, when it is more than a rounding error (the capture
/// reports it; a normal run ignores it).
pub fn note_overflow(ctx: &egui::Context, excess: f32) {
    if excess > 1.0 {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Overflows>(overflow_id()).push(excess));
    }
}

/// [`note_overflow`] for what `ui` drew: it is wider than the space it was given.
pub fn check(ui: &Ui) {
    note_overflow(ui.ctx(), ui.min_rect().width() - ui.max_rect().width());
}

/// The widths by which widgets of the last pass stick out of the window or are cut at a side (a clip rect), for the
/// pages that place things by hand as well as those on [`flow`] and `kit::body`.
/// A strip that scrolls sideways on purpose (the championship's itinerary) is cut at its side by design, and is
/// reported: that is expected, not a page to fix.
pub fn scan(ctx: &egui::Context) -> Overflows {
    let window = ctx.content_rect();
    ctx.viewport(|viewport| {
        let layers = viewport.prev_pass.widgets.layers();
        let widgets = layers.filter(|(layer, _)| layer.order != egui::Order::Tooltip).flat_map(|(_, rects)| rects);
        widgets
            .map(|w| {
                (w.rect.right() - window.right())
                    .max(window.left() - w.rect.left())
                    .max(w.rect.width() - w.interact_rect.width())
            })
            .filter(|&excess| excess > 3.0)
            .collect()
    })
}

/// What was noted since the last call.
pub fn take_overflows(ctx: &egui::Context) -> Vec<f32> {
    ctx.data_mut(|d| d.remove_temp::<Overflows>(overflow_id())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_follow_the_width() {
        // Three columns of 300 need 3 * 300 + 2 * 24.
        assert_eq!(columns_for(948.0, 300.0, 3), 3);
        assert_eq!(columns_for(947.0, 300.0, 3), 2);
        assert_eq!(columns_for(624.0, 300.0, 3), 2);
        assert_eq!(columns_for(623.0, 300.0, 3), 1);
        // Never more columns than groups, never none.
        assert_eq!(columns_for(2000.0, 300.0, 2), 2);
        assert_eq!(columns_for(10.0, 300.0, 3), 1);
    }
}

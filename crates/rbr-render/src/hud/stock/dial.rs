//! The bottom right dial: the engine speed round the rim, a mark at each 1000 rpm, red past the rev limit, the rim and
//! the gear flashing at the upshift point; the pedals inside it (brake and clutch up the left, throttle and handbrake up
//! the right); the gear over the speed in the middle with the water temperature and the turbo pressure beside them, and
//! the steering at the foot. The rim and the readouts show with [`Part::Dash`], the pedals and steering with
//! [`Part::Inputs`].

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};
use rbr_lang::t;
use rbr_recording::car::Launch;

use super::{figure, ACCENT, AHEAD, DIM, EMPTY, LAMP_ON, MARGIN, PANEL, RADIUS, TEXT};
use crate::fonts::{medium, regular, semibold};
use crate::hud::{Part, Readout};

/// The rev limit the dial takes without the car's. Ours.
const REV_LIMIT: f32 = 8500.0;
/// The digidash's shift light comes on at this engine speed (`E57DashData::UpdateFull`, 5500 rpm for every car); the
/// dial's takes the car's upshift point for the gear when it has one.
const SHIFT_RPM: f32 = 5500.0;
/// The flashes a second at the upshift point. Ours.
const FLASH_HZ: f64 = 6.0;
/// The rim's radius and the disc's round it, points. Ours.
const DIAL: f32 = 80.0;
const DISC: f32 = 92.0;
/// The pedals' colours, on the arcs and the trace: clutch, brake, throttle, handbrake.
pub(super) const CLUTCH: Color32 = Color32::from_rgb(90, 150, 230);
pub(super) const BRAKE: Color32 = Color32::from_rgb(225, 65, 55);
pub(super) const THROTTLE: Color32 = Color32::from_rgb(70, 205, 100);
pub(super) const HANDBRAKE: Color32 = Color32::from_rgb(235, 160, 50);
/// The sweep: from the bottom left (`START`, radians clockwise from +x on screen) round over the top to the bottom
/// right.
const START: f32 = 0.75 * std::f32::consts::PI;
const SWEEP: f32 = 1.5 * std::f32::consts::PI;

/// Paints the dial; the left edge of what it took of the screen's bottom.
pub fn paint(painter: &Painter, screen: Rect, r: &Readout) -> f32 {
    let (dash, inputs) = (r.parts.shows(Part::Dash), r.parts.shows(Part::Inputs));
    if !dash && !inputs {
        return screen.max.x;
    }
    let centre = screen.max - Vec2::splat(MARGIN + DISC);
    painter.circle_filled(centre, DISC, PANEL);
    if dash {
        readouts(painter, centre, r);
    }
    if inputs {
        controls(painter, centre, r);
    }
    centre.x - DISC
}

/// The rev arc, the gear and the speed, the water and the turbo. From the upshift point the whole rim flashes and the
/// gear is lit (ours: the digidash has a lamp).
fn readouts(painter: &Painter, centre: Pos2, r: &Readout) {
    let (top, red) = rev_scale(r.state.rev_limit);
    let rpm = (r.rpm.unwrap_or(0.0) / top).clamp(0.0, 1.0);
    stroke_arc(painter, centre, DIAL, (0.0, red), 7.0, EMPTY);
    stroke_arc(painter, centre, DIAL, (red, 1.0), 7.0, Color32::from_rgb(120, 28, 26));
    stroke_arc(painter, centre, DIAL, (0.0, rpm.min(red)), 7.0, TEXT);
    stroke_arc(painter, centre, DIAL, (red, rpm.max(red)), 7.0, LAMP_ON);
    let shift = r.rpm.is_some_and(|rpm| rpm >= r.state.upshift.unwrap_or(SHIFT_RPM));
    if shift && (r.time * 2.0 * FLASH_HZ) as i64 % 2 == 0 {
        stroke_arc(painter, centre, DIAL, (0.0, 1.0), 7.0, ACCENT);
    }
    for thousand in 0..=(top / 1000.0) as i32 {
        let share = thousand as f32 * 1000.0 / top;
        let [from, to] = [DIAL + 5.5, DIAL + 8.5].map(|radius| arc(centre, radius, share, share)[0]);
        painter.line_segment([from, to], (1.5, if share < red { DIM } else { LAMP_ON }));
    }

    launch_light(painter, centre, r.state.launch);
    let (gear, lit) = (r.gear.as_deref().unwrap_or("-"), if shift { ACCENT } else { TEXT });
    figure(painter, centre - Vec2::new(0.0, 17.0), Align2::CENTER_CENTER, gear, "", 50.0, lit);
    let (speed, unit) = r.speed_in_unit();
    let at = centre + Vec2::new(0.0, 24.0);
    figure(painter, at, Align2::CENTER_CENTER, &format!("{speed:.0}"), "", 28.0, TEXT);
    let small = |at: Pos2, text: &str| painter.text(at, Align2::CENTER_CENTER, text, FontId::new(10.5, regular()), DIM);
    small(at + Vec2::new(0.0, 20.0), unit);
    let s = &r.state;
    let gauges = [
        (-37.0, s.water.map(|w| format!("{w:.0}°")), t!("ingame.dial.water")),
        (37.0, s.boost.filter(|b| *b > 0.0).map(|b| format!("{:.1}", b / 100_000.0)), "bar"),
    ];
    for (x, value, name) in gauges {
        if let Some(value) = value {
            let at = centre + Vec2::new(x, -14.0);
            painter.text(at, Align2::CENTER_CENTER, value, FontId::new(13.0, medium()), TEXT);
            small(at + Vec2::new(0.0, 12.0), name);
        }
    }
}

/// Above the gear, inside the pedal arcs. Filling the outline distinguishes active from armed even without colour.
fn launch_light(painter: &Painter, centre: Pos2, launch: Launch) {
    let badge = Rect::from_center_size(centre - Vec2::new(0.0, 47.0), Vec2::new(54.0, 16.0));
    let ink = match launch {
        Launch::Off | Launch::Unreported => return,
        Launch::Armed => {
            painter.rect_stroke(badge, RADIUS, (1.0, ACCENT), egui::StrokeKind::Inside);
            ACCENT
        }
        Launch::Active => {
            painter.rect_filled(badge, RADIUS, AHEAD);
            Color32::BLACK
        }
    };
    painter.text(badge.center(), Align2::CENTER_CENTER, t!("ingame.dial.launch"), FontId::new(11.0, semibold()), ink);
}

/// The pedal arcs, each filling its quarter from the bottom up, and the steering bar.
fn controls(painter: &Painter, centre: Pos2, r: &Readout) {
    let pedals = [
        (DIAL - 10.5, (0.0, r.brake), BRAKE),
        (DIAL - 17.5, (0.0, r.clutch), CLUTCH),
        (DIAL - 10.5, (1.0, r.throttle), THROTTLE),
        (DIAL - 17.5, (1.0, r.handbrake), HANDBRAKE),
    ];
    for (radius, (end, value), colour) in pedals {
        let span = |v: f32| (end, end + (0.5 - end) * v.clamp(0.0, 1.0) * 0.9);
        stroke_arc(painter, centre, radius, span(1.0), 4.0, EMPTY.gamma_multiply(0.6));
        stroke_arc(painter, centre, radius, span(value), 4.0, colour);
    }
    let bar = Rect::from_center_size(centre + Vec2::new(0.0, DIAL - 4.0), Vec2::new(64.0, 4.0));
    painter.rect_filled(bar, 2.0, EMPTY);
    let end = bar.center().x + bar.width() * 0.5 * r.steering.clamp(-1.0, 1.0);
    let x = bar.center().x;
    painter.rect_filled(Rect::from_x_y_ranges(x.min(end)..=x.max(end), bar.y_range()), 2.0, TEXT);
    painter.line_segment([Pos2::new(x, bar.min.y - 3.0), Pos2::new(x, bar.max.y + 3.0)], (1.5, DIM));
}

/// The top engine speed and where its red starts, of it: the car's rev limit (else [`REV_LIMIT`]) is the red's
/// start, the top a tenth over it, to the next 1000 rpm.
fn rev_scale(limit: Option<f32>) -> (f32, f32) {
    let limit = limit.unwrap_or(REV_LIMIT);
    let top = (limit * 1.1 / 1000.0).ceil() * 1000.0;
    (top, limit / top)
}

/// Points along the arc at `radius`, from `from` to `to` of its sweep (0 the bottom left, 1 the bottom right).
fn arc(centre: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    let steps = ((to - from).abs() * 120.0).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|i| {
            let angle = START + SWEEP * (from + (to - from) * i as f32 / steps as f32);
            centre + radius * Vec2::new(angle.cos(), angle.sin())
        })
        .collect()
}

fn stroke_arc(painter: &Painter, centre: Pos2, radius: f32, span: (f32, f32), width: f32, colour: Color32) {
    if span.0 != span.1 {
        painter.add(egui::Shape::line(arc(centre, radius, span.0, span.1), (width, colour)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_tops_a_tenth_over_the_rev_limit() {
        assert_eq!(rev_scale(Some(7500.0)), (9000.0, 7500.0 / 9000.0));
        assert_eq!(rev_scale(None), (10_000.0, 0.85));
    }
}

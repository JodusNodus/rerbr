//! The pause menu's Camera page, ours (`crate::hud::pause`), beside the paused view, which sets the view and this car's
//! nudges of it ([`crate::camera_prefs`]). Its rows: the view, its field of view ([`Fov`]: the chase's, or the one of
//! the cockpit, bonnet and bumper), their lock to the horizon ([`crate::head`]) and the cockpit's shake, then this car's
//! own: sideways, height, forward and tilt for the cockpit, bonnet and bumper, or height and distance for the chase; for
//! the cockpit the driver's arms, the co-driver and the car's steering wheel each on or off ([`Cockpit`]), then the reset
//! (the view back to the car's own place; the rows every car shares stay).

use super::menu::{Control, Page, Row as Line, Sheet, Slider};
use crate::camera_prefs::{Cockpit, Nudges, CHASE_STEP, FOV_STEP, PERCENT_STEP, REACH, STEP, TILT_REACH, TILT_STEP};
use crate::coords::FOV_RANGE_DEGREES;
use crate::game_camera::Settings;
use crate::views::{CarView, Nudge};

/// A row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    View,
    /// The view's field of view.
    Fov,
    /// The lock to the horizon, of the views fixed to the car.
    Lock,
    /// The cockpit's.
    Shake,
    Sideways,
    Height,
    Forward,
    Tilt,
    /// The chase's.
    Distance,
    /// The cockpit's.
    Driver,
    CoDriver,
    Wheel,
    Reset,
    Back,
}

impl Row {
    fn label(self) -> &'static str {
        match self {
            Row::View => "View",
            Row::Fov => "Field of view",
            Row::Lock => "Lock to horizon",
            Row::Shake => "Camera shake",
            Row::Sideways => "Sideways",
            Row::Height => "Height",
            Row::Forward => "Forward",
            Row::Tilt => "Tilt",
            Row::Distance => "Distance",
            Row::Driver => "Driver's arms",
            Row::CoDriver => "Co-driver",
            Row::Wheel => "Steering wheel",
            Row::Reset => "Reset this view",
            Row::Back => "Back",
        }
    }
}

impl Row {
    fn help(self, view: CarView) -> &'static str {
        match self {
            Row::View => "The camera key changes it while you drive too.",
            Row::Fov if view == CarView::Chase => {
                "How much you see at once. Wider feels faster; narrower shows more ahead."
            }
            Row::Fov => {
                "How much you see at once. Wider feels faster; narrower shows more ahead. The cockpit, bonnet and \
                 bumper share it."
            }
            Row::Lock => {
                "Keeps the view level when the car leans and bounces. Turn it up if you get motion sick. The cockpit, \
                 bonnet and bumper share it."
            }
            Row::Shake => "How much bumps and braking throw your head around. Turn it down if you get motion sick.",
            Row::Sideways => "Moves your eyes to the left or the right.",
            Row::Height => "Moves your eyes down or up.",
            Row::Forward => "Moves your eyes back or forward.",
            Row::Tilt => "Looks down or up.",
            Row::Distance => "How far behind the car you are.",
            Row::Driver => "Shows the driver's arms on the wheel.",
            Row::CoDriver => "Shows the co-driver.",
            Row::Wheel => "Shows the car's own steering wheel. Turn it off if yours stands in front of the screen.",
            Row::Reset => "Puts this view back to the car's own place. The field of view and what shows stay.",
            Row::Back => "",
        }
    }
}

/// The rows `view` has, top to bottom.
pub fn rows(view: CarView) -> &'static [Row] {
    match view {
        CarView::Chase => &[Row::View, Row::Fov, Row::Height, Row::Distance, Row::Reset, Row::Back],
        CarView::Cockpit => &[
            Row::View,
            Row::Fov,
            Row::Lock,
            Row::Shake,
            Row::Sideways,
            Row::Height,
            Row::Forward,
            Row::Tilt,
            Row::Driver,
            Row::CoDriver,
            Row::Wheel,
            Row::Reset,
            Row::Back,
        ],
        _ => &[
            Row::View,
            Row::Fov,
            Row::Lock,
            Row::Sideways,
            Row::Height,
            Row::Forward,
            Row::Tilt,
            Row::Reset,
            Row::Back,
        ],
    }
}

/// The horizontal fields of view, radians: the cockpit's, bonnet's and bumper's (`viewer --fov`, which the free camera
/// takes too) and the chase's (`--chase-fov`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fov {
    pub views: f32,
    pub chase: f32,
}

impl Default for Fov {
    fn default() -> Fov {
        Fov { views: crate::coords::FOV_DEGREES.to_radians(), chase: crate::playback::CHASE_FOV_DEGREES.to_radians() }
    }
}

impl Fov {
    /// The one `view` is drawn with.
    pub fn of(self, view: CarView) -> f32 {
        match view {
            CarView::Chase => self.chase,
            _ => self.views,
        }
    }

    /// These with `view`'s set to `fov`.
    fn with(self, view: CarView, fov: f32) -> Fov {
        match view {
            CarView::Chase => Fov { chase: fov, ..self },
            _ => Fov { views: fov, ..self },
        }
    }
}

/// `fov` (radians) one [`FOV_STEP`] to `sign`'s side, in whole degrees within [`FOV_RANGE_DEGREES`].
fn stepped(fov: f32, sign: f32) -> f32 {
    let (lo, hi) = FOV_RANGE_DEGREES.into_inner();
    (fov.to_degrees() + sign * FOV_STEP).round().clamp(lo, hi).to_radians()
}

/// The page: the view shown, the car's nudges, the in-car views' choices, the fields of view and the selected row.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraPage {
    pub view: CarView,
    pub nudges: Nudges,
    pub cockpit: Cockpit,
    pub fov: Fov,
    row: usize,
}

impl CameraPage {
    pub fn new(view: CarView, nudges: Nudges, cockpit: Cockpit, fov: Fov) -> CameraPage {
        CameraPage { view, nudges, cockpit, fov, row: 0 }
    }

    /// The percentage `row` sets.
    fn percent(&mut self, row: Row) -> Option<&mut u8> {
        match row {
            Row::Lock => Some(&mut self.cockpit.lock),
            Row::Shake => Some(&mut self.cockpit.shake),
            _ => None,
        }
    }

    /// The switch `row` sets.
    fn choice(&mut self, row: Row) -> Option<&mut bool> {
        match row {
            Row::Driver => Some(&mut self.cockpit.driver),
            Row::CoDriver => Some(&mut self.cockpit.codriver),
            Row::Wheel => Some(&mut self.cockpit.wheel),
            _ => None,
        }
    }

    /// The selected row.
    pub fn row(&self) -> Row {
        rows(self.view)[self.row]
    }

    /// Sets the view's nudge; whether that changed it.
    fn set(&mut self, nudge: Nudge) -> bool {
        std::mem::replace(&mut self.nudges[self.view.index()], nudge) != nudge
    }

    /// The slider of `row`: the field of view's and a percentage's over their range, a nudge's from the car's own place to either side.
    fn slider(&self, row: Row) -> Slider {
        let share = |x: f32, lo: f32, hi: f32| if hi > lo { (x - lo) / (hi - lo) } else { 0.5 };
        let value = value(self, row);
        if row == Row::Fov {
            let (lo, hi) = FOV_RANGE_DEGREES.into_inner();
            let of = |fov: Fov| share(fov.of(self.view).to_degrees(), lo, hi);
            return Slider { share: of(self.fov), value, mark: Some(of(Fov::default())), centred: false };
        }
        if let Row::Lock | Row::Shake = row {
            let of = |c: Cockpit| f32::from(if row == Row::Lock { c.lock } else { c.shake }) / 100.0;
            return Slider { share: of(self.cockpit), value, mark: Some(of(Cockpit::default())), centred: false };
        }
        let nudge = self.nudges[self.view.index()];
        let number = |n: Nudge| match (self.view, row) {
            (CarView::Chase, Row::Distance) => -n.shift.z,
            (_, Row::Sideways) => n.shift.x,
            (_, Row::Height) => n.shift.y,
            (_, Row::Forward) => n.shift.z,
            _ => n.tilt,
        };
        let (lo, hi) = match (self.view, row) {
            // As far as it moves the chase, which its height and distance decide together.
            (CarView::Chase, _) => {
                let end = |sign: f32| {
                    let step = |n: &Nudge| Some(changed(self.view, *n, row, sign)).filter(|next| next != n);
                    std::iter::successors(Some(nudge), step).last().map_or(0.0, number)
                };
                (end(-1.0), end(1.0))
            }
            (_, Row::Tilt) => (-TILT_REACH, TILT_REACH),
            _ => (-REACH, REACH),
        };
        Slider { share: share(number(nudge), lo, hi), value, mark: Some(share(0.0, lo, hi)), centred: true }
    }
}

impl Page for CameraPage {
    fn sheet(&self) -> Sheet {
        // This car's own rows stand apart from those every car shares.
        let first_own = if self.view == CarView::Chase { Row::Height } else { Row::Sideways };
        let line = |&row: &Row| {
            let control = match row {
                Row::View => Control::Choice(value(self, row)),
                Row::Driver => Control::Switch(self.cockpit.driver),
                Row::CoDriver => Control::Switch(self.cockpit.codriver),
                Row::Wheel => Control::Switch(self.cockpit.wheel),
                Row::Reset => Control::Button,
                Row::Back => Control::Back,
                _ => Control::Slider(self.slider(row)),
            };
            Line::new(row.label(), control).apart(matches!(row, Row::Driver | Row::Reset) || row == first_own)
        };
        Sheet {
            title: "Camera".into(),
            rows: rows(self.view).iter().map(line).collect(),
            selected: self.row,
            help: self.row().help(self.view).into(),
            ..Sheet::default()
        }
    }

    fn pick(&mut self, row: usize) {
        self.row = row;
    }

    fn turn(&mut self, by: i32) -> bool {
        let row = self.row();
        if let Some(on) = self.choice(row) {
            *on = !*on;
            return true;
        }
        if let Some(percent) = self.percent(row) {
            let steps = match by > 0 {
                true => *percent / PERCENT_STEP + 1,
                false => percent.div_ceil(PERCENT_STEP).saturating_sub(1),
            };
            let next = (steps * PERCENT_STEP).min(100);
            return std::mem::replace(percent, next) != next;
        }
        match row {
            Row::View => {
                let n = CarView::ALL.len();
                self.view = CarView::ALL[(self.view.index() + if by > 0 { 1 } else { n - 1 }) % n];
                true
            }
            Row::Fov => {
                let fov = self.fov.with(self.view, stepped(self.fov.of(self.view), by as f32));
                std::mem::replace(&mut self.fov, fov) != fov
            }
            _ => self.set(changed(self.view, self.nudges[self.view.index()], row, by as f32)),
        }
    }

    /// The reset.
    fn act(&mut self) -> bool {
        self.set(Nudge::default())
    }
}

/// `nudge` of `view` after one step of `row` to its `sign`'s side: the fixed views' places within [`REACH`] and tilts
/// within [`TILT_REACH`], the chase's within what moves it ([`Settings::RADIUS_RANGE`], [`Settings::ANGLE_RANGE`]).
pub fn changed(view: CarView, nudge: Nudge, row: Row, sign: f32) -> Nudge {
    let step = |value: f32, step: f32, reach: f32| snap((value + sign * step).clamp(-reach, reach), step);
    let mut out = nudge;
    let shift = &mut out.shift;
    match (view, row) {
        (CarView::Chase, Row::Height) => shift.y = snap(shift.y + sign * CHASE_STEP, CHASE_STEP),
        (CarView::Chase, Row::Distance) => shift.z = snap(shift.z - sign * CHASE_STEP, CHASE_STEP),
        (CarView::Chase, _) => {}
        (_, Row::Sideways) => shift.x = step(shift.x, STEP, REACH),
        (_, Row::Height) => shift.y = step(shift.y, STEP, REACH),
        (_, Row::Forward) => shift.z = step(shift.z, STEP, REACH),
        (_, Row::Tilt) => out.tilt = step(out.tilt, TILT_STEP, TILT_REACH),
        _ => {}
    }
    let chase = |n: Nudge| Settings::default().nudged(n.shift);
    match view == CarView::Chase && chase(out) == chase(nudge) {
        true => nudge,
        false => out,
    }
}

/// `value` on the grid of `step`, written short in the file (0.06, not 0.060000002).
fn snap(value: f32, step: f32) -> f32 {
    let per = (1.0 / step).round();
    (value * per).round() / per
}

/// A value as the page shows it: signed, with a minus sign, and 0 without one.
fn signed(value: f32, decimals: usize, unit: &str) -> String {
    let text = format!("{value:+.decimals$}");
    match text.trim_start_matches(['+', '-']).trim_matches(['0', '.']).is_empty() {
        true => format!("0{unit}"),
        false => format!("{}{unit}", text.replace('-', "\u{2212}")),
    }
}

/// A percentage as the page and the launcher show it: off without any.
pub fn percent(value: u8) -> String {
    match value {
        0 => "Off".into(),
        _ => format!("{value}%"),
    }
}

/// The text of `row`'s value, a nudge's relative to the car's own place; none for a switch or a button.
fn value(page: &CameraPage, row: Row) -> String {
    let Nudge { shift, tilt } = page.nudges[page.view.index()];
    let chase = page.view == CarView::Chase;
    match row {
        Row::View => {
            let name = page.view.name();
            name[..1].to_ascii_uppercase() + &name[1..]
        }
        Row::Height if chase => signed(shift.y, 1, " m"),
        Row::Distance => signed(-shift.z, 1, " m"),
        Row::Sideways => signed(shift.x * 100.0, 0, " cm"),
        Row::Height => signed(shift.y * 100.0, 0, " cm"),
        Row::Forward => signed(shift.z * 100.0, 0, " cm"),
        Row::Tilt => signed(tilt, 1, "\u{b0}"),
        Row::Fov => format!("{:.0}\u{b0}", page.fov.of(page.view).to_degrees()),
        Row::Lock => percent(page.cockpit.lock),
        Row::Shake => percent(page.cockpit.shake),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::menu::Moved;
    use super::*;
    use glam::Vec3;
    use rbr_input::nav::Nav;

    fn page(view: CarView) -> CameraPage {
        CameraPage::new(view, Nudges::default(), Cockpit::default(), Fov::default())
    }

    /// Moves `page` to `row`.
    fn to(page: &mut CameraPage, row: Row) {
        while page.row() != row {
            page.nav(Nav::Down);
        }
    }

    #[test]
    fn each_view_has_its_rows_and_the_view_row_cycles() {
        let mut p = page(CarView::Cockpit);
        let names = |p: &CameraPage| rows(p.view).iter().map(|&r| value(p, r)).collect::<Vec<_>>();
        assert_eq!(names(&p)[..8], ["Cockpit", "50\u{b0}", "15%", "100%", "0 cm", "0 cm", "0 cm", "0\u{b0}"]);
        to(&mut p, Row::Driver);
        assert_eq!(p.nav(Nav::Left), Some(Moved::Changed));
        assert_eq!(p.sheet().rows[p.row].control, Control::Switch(true));
        to(&mut p, Row::Wheel);
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        to(&mut p, Row::Reset);
        assert_eq!(p.nav(Nav::Select), None, "Reset leaves the cockpit's choices");
        assert_eq!(p.cockpit, Cockpit { driver: true, wheel: false, ..Cockpit::default() });
        to(&mut p, Row::View);
        assert_eq!(p.nav(Nav::Left), Some(Moved::Changed));
        assert_eq!(p.view, CarView::Chase);
        assert_eq!(rows(p.view), [Row::View, Row::Fov, Row::Height, Row::Distance, Row::Reset, Row::Back]);
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        assert_eq!(p.view, CarView::Bonnet);
        // Up from the top wraps to Back.
        assert_eq!(p.nav(Nav::Up), None);
        assert_eq!(p.row(), Row::Back);
        assert_eq!(p.nav(Nav::Select), Some(Moved::Left));
        assert_eq!(page(CarView::Bumper).nav(Nav::Back), Some(Moved::Left));
    }

    #[test]
    fn the_lock_and_the_shake_step_in_percent_and_stay_on_a_reset() {
        let mut p = page(CarView::Cockpit);
        to(&mut p, Row::Lock);
        assert_eq!(p.slider(Row::Lock).mark, Some(0.15));
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        assert_eq!((p.cockpit.lock, value(&p, Row::Lock)), (20, "20%".into()));
        assert!(p.slide(1.0) && p.nav(Nav::Right).is_none());
        assert_eq!(value(&p, Row::Lock), "100%");
        assert!(p.slide(0.0) && p.nav(Nav::Left).is_none());
        assert_eq!(value(&p, Row::Lock), "Off");
        // A value off the grid (the file's 72) goes onto it with the first step.
        p.cockpit.lock = 72;
        p.nav(Nav::Left);
        assert_eq!(p.cockpit.lock, 70);
        p.cockpit.lock = 72;
        p.nav(Nav::Right);
        assert_eq!(p.cockpit.lock, 75);
        to(&mut p, Row::Shake);
        assert!(p.nav(Nav::Right).is_none() && p.slide(0.4));
        assert_eq!(value(&p, Row::Shake), "40%");
        to(&mut p, Row::Reset);
        assert_eq!(p.nav(Nav::Select), None);
        assert_eq!(p.cockpit, Cockpit { lock: 75, shake: 40, ..Cockpit::default() });
        // The bonnet and bumper share the lock and take no shake; the chase has neither.
        for view in [CarView::Bonnet, CarView::Bumper] {
            assert!(rows(view).contains(&Row::Lock) && !rows(view).contains(&Row::Shake));
        }
        assert!(!rows(CarView::Chase).contains(&Row::Lock));
    }

    #[test]
    fn the_fixed_views_step_within_their_reach() {
        let mut p = page(CarView::Cockpit);
        to(&mut p, Row::Height);
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        p.nav(Nav::Right);
        to(&mut p, Row::Forward);
        p.nav(Nav::Left);
        to(&mut p, Row::Tilt);
        for _ in 0..4 {
            p.nav(Nav::Left);
        }
        let n = p.nudges[CarView::Cockpit.index()];
        assert_eq!(n, Nudge { shift: Vec3::new(0.0, 0.04, -0.02), tilt: -2.0 });
        assert_eq!(value(&p, Row::Height), "+4 cm");
        assert_eq!(value(&p, Row::Forward), "\u{2212}2 cm");
        assert_eq!(value(&p, Row::Tilt), "\u{2212}2.0\u{b0}");
        // The other views are left as they were.
        assert_eq!(p.nudges[CarView::Bonnet.index()], Nudge::default());
        // At the reach a step does nothing.
        for _ in 0..40 {
            p.nav(Nav::Left);
        }
        assert_eq!(p.nudges[CarView::Cockpit.index()].tilt, -TILT_REACH);
        assert_eq!(p.nav(Nav::Left), None);
        to(&mut p, Row::Sideways);
        for _ in 0..60 {
            p.nav(Nav::Right);
        }
        assert_eq!(p.nudges[CarView::Cockpit.index()].shift.x, REACH);
        assert_eq!(p.nav(Nav::Right), None);
        assert_eq!(p.slider(Row::Sideways).share, 1.0);
        // Reset puts this view back.
        to(&mut p, Row::Reset);
        assert_eq!(p.nav(Nav::Select), Some(Moved::Changed));
        assert_eq!(p.nudges[CarView::Cockpit.index()], Nudge::default());
        assert_eq!(p.nav(Nav::Select), None, "already the car's own");
    }

    #[test]
    fn the_chase_steps_its_height_and_distance_while_they_move_it() {
        let mut p = page(CarView::Chase);
        to(&mut p, Row::Height);
        p.nav(Nav::Right);
        p.nav(Nav::Right);
        p.nav(Nav::Right);
        to(&mut p, Row::Distance);
        p.nav(Nav::Right);
        let n = p.nudges[CarView::Chase.index()];
        assert_eq!(n, Nudge { shift: Vec3::new(0.0, 0.3, -0.1), tilt: 0.0 });
        assert_eq!((value(&p, Row::Height), value(&p, Row::Distance)), ("+0.3 m".into(), "+0.1 m".into()));
        // Nearer until the radius's range stops it; the steps past it are not taken.
        let max = (0..200).filter(|_| p.nav(Nav::Left).is_some()).count();
        assert!(max < 100, "{max}");
        let near = Settings::default().nudged(p.nudges[CarView::Chase.index()].shift).radius;
        assert!((near - Settings::RADIUS_RANGE.start()).abs() < CHASE_STEP, "{near}");
        // Its slider reaches as far as the steps do, and slides to either end and back to the car's own place.
        assert_eq!(p.slider(Row::Distance).share, 0.0);
        assert!(p.slide(1.0) && p.slider(Row::Distance).share == 1.0 && p.nav(Nav::Right).is_none());
        let mark = p.slider(Row::Distance).mark.unwrap();
        assert!(p.slide(mark) && value(&p, Row::Distance) == "0 m", "{}", value(&p, Row::Distance));
    }

    #[test]
    fn the_field_of_view_steps_the_view_s_own_in_whole_degrees_within_the_range() {
        let mut p = page(CarView::Bonnet);
        to(&mut p, Row::Fov);
        assert_eq!(p.nav(Nav::Right), Some(Moved::Changed));
        assert_eq!(value(&p, Row::Fov), "51\u{b0}");
        assert_eq!(p.fov, Fov { views: 51.0f32.to_radians(), ..Fov::default() });
        // The cockpit and bumper share it; the chase has its own.
        to(&mut p, Row::View);
        p.nav(Nav::Left);
        assert_eq!((p.view, value(&p, Row::Fov)), (CarView::Cockpit, "51\u{b0}".into()));
        p.nav(Nav::Left);
        to(&mut p, Row::Fov);
        assert_eq!((p.view, value(&p, Row::Fov)), (CarView::Chase, "65\u{b0}".into()));
        let steps = (0..100).filter(|_| p.nav(Nav::Right).is_some()).count();
        assert_eq!((steps, p.fov.chase), (55, 120.0f32.to_radians()), "stops at the range's end");
        assert_eq!(p.fov.views, 51.0f32.to_radians());
        // Reset leaves it.
        to(&mut p, Row::Reset);
        assert_eq!(p.nav(Nav::Select), None);
        assert_eq!(p.fov.chase, 120.0f32.to_radians());
        // A field of view off the grid (the file's 72.5) goes onto it with the first step; unmoved, it stays as given.
        let mut p = CameraPage::new(
            CarView::Cockpit,
            Nudges::default(),
            Cockpit::default(),
            Fov { views: 72.5f32.to_radians(), ..Fov::default() },
        );
        assert_eq!(p.fov.views, 72.5f32.to_radians());
        to(&mut p, Row::Fov);
        p.nav(Nav::Left);
        assert_eq!(p.fov.views, 72.0f32.to_radians());
    }

    #[test]
    fn values_show_signed_and_short() {
        assert_eq!(signed(0.0, 0, " cm"), "0 cm");
        assert_eq!(signed(-0.0001, 1, " m"), "0 m");
        assert_eq!(signed(0.3, 1, " m"), "+0.3 m");
        assert_eq!(snap(0.02 * 3.0, STEP).to_string(), "0.06");
        assert_eq!(snap(-0.5 * 3.0, TILT_STEP).to_string(), "-1.5");
    }
}

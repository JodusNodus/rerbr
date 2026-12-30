//! The rally-school lesson's screens over the HUD, from the live school record (`rbr_recording::school`, SCH1): the
//! brief's panel while the countdown waits for the confirm, a short toast for a too-slow or too-fast incident code,
//! and the verdict panel at the end, in place of the stage result page (which does not show for a school drive).
//!
//! The texts are 1.02's English string table's (`bstrings.eng`): the lesson's number, title, instruction and cone
//! guide; the panels' look is ours, as the rest of the HUD's. The English table is not read at runtime (the HUD has
//! no game data there), so the keys' texts are ours to give (`rbr_lang`), as the retire's are
//! (`super::retire::failed_text`).

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Vec2};
use rbr_lang::t;
use rbr_recording::school::{self, School as Record};

use super::menu::{DIM, LIT, PANEL, TEXT};
use super::model::HudView;
use super::stock::{ACCENT, LAMP_ON};
use super::time_label;
use crate::fonts::{regular, semibold};

/// How long an incident code's toast shows, s. Ours.
pub const TOAST_SECONDS: f32 = 2.0;

/// Where the lesson stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    /// The brief: the countdown waits for the confirm.
    #[default]
    Brief,
    /// The lesson is driven.
    Driving,
    /// The drive ended.
    Ended,
}

impl Phase {
    /// The SCH1 state word's phase; anything else is driving.
    pub fn of(state: u32) -> Phase {
        match state {
            school::STATE_BRIEF => Phase::Brief,
            school::STATE_ENDED => Phase::Ended,
            _ => Phase::Driving,
        }
    }
}

/// An incident code's toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toast {
    /// Codes 2 and 3: too slow.
    TooSlow,
    /// Codes 4 and 5: too fast.
    TooFast,
}

impl Toast {
    /// The toast an incident code shows, if any (code 1, a cone or wall, is silent in the original).
    pub fn of(incident: u32) -> Option<Toast> {
        match incident {
            2 | 3 => Some(Toast::TooSlow),
            4 | 5 => Some(Toast::TooFast),
            _ => None,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Toast::TooSlow => t!("ingame.school.too_slow"),
            Toast::TooFast => t!("ingame.school.too_fast"),
        }
    }
}

/// What the school drive shows: the lesson, where it stands and its verdict, with the toast showing now and
/// the failed end's reasons (the English texts of the record's reason keys, in order).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub lesson: u32,
    pub phase: Phase,
    /// None before the end.
    pub verdict: Option<u32>,
    /// The end's race time, s.
    pub time: f32,
    /// The lesson's times, s (both 0 untimed).
    pub perfect: f32,
    pub pass: f32,
    pub toast: Option<Toast>,
    /// The failed end's reasons, resolved (`resolve`).
    pub reasons: Vec<String>,
}

impl State {
    /// The record's state; the toast is set where the record is taken ([`super::model::HudModel::set_school`]),
    /// the reasons once the English table is known there.
    pub fn of(record: &Record) -> State {
        State {
            lesson: record.lesson,
            phase: Phase::of(record.state),
            verdict: (record.verdict != school::NO_VERDICT).then_some(record.verdict),
            time: record.time,
            perfect: record.perfect,
            pass: record.pass,
            toast: None,
            reasons: Vec::new(),
        }
    }

    /// Whether the lesson is timed.
    pub fn timed(&self) -> bool {
        self.perfect != 0.0 || self.pass != 0.0
    }
}

/// The record's reason keys' English texts, in order; unknown keys are skipped, as the original's null
/// `Resolve` skips them (`CFailedSchoolExplanationUI::Vf0C` 0x542330). `None` (no table yet) resolves nothing.
pub fn resolve(reasons: &[school::Reason], strings: Option<&rbr_formats::strings::Strings>) -> Vec<String> {
    let Some(strings) = strings else { return Vec::new() };
    reasons.iter().filter_map(|reason| strings.get(&reason.key)).map(|text| text.trim_end().to_owned()).collect()
}

/// The lesson's brief: its title, instruction and cone guide. `None` past the last lesson.
pub fn brief(lesson: u32) -> Option<Brief> {
    Some(match lesson {
        0 => Brief {
            title: t!("ingame.school.lessons.basic_controls.title"),
            instruction: t!("ingame.school.lessons.basic_controls.instruction"),
            cones: t!("ingame.school.lessons.basic_controls.cones"),
            colours: Some(&[YELLOW]),
        },
        1 => Brief {
            title: t!("ingame.school.lessons.gears.title"),
            instruction: t!("ingame.school.lessons.gears.instruction"),
            cones: t!("common.none"),
            colours: None,
        },
        2 => Brief {
            title: t!("ingame.school.lessons.brakes_gravel.title"),
            instruction: t!("ingame.school.lessons.brakes_gravel.instruction"),
            cones: t!("ingame.school.lessons.brakes_gravel.cones"),
            colours: Some(&[GREEN]),
        },
        3 => Brief {
            title: t!("ingame.school.lessons.road_position.title"),
            instruction: t!("ingame.school.lessons.road_position.instruction"),
            cones: t!("ingame.school.lessons.road_position.cones"),
            colours: Some(&[RED, GREEN, BLUE]),
        },
        4 => Brief {
            title: t!("ingame.school.lessons.qualification.title"),
            instruction: t!("ingame.school.lessons.qualification.instruction"),
            cones: t!("ingame.school.lessons.qualification.cones"),
            colours: Some(&[RED, GREEN, BLUE]),
        },
        5 => Brief {
            title: t!("ingame.school.lessons.passenger_ride.title"),
            instruction: t!("ingame.school.lessons.passenger_ride.instruction"),
            cones: t!("common.none"),
            colours: None,
        },
        6 => Brief {
            title: t!("ingame.school.lessons.handbrake_gravel.title"),
            instruction: t!("ingame.school.lessons.handbrake_gravel.instruction"),
            cones: t!("ingame.school.lessons.handbrake_gravel.cones"),
            colours: Some(&[GREEN]),
        },
        7 => Brief {
            title: t!("ingame.school.lessons.left_foot_braking.title"),
            instruction: t!("ingame.school.lessons.left_foot_braking.instruction"),
            cones: t!("ingame.school.lessons.left_foot_braking.cones"),
            colours: Some(&[RED, GREEN]),
        },
        8 => Brief {
            title: t!("ingame.school.lessons.throttle_control.title"),
            instruction: t!("ingame.school.lessons.throttle_control.instruction"),
            cones: t!("ingame.school.lessons.throttle_control.cones"),
            colours: Some(&[RED, GREEN]),
        },
        9 => Brief {
            title: t!("ingame.school.lessons.powerslide.title"),
            instruction: t!("ingame.school.lessons.powerslide.instruction"),
            cones: t!("ingame.school.lessons.powerslide.cones"),
            colours: Some(&[BLUE]),
        },
        10 => Brief {
            title: t!("ingame.school.lessons.handling_tarmac.title"),
            instruction: t!("ingame.school.lessons.handling_tarmac.instruction"),
            cones: t!("ingame.school.lessons.handling_tarmac.cones"),
            colours: Some(&[YELLOW]),
        },
        11 => Brief {
            title: t!("ingame.school.lessons.brakes_tarmac.title"),
            instruction: t!("ingame.school.lessons.brakes_tarmac.instruction"),
            cones: t!("ingame.school.lessons.brakes_tarmac.cones"),
            colours: Some(&[GREEN]),
        },
        12 => Brief {
            title: t!("ingame.school.lessons.handbrake_tarmac.title"),
            instruction: t!("ingame.school.lessons.handbrake_tarmac.instruction"),
            cones: t!("ingame.school.lessons.handbrake_tarmac.cones"),
            colours: Some(&[GREEN]),
        },
        13 => Brief {
            title: t!("ingame.school.lessons.soft_suspension.title"),
            instruction: t!("ingame.school.lessons.soft_suspension.instruction"),
            cones: t!("common.none"),
            colours: None,
        },
        14 => Brief {
            title: t!("ingame.school.lessons.hard_suspension.title"),
            instruction: t!("ingame.school.lessons.hard_suspension.instruction"),
            cones: t!("common.none"),
            colours: None,
        },
        15 => Brief {
            title: t!("ingame.school.lessons.scandinavian_flick.title"),
            instruction: t!("ingame.school.lessons.scandinavian_flick.instruction"),
            cones: t!("ingame.school.lessons.scandinavian_flick.cones"),
            colours: Some(&[BLUE, GREEN]),
        },
        16 => Brief {
            title: t!("ingame.school.lessons.special_stage.title"),
            instruction: t!("ingame.school.lessons.special_stage.instruction"),
            cones: t!("ingame.school.lessons.special_stage.cones"),
            colours: Some(&[]),
        },
        _ => return None,
    })
}

/// The lesson's number label, as the game's (`RSM_LESSON_NRB1`..`NRB6`, `RSM_LESSON_NRA1`..`NRA11`): group-relative,
/// like the launcher's.
pub fn number(lesson: u32) -> u32 {
    if lesson < rbr_school::Lesson::FIRST_ADVANCED {
        lesson + 1
    } else {
        lesson - rbr_school::Lesson::FIRST_ADVANCED + 1
    }
}

/// A verdict's line: 4 perfect, 1..3 passed (the grade shows as pips), else failed.
pub fn verdict_text(verdict: u32) -> &'static str {
    match verdict {
        4 => t!("ingame.school.perfect"),
        1..=3 => t!("ingame.school.passed"),
        _ => t!("ingame.school.failed"),
    }
}

/// A lesson's title, instruction and cone guide (`Lesson::title_key`, `brief_keys`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brief {
    pub title: &'static str,
    pub instruction: &'static str,
    /// `\n`-separated lines.
    pub cones: &'static str,
    /// Each line's cone; `None` for a lesson without a guide, whose `cones` says so.
    pub colours: Option<&'static [Color32]>,
}

/// The colours of the cones in the guides.
const RED: Color32 = Color32::from_rgb(220, 60, 50);
const GREEN: Color32 = Color32::from_rgb(70, 190, 80);
const BLUE: Color32 = Color32::from_rgb(70, 130, 230);
const YELLOW: Color32 = Color32::from_rgb(240, 200, 40);

const RULE: Color32 = Color32::from_gray(60);
const WIDTH: f32 = 560.0;
/// The panel's top, a share of the screen's height down: the results menu's buttons fit under a verdict.
const TOP: f32 = 0.22;

/// A lesson time in whole seconds, as the game's school texts write it (`RSM_TIMELIMITA6` is "Pass Time: 10s").
fn seconds(time: f32) -> String {
    format!("{} s", time as u32)
}

/// Draws the lesson's screens over the HUD: the brief's panel, the incident toast, or the verdict panel.
pub fn paint(ctx: &egui::Context, state: &HudView) {
    let Some(school) = &state.school else { return };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("school")));
    let screen = ctx.content_rect();
    match (school.phase, school.toast, school.verdict) {
        (Phase::Brief, ..) => brief_panel(&painter, screen, school),
        (Phase::Driving, Some(toast), _) => toast_panel(&painter, screen, toast),
        (Phase::Ended, _, Some(verdict)) => verdict_panel(&painter, screen, school, verdict),
        _ => {}
    }
}

/// The lesson's label: its group-relative number and group, as the school's menu lists them.
fn label(lesson: u32) -> String {
    if lesson < rbr_school::Lesson::FIRST_ADVANCED {
        t!("ingame.school.lesson_basic", number = number(lesson))
    } else {
        t!("ingame.school.lesson_advanced", number = number(lesson))
    }
}

/// A column of centred rows painted top down, `y` the next row's top.
struct Column<'a> {
    painter: &'a Painter,
    x: f32,
    y: f32,
}

impl Column<'_> {
    fn text(&mut self, text: &str, size: f32, colour: Color32) {
        let font = FontId::new(size, if size < 20.0 { regular() } else { semibold() });
        self.painter.text(Pos2::new(self.x, self.y), Align2::CENTER_TOP, text, font, colour);
        self.y += size * 1.3;
    }

    fn gap(&mut self, height: f32) {
        self.y += height;
    }

    fn rule(&mut self) {
        self.gap(10.0);
        let half = WIDTH / 2.0 - 40.0;
        self.painter.hline((self.x - half)..=(self.x + half), self.y, (1.0, RULE));
        self.gap(14.0);
    }

    /// Centred rows of wrapped text: a greedy word wrap at `width`, one row per line.
    fn wrapped(&mut self, text: &str, size: f32, colour: Color32, width: f32) {
        let font = FontId::proportional(size);
        let space = self.painter.layout_no_wrap(" ".to_owned(), font.clone(), colour).size().x;
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        let mut used = 0.0;
        for word in text.split_whitespace() {
            let w = self.painter.layout_no_wrap(word.to_owned(), font.clone(), colour).size().x;
            if !line.is_empty() && used + space + w > width {
                lines.push(std::mem::take(&mut line));
                used = 0.0;
            }
            if !line.is_empty() {
                line.push(' ');
                used += space;
            }
            line.push_str(word);
            used += w;
        }
        if !line.is_empty() {
            lines.push(line);
        }
        for line in lines {
            self.text(&line, size, colour);
        }
    }

    /// The cone guide: each line with a cone of its colour, the lines' block centred.
    fn cones(&mut self, lines: &str, colours: &[Color32]) {
        let font = FontId::proportional(15.0);
        let galleys: Vec<_> =
            lines.lines().map(|line| self.painter.layout_no_wrap(line.to_owned(), font.clone(), TEXT)).collect();
        let width = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 22.0;
        let left = self.x - width / 2.0;
        for (k, galley) in galleys.into_iter().enumerate() {
            let height = galley.size().y;
            if let Some(colour) = colours.get(k) {
                cone(self.painter, Pos2::new(left + 7.0, self.y + height / 2.0), *colour);
            }
            self.painter.galley(Pos2::new(left + 22.0, self.y), galley, TEXT);
            self.y += height + 4.0;
        }
    }

    /// The lesson's times side by side, each a small label over its value; `reached` (the verdict's tier) is gold.
    fn times(&mut self, school: &State, reached: Option<u32>) {
        let passed = reached.is_some_and(|v| (1..4).contains(&v));
        let cells = [
            (t!("ingame.school.pass"), school.pass, passed),
            (t!("ingame.school.perfect"), school.perfect, reached == Some(4)),
        ];
        for (i, (name, time, hit)) in cells.into_iter().enumerate() {
            let x = self.x + if i == 0 { -80.0 } else { 80.0 };
            let at = |dy| Pos2::new(x, self.y + dy);
            self.painter.text(at(0.0), Align2::CENTER_TOP, name, FontId::proportional(12.0), DIM);
            let colour = if hit { ACCENT } else { TEXT };
            self.painter.text(at(16.0), Align2::CENTER_TOP, seconds(time), FontId::new(20.0, semibold()), colour);
        }
        self.y += 44.0;
    }
}

/// A small traffic cone centred on `at`.
fn cone(painter: &Painter, at: Pos2, colour: Color32) {
    let (top, base) = (Pos2::new(at.x, at.y - 7.0), at.y + 6.0);
    let shape = egui::Shape::convex_polygon(
        vec![top, Pos2::new(at.x + 4.5, base), Pos2::new(at.x - 4.5, base)],
        colour,
        egui::Stroke::NONE,
    );
    painter.add(shape);
    painter.rect_filled(Rect::from_center_size(Pos2::new(at.x, base + 1.0), Vec2::new(12.0, 2.0)), 1.0, colour);
}

/// A panel behind what `body` paints: an invisible pass measures the body's height, the second paints it.
fn panel(painter: &Painter, screen: Rect, body: impl Fn(&mut Column)) {
    let top = screen.min.y + screen.height() * TOP;
    let mut hidden = painter.clone();
    hidden.set_invisible();
    let mut measure = Column { painter: &hidden, x: 0.0, y: 0.0 };
    body(&mut measure);
    let rect = Rect::from_min_size(Pos2::new(screen.center().x - WIDTH / 2.0, top), Vec2::new(WIDTH, measure.y + 36.0));
    painter.rect_filled(rect, 8.0, PANEL);
    body(&mut Column { painter, x: rect.center().x, y: top + 18.0 });
}

/// The brief's panel: the lesson's label and title, the instruction, the cone guide, the times when timed, and the
/// confirm's key.
fn brief_panel(painter: &Painter, screen: Rect, school: &State) {
    let brief = brief(school.lesson);
    panel(painter, screen, |c| {
        c.text(&label(school.lesson), 13.0, ACCENT);
        if let Some(brief) = brief {
            c.text(brief.title, 26.0, LIT);
            c.gap(2.0);
            c.text(brief.instruction, 16.0, TEXT);
            if let Some(colours) = brief.colours {
                c.rule();
                c.cones(brief.cones, colours);
            }
        }
        if school.timed() {
            c.rule();
            c.times(school, None);
        }
        c.gap(10.0);
        c.text(t!("ingame.school.start_lesson"), 13.0, DIM);
    });
}

/// A short toast under the progress line.
fn toast_panel(painter: &Painter, screen: Rect, toast: Toast) {
    let panel = Rect::from_center_size(Pos2::new(screen.center().x, screen.min.y + 96.0), Vec2::new(240.0, 40.0));
    painter.rect_filled(panel, 8.0, PANEL);
    painter.text(panel.center(), Align2::CENTER_CENTER, toast.text(), FontId::new(20.0, semibold()), ACCENT);
}

/// The end's panel: the lesson, the verdict with its grade, the failed end's reasons, the time and the
/// lesson's times.
fn verdict_panel(painter: &Painter, screen: Rect, school: &State, verdict: u32) {
    let title = brief(school.lesson).map(|b| b.title.to_uppercase());
    panel(painter, screen, |c| {
        c.text(
            &t!(
                "ingame.school.lesson_title",
                number = number(school.lesson),
                title = title.as_deref().unwrap_or_default()
            ),
            13.0,
            DIM,
        );
        let colour = match verdict {
            4 => ACCENT,
            1..=3 => LIT,
            _ => LAMP_ON,
        };
        c.text(verdict_text(verdict), 30.0, colour);
        if verdict == 0 {
            for reason in &school.reasons {
                c.wrapped(reason, 15.0, TEXT, WIDTH - 80.0);
            }
        }
        if verdict > 0 {
            grade(c.painter, Pos2::new(c.x, c.y + 4.0), verdict);
            c.gap(22.0);
        }
        c.text(&time_label(f64::from(school.time)), 22.0, LIT);
        if school.timed() {
            c.rule();
            c.times(school, Some(verdict));
        }
    });
}

/// Four pips centred on `at`, the grade's filled.
fn grade(painter: &Painter, at: Pos2, verdict: u32) {
    for i in 0..4 {
        let centre = Pos2::new(at.x + (i as f32 - 1.5) * 22.0, at.y + 6.0);
        if i < verdict {
            painter.circle_filled(centre, 6.0, ACCENT);
        } else {
            painter.circle_stroke(centre, 6.0, (1.5, DIM));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_school::Lesson;

    /// The keys the briefs come from (`Lesson::title_key`, `brief_keys`, and the number labels).
    fn keys(lesson: Lesson) -> (String, (String, String)) {
        let number = if lesson.index() < Lesson::FIRST_ADVANCED {
            format!("RSM_LESSON_NRB{}", lesson.index() + 1)
        } else {
            format!("RSM_LESSON_NRA{}", lesson.index() - Lesson::FIRST_ADVANCED + 1)
        };
        (number, lesson.brief_keys())
    }

    /// The texts are the English table's.
    #[test]
    fn the_texts_are_the_games() {
        let strings = rbr_formats::strings::english();
        let game = |key: &str| strings.get(key).unwrap().trim_end().replace('\n', " ");
        for lesson in Lesson::all() {
            let (number_key, (instruction, cones)) = keys(lesson);
            let brief = brief(lesson.index()).unwrap();
            assert_eq!(format!("Lesson {}.", number(lesson.index())), game(&number_key), "{lesson:?}");
            assert_eq!(brief.title, game(lesson.title_key()), "{lesson:?}");
            assert_eq!(brief.instruction, game(&instruction), "{lesson:?}");
            assert_eq!(brief.cones.replace('\n', " "), game(&cones), "{lesson:?}");
        }
        assert_eq!(brief(Lesson::COUNT), None);
    }

    #[test]
    fn verdicts_read_the_grades() {
        assert_eq!(verdict_text(4), "Perfect");
        assert_eq!(verdict_text(1), "Passed");
        assert_eq!(verdict_text(3), "Passed");
        assert_eq!(verdict_text(0), "Failed");
    }

    #[test]
    fn incidents_map_to_their_toasts() {
        assert_eq!(Toast::of(0), None);
        assert_eq!(Toast::of(1), None);
        assert_eq!(Toast::of(2), Some(Toast::TooSlow));
        assert_eq!(Toast::of(3), Some(Toast::TooSlow));
        assert_eq!(Toast::of(4), Some(Toast::TooFast));
        assert_eq!(Toast::of(5), Some(Toast::TooFast));
        assert_eq!(Toast::of(6), None);
    }

    #[test]
    fn states_follow_the_record() {
        let record = Record { lesson: 2, state: school::STATE_BRIEF, ..Record::default() };
        let state = State::of(&record);
        assert_eq!((state.lesson, state.phase, state.verdict), (2, Phase::Brief, None));
        assert!(!state.timed());
        let record = Record {
            lesson: 2,
            state: school::STATE_ENDED,
            verdict: 3,
            time: 9.4,
            perfect: 9.0,
            pass: 10.0,
            incident: 0,
            ..Record::default()
        };
        let state = State::of(&record);
        assert_eq!((state.phase, state.verdict), (Phase::Ended, Some(3)));
        assert!(state.timed());
        assert_eq!(Phase::of(99), Phase::Driving);
    }
}

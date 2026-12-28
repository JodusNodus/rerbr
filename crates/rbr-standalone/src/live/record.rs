//! An answer's records beside the car's picture: the race's end and its page, the pause menu, the school, the laps, the
//! flow and the dash.

use super::picture::dash;
use super::{Live, RallyNext};
use crate::physics::{chain, why};
use rbr_gameplay::flow::{EndPage, FlowEvents, Message, StageEnd};
use rbr_gameplay::markers::PaceCallout;
use rbr_gameplay::stage::State;
use rbr_recording::dash::Dash;
use rbr_recording::flow::{Flow, MessageBox};
use rbr_recording::laps::Laps;
use rbr_recording::menu::Menu;
use rbr_recording::school::{self, School};
use rbr_school::SchoolEvent;
use rbr_session::EndRule;
use std::any::Any;

impl<'a> Live<'a> {
    /// The end page the race's end opens (`CApplication::M00480810`): `Test3B20` on the car as it is now, and the
    /// rally's last stage from `--rally-next`.
    pub(super) fn end_page(&self, end: &StageEnd) -> EndPage {
        let drivable = self.drivable();
        EndPage::of(self.game.flow().mode(), end, drivable, self.rally_next == RallyNext::End)
    }

    /// The race's end: the log, and a finished race's times offered to the stage record and the personal best
    /// (`M00567330`, with `--saves`) where the finish line has not ([`Self::finish_line`]).
    pub(super) fn race_end(&mut self, step: u32, end: &StageEnd) {
        let page = self.end_page(end);
        eprintln!("step {step}: the race ended: {:?}, {:?}, end page {:#x}", end.cause, end.end_race, page.value());
        self.report_so_far();
        if let Some(school) = &self.school {
            // `EvalFilters` on the HUD's time and the car's damage; a lesson's drive keeps no stage record.
            let damage = self.carried_damage();
            let (lesson, verdict) = (school.lesson(), school.verdict(end.end_race.time, &damage));
            eprintln!("step {step}: rally school lesson {} verdict {verdict} of 4", lesson.index());
            self.school_verdict = Some(verdict);
            if let Some(saves) = self.saves.as_mut() {
                match saves.school(lesson, verdict) {
                    Ok(results) => eprintln!("step {step}: the school results are {results:?}"),
                    Err(e) => eprintln!("step {step}: the school result was not saved: {e}"),
                }
            }
            return;
        }
        if self.laps.is_some() {
            // A circuit session keeps its best lap (`collect_lap_events`), not a stage record: its time is a number of laps.
            return;
        }
        if end.finished() {
            self.offer_times(step, [end.end_race.splits[0], end.end_race.splits[1], end.end_race.time]);
        }
    }

    /// The finish line: the race's times are offered to the records there, since the race itself ends up to 20 s later
    /// ([`rbr_gameplay::flow::FINISH_DELAY`]) and the player may restart or close before that. Ours; the game offers
    /// them at the race's end. A lesson and a circuit session keep no stage record.
    pub(super) fn finish_line(&mut self, step: u32) {
        self.report_so_far();
        if self.school.is_none() && self.laps.is_none() {
            let end = self.game.end_now().end_race;
            self.offer_times(step, [end.splits[0], end.splits[1], end.time]);
        }
    }

    /// Offers the splits and the race time to the stage record and the personal best, once a race.
    fn offer_times(&mut self, step: u32, times: [f32; 3]) {
        let Some(saves) = self.saves.as_mut().filter(|s| !s.written()) else { return };
        match saves.finish(times) {
            Ok(update) => {
                let standing = saves.standing();
                eprintln!(
                    "step {step}: new stage record {}, new personal best {}; the record is {:.2} s by {:?}, the personal best {:?}",
                    update.record,
                    update.personal,
                    standing.record.time,
                    standing.record.holder,
                    standing.personal.map(|p| p.time),
                );
            }
            Err(e) => eprintln!("step {step}: the records were not saved: {e}"),
        }
    }

    /// Where the race stands for the viewer's pause menu (MNU1).
    pub(super) fn menu(&self) -> Menu {
        let flow = self.game.flow();
        let state = self.game.stage().state();
        let driving = state == State::Driving && flow.end().is_none() && flow.message().is_none();
        Menu {
            mode: flow.mode().value(),
            driving,
            help: driving && self.game.help_offered(),
            over: state == State::Ended,
        }
    }

    /// The school record (SCH1) after MNU1, only for a lesson's drive: the lesson, where it stands, the kept
    /// verdict (none before the end), the race time and the lesson's times, this answer's last incident code, the
    /// stop when the flow moved since the last answer, the ids `Trigger` queued this answer, and the failed end's
    /// reasons (only once the verdict is known and failed). Takes the answer's events, as the viewer's panels
    /// and speech read them.
    pub(super) fn school_record(&mut self) -> Option<Vec<u8>> {
        let school = self.school.as_mut()?;
        let events = school.take_events();
        let state = match self.game.stage().state() {
            State::Countdown => school::STATE_BRIEF,
            State::Ended => school::STATE_ENDED,
            _ => school::STATE_DRIVING,
        };
        let incident = events
            .iter()
            .rev()
            .find_map(|event| match event {
                SchoolEvent::Incident { code } => Some(*code as u32),
                _ => None,
            })
            .unwrap_or(0);
        let speech: Vec<u32> = events.iter().flat_map(|event| school.speech_ids(event)).collect();
        let stop = self.school_state != Some(state);
        self.school_state = Some(state);
        let verdict = self.school_verdict.unwrap_or(school::NO_VERDICT);
        let time = self.game.race_clock().time as f32;
        let reasons = if state == school::STATE_ENDED && verdict == 0 {
            school
                .failure_reasons(time)
                .into_iter()
                .map(|reason| school::Reason { lesson: reason.lesson, key: reason.key })
                .collect()
        } else {
            Vec::new()
        };
        Some(
            School {
                lesson: school.lesson().index(),
                state,
                verdict,
                time,
                perfect: school.bank().perfect_time,
                pass: school.bank().pass_time,
                incident,
                stop,
                speech,
                reasons,
            }
            .record(),
        )
    }

    /// The circuit record (LAP1) after SCH1, only for a circuit session: the lap in progress and its time, the last
    /// and best laps, and the sector times of this lap and of the best.
    pub(super) fn laps_record(&self) -> Option<Vec<u8>> {
        let timing = self.laps.as_ref()?.timing();
        let elapsed = timing.lap_elapsed(self.game.elapsed()).unwrap_or(0.0);
        Some(
            Laps {
                lap: timing.lap().unwrap_or(0),
                laps: match timing.rule() {
                    EndRule::Finish => 1,
                    EndRule::Laps(n) => n,
                    EndRule::Time(_) | EndRule::Open => 0,
                },
                finished: timing.finished(),
                elapsed,
                last: timing.lap_times().last().copied().unwrap_or(0.0),
                best: timing.best().unwrap_or(0.0),
                sectors: timing.sector_times().to_vec(),
                best_sectors: timing.best_sector_times().to_vec(),
            }
            .record(),
        )
    }

    /// The FLW1 record of an answer's frames: their `events`, and where the flow stands after them.
    pub(super) fn flow(&self, events: &FlowEvents) -> Flow {
        let flow = self.game.flow();
        let tints = flow.tints();
        Flow {
            helicopter_called: events.helicopter_called,
            rally_incident: events.rally_incident,
            finish_line: events.finish_line,
            ended: events.end.is_some(),
            page: events.end.map_or(0, |end| self.end_page(&end).value()),
            helicopter_active: flow.helicopter_active(),
            message: flow.message().map(|m| match m {
                Message::RetireBystand => MessageBox::RetireBystand,
                Message::RetireOffstage => MessageBox::RetireOffstage,
            }),
            service_next: self.rally_next == RallyNext::Service,
            red: tints.red,
            black: tints.black,
        }
    }

    /// The dash record now (`dash`), with the step's signals and callouts.
    pub(super) fn dash(&self, signals: (Option<[u32; 2]>, Option<u32>), pace: &[&PaceCallout]) -> Dash {
        let jumped = self.game.race_clock().jumped;
        let mut dash = dash(
            &self.car_data().dash,
            &self.stage.track,
            &self.track,
            self.game.markers().keys(),
            signals,
            pace,
            self.game.assist_settings().false_start_warning(jumped),
            self.time_of_day.map(|t| t as f32),
        );
        if self.game.free_roam() {
            dash.wrong_way = false;
        }
        dash
    }

    /// Where a step's panic stopped the run: the step, the reason, the call chain and the bindings run in the step.
    pub(super) fn stop_text(&self, e: &(dyn Any + Send), runs: u64) -> String {
        format!(
            "step {}: {} in {}, after {} binding runs of the step",
            self.start + self.answered,
            why(e),
            chain(&self.playback.runner),
            self.playback.runner.runs() - runs
        )
    }
}

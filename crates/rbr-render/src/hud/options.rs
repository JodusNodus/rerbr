//! The HUD's options, chosen in the launcher and given to the viewer: the flags they are and their reading.

use super::layout::{Layout, SCALES};
use super::model::STACK_MAX;
use super::pace::{CardMode, PaceCard, CARD_SCALES};
use super::Parts;
use crate::options::{Args, Flag};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The HUD drawn (`--no-hud` when off).
    pub show: bool,
    /// The speed in mph (`--mph`), else km/h.
    pub mph: bool,
    /// The frame rate shown (`--fps`).
    pub fps: bool,
    /// `--pace-stack N`: the pace stack's notes (`PN_STACK`, 0 to 8 here, 4 in the game; 0, its default, hides it).
    pub stack: u8,
    /// `--pace-card off|card|then`, `--pace-card-scale PERCENT`: the pace card.
    pub card: PaceCard,
    /// `--hud-hide LIST`, `--hud-show LIST`: the parts shown, all but the telemetry by default.
    pub parts: Parts,
    /// `--hud-layout PART:X,Y;...`, `--hud-scale PERCENT`: where the parts stand and how large.
    pub layout: Layout,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            show: true,
            mph: false,
            fps: false,
            stack: 0,
            card: PaceCard::default(),
            parts: Parts::default(),
            layout: Layout::default(),
        }
    }
}

impl Options {
    /// The viewer's flags for them, those at their default left out: the HUD and its unit, then what it shows.
    pub fn args(&self) -> [Args; 2] {
        let card = (self.card != PaceCard::default()).then_some(self.card);
        [
            Args::default().switch("--no-hud", !self.show).switch("--mph", self.mph),
            Args::default()
                .switch("--fps", self.fps)
                .value("--pace-stack", (self.stack > 0).then_some(self.stack))
                .value("--pace-card", card.map(|card| card.mode.name()))
                .value("--pace-card-scale", card.map(|card| card.scale))
                .value("--hud-hide", self.parts.hidden())
                .value("--hud-show", self.parts.shown())
                .value("--hud-scale", Some(self.layout.scale).filter(|scale| *scale != 100))
                .value("--hud-layout", self.layout.list()),
        ]
    }

    /// Takes `flag` when it is one of theirs.
    pub fn take(&mut self, flag: &mut Flag) -> Result<bool, String> {
        match flag.name {
            "--no-hud" => self.show = false,
            "--mph" => self.mph = true,
            "--fps" => self.fps = true,
            "--pace-stack" => self.stack = flag.within("notes", 0..=STACK_MAX)?,
            "--pace-card" => self.card.mode = flag.one_of(&CardMode::ALL, CardMode::name)?,
            "--pace-card-scale" => self.card.scale = flag.within("percent", CARD_SCALES)?,
            "--hud-hide" => self.parts = self.parts.with(&flag.text("a list of HUD parts")?, false)?,
            "--hud-show" => self.parts = self.parts.with(&flag.text("a list of HUD parts")?, true)?,
            "--hud-layout" => {
                let scale = self.layout.scale;
                self.layout = Layout { scale, ..Layout::parse(&flag.text("PART:X,Y;...")?)? };
            }
            "--hud-scale" => self.layout.scale = flag.within("percent", SCALES)?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

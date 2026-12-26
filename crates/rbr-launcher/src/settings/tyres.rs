//! The physical car's tyres: the set they are of, and what they start a drive at.

use crate::pages::Choice;

/// The physical car's set of tyres (`tyre_set` in the settings).
pub use rerbr_tyre_model::catalogue::Set as TyreSet;

impl Choice for TyreSet {
    const ALL: &[Self] = &[Self::Pro, Self::Classic];
    fn name(self) -> &'static str {
        match self {
            Self::Pro => "pro",
            Self::Classic => "classic",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Pro => "Pro",
            Self::Classic => "Classic",
        }
    }
}

/// The tyres' temperature at the start (`tyre_start` in the settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TyreStart {
    /// No warmers: the air's.
    Cold,
    /// 35 °C, the WRC's limit for heating (`rbr-standalone`'s own default, `boot::TYRE_TEMP`; user decision 2026-12-23).
    #[default]
    Heated,
    /// 60 °C: inside every tarmac tyre's working window.
    Preheated,
}

impl TyreStart {
    /// The temperature, °C, in air of `air`.
    pub fn celsius(self, air: i32) -> i32 {
        match self {
            Self::Cold => air,
            Self::Heated => air.max(35),
            Self::Preheated => air.max(60),
        }
    }
}

impl Choice for TyreStart {
    const ALL: &[Self] = &[Self::Cold, Self::Heated, Self::Preheated];
    fn name(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Heated => "heated",
            Self::Preheated => "preheated",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Cold => "Cold",
            Self::Heated => "35 °C",
            Self::Preheated => "60 °C",
        }
    }
}

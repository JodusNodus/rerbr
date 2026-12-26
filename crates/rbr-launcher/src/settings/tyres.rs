//! The physical car's tyres: the set they are of, and what they start a drive at.

use std::collections::BTreeSet;

use crate::pages::Choice;

/// The physical car's set of tyres.
pub use rerbr_tyre_model::catalogue::Set as TyreSet;

/// The tyre set picked for each car (`classic_cars = pack-evo|IMPREZA03` in the settings): the keys of the cars on the
/// Classic tyres; every other car is on Pro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarTyres(pub BTreeSet<String>);

impl CarTyres {
    /// The set of the car `key`.
    pub fn of(&self, key: &str) -> TyreSet {
        if self.0.contains(key) {
            TyreSet::Classic
        } else {
            TyreSet::Pro
        }
    }

    /// Keeps `set` for the car `key`.
    pub fn pick(&mut self, key: &str, set: TyreSet) {
        match set {
            TyreSet::Pro => _ = self.0.remove(key),
            TyreSet::Classic => _ = self.0.insert(key.to_owned()),
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_is_on_pro_until_classic_is_picked_for_it() {
        let mut tyres = CarTyres::default();
        assert_eq!(tyres.of("pack-evo"), TyreSet::Pro);
        tyres.pick("pack-evo", TyreSet::Classic);
        assert_eq!([tyres.of("pack-evo"), tyres.of("IMPREZA03")], [TyreSet::Classic, TyreSet::Pro]);
        tyres.pick("pack-evo", TyreSet::Pro);
        assert_eq!(tyres, CarTyres::default());
    }
}

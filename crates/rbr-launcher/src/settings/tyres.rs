//! The road and the tyres on it: the physical car's set, and what they start a drive at.

use std::collections::BTreeMap;

use rbr_lang::t;
use rerbr_tyre_model::tread::START_C;

use crate::catalog::{Car, TyreChoice, WEARS};
use crate::drive_page::AIRS;
use crate::pages::Choice;
use crate::settings::keys::{choice, joined_ids, text, Keys, Line};

/// The road and the tyres of the next drive.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Road {
    /// Tarmac maps driven with the gravel car in Rally or Circuit.
    pub gravel_maps: Vec<u32>,
    /// The road's wear (0 new, 1 normal, 2 worn), applied where the stage offers it (`stage_wear`); none takes the
    /// game's: drawn by the random weather, else new. The key `wear` always held one, so it is not read.
    pub wear: Option<u32>,
    pub tyre: TyreChoice,
    /// What the physical car's tyres start at (`rbr-standalone --tyre-temp`).
    pub tyre_start: TyreStart,
    /// The air's temperature for the physical car, °C (`rbr-standalone --air-temp`); none is the stage's own
    /// (`Form::temperatures`).
    pub air: Option<i32>,
}

impl Road {
    pub fn read(&self, keys: &Keys) -> Self {
        let tyre = |text: &str| match text {
            "auto" => Some(TyreChoice::Auto),
            tyre => tyre.parse().ok().filter(|n| *n <= 6).map(TyreChoice::Fixed),
        };
        Road {
            gravel_maps: keys.ids("gravel_setup_maps"),
            wear: keys.one_of("road_wear", &[0, 1, 2], |wear| WEARS[wear as usize]),
            tyre: keys.parsed("tyre", tyre).unwrap_or(self.tyre),
            tyre_start: keys.choice("tyre_start").unwrap_or(self.tyre_start),
            air: keys.number("air_temp").filter(|air| AIRS.contains(&Some(*air))),
        }
    }

    pub fn lines(&self) -> Vec<Line> {
        let tyre = match self.tyre {
            TyreChoice::Auto => "auto".to_owned(),
            TyreChoice::Fixed(n) => n.to_string(),
        };
        vec![
            ("gravel_setup_maps", joined_ids(&self.gravel_maps)),
            ("road_wear", self.wear.and_then(|wear| text(WEARS[wear.min(2) as usize]))),
            ("tyre", text(tyre)),
            ("tyre_start", choice(self.tyre_start)),
            ("air_temp", self.air.and_then(text)),
        ]
    }
}

/// The physical car's set of tyres.
pub use rerbr_tyre_model::catalogue::Set as TyreSet;

/// The tyre sets picked for cars, by their keys (`classic_cars = pack-evo|IMPREZA03` and `pro_cars = spec-...` in the
/// settings). Every other car is on its own ([`Car::tyre_set`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarTyres(BTreeMap<String, TyreSet>);

impl CarTyres {
    /// The cars of each set, by their keys.
    pub fn new(sets: impl IntoIterator<Item = (TyreSet, Vec<String>)>) -> Self {
        Self(sets.into_iter().flat_map(|(set, keys)| keys.into_iter().map(move |key| (key, set))).collect())
    }

    /// The keys of the cars picked onto `set`.
    pub fn on(&self, set: TyreSet) -> Vec<String> {
        self.0.iter().filter(|(_, picked)| **picked == set).map(|(key, _)| key.clone()).collect()
    }

    /// The set `car` runs.
    pub fn of(&self, car: &Car) -> TyreSet {
        self.0.get(&car.key).copied().unwrap_or(car.tyre_set)
    }

    /// Keeps `set` for `car`; its own needs no keeping.
    pub fn pick(&mut self, car: &Car, set: TyreSet) {
        if set == car.tyre_set {
            self.0.remove(&car.key);
        } else {
            self.0.insert(car.key.clone(), set);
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
            Self::Pro => t!("conditions.tyres_pro"),
            Self::Classic => t!("conditions.tyres_classic"),
        }
    }
}

/// The tyres' temperature at the start (`tyre_start` in the settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TyreStart {
    /// No warmers: the air's.
    Cold,
    /// The same warmers as the physical car uses when launched directly.
    #[default]
    Heated,
}

impl TyreStart {
    /// The temperature, °C, in air of `air`.
    pub fn celsius(self, air: i32) -> i32 {
        match self {
            Self::Cold => air,
            Self::Heated => air.max(START_C as i32),
        }
    }
}

impl Choice for TyreStart {
    const ALL: &[Self] = &[Self::Cold, Self::Heated];
    fn name(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Heated => "heated",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Cold => t!("conditions.tyres_cold"),
            Self::Heated => "35 °C",
        }
    }
    /// A player who previously chose the hotter setting still uses warmers.
    fn parse(text: &str) -> Option<Self> {
        match text {
            "preheated" => Some(Self::Heated),
            _ => rbr_render::options::named(Self::ALL, Self::name, text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_is_on_its_own_set_until_another_is_picked_for_it() {
        let car = |key: &str, tyre_set| Car { key: key.into(), tyre_set, ..Car::default() };
        let (evo, alpine) = (car("pack-evo", TyreSet::Pro), car("spec-alpine", TyreSet::Classic));
        let mut tyres = CarTyres::default();
        assert_eq!([tyres.of(&evo), tyres.of(&alpine)], [TyreSet::Pro, TyreSet::Classic]);
        tyres.pick(&evo, TyreSet::Classic);
        tyres.pick(&alpine, TyreSet::Pro);
        assert_eq!([tyres.of(&evo), tyres.of(&alpine)], [TyreSet::Classic, TyreSet::Pro]);
        assert_eq!([tyres.on(TyreSet::Classic), tyres.on(TyreSet::Pro)], [["pack-evo"], ["spec-alpine"]]);
        assert_eq!(CarTyres::new(TyreSet::ALL.iter().map(|&set| (set, tyres.on(set)))), tyres);
        tyres.pick(&evo, TyreSet::Pro);
        tyres.pick(&alpine, TyreSet::Classic);
        assert_eq!(tyres, CarTyres::default());
    }
}

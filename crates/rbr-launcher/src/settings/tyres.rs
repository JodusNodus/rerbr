//! The physical car's tyres: the set they are of, and what they start a drive at.

use std::collections::BTreeMap;

use crate::catalog::Car;
use crate::pages::Choice;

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

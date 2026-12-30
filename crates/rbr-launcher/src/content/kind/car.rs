//! NGP car packs: a physics zip (a folder holding `common.lsp`, gvrc.de's `<Car> - NGP Physics.zip`), a model
//! archive (a `.sgc`) and a sound-bank archive (`.bank`). Dropped together they are matched by name (as
//! `car_packs::pick_model` does) into one `car_packs::Download` each. A model alone has no car to go to; sound banks
//! alone (any archive or folder) are a sound for a car already there (`car_sounds`).

use std::path::PathBuf;

use rbr_lang::t;

use super::{Ctx, Found, Item, Kind};
use crate::car_packs::{self, strip_end, Added, Download, BANKS, MODEL, PHYSICS};
use crate::car_sounds;
use crate::content::source::{Entry, Source};
use crate::content::{stem, Goto, Outcome, Refresh};

pub struct Car;

const PHYSICS_ROLE: &str = "physics";
const MODEL_ROLE: &str = "model";
const BANKS_ROLE: &str = "banks";

/// A car download's file name without the end gvrc.de gives.
fn car_name(file: &str, end: &str) -> String {
    strip_end(file, end).unwrap_or_else(|| stem(file)).to_owned()
}

impl Kind for Car {
    fn detect(&self, src: &dyn Source) -> Option<Found> {
        let lower = src.name().to_ascii_lowercase();
        let file = Entry::file_lower;
        let any = |test: &dyn Fn(&crate::content::source::Entry) -> bool| src.entries().iter().any(test);
        let packed = |end: &str| !src.is_dir() && lower.ends_with(end);
        let (tag, label) = if packed(".zip") && any(&|e| e.path.len() <= 2 && file(e) == "common.lsp") {
            (PHYSICS_ROLE, t!("content.kind.car"))
        } else if packed(".7z") && any(&|e| e.path.len() >= 2 && file(e).ends_with(".sgc")) {
            (MODEL_ROLE, t!("content.kind.car_model"))
        } else if !any(&|e| file(e).ends_with(".sgc") || file(e) == "common.lsp") && !car_sounds::banks(src).is_empty()
        {
            (BANKS_ROLE, car_sounds::KIND)
        } else {
            return None;
        };
        Some(Found { tag, ..Found::new(label) })
    }

    fn add(&self, item: &Item, ctx: &Ctx) -> Vec<Outcome> {
        if item.found.tag == BANKS_ROLE {
            return car_sounds::add(ctx.home, item.src, &ctx.known.sounds, ctx.report, ctx.cancel);
        }
        let why = t!("content.car.alone");
        vec![Outcome::failed(&item.src.name(), t!("content.kind.car"), why)]
    }

    fn add_all(&self, items: &[Item], ctx: &Ctx) -> Vec<Outcome> {
        let paths = |role: &str| -> Vec<PathBuf> {
            items.iter().filter(|i| i.found.tag == role).map(|i| i.src.path().to_owned()).collect()
        };
        // Only gvrc.de's `.7z` goes with a physics zip: `car_packs` unpacks no other.
        let seven = |p: &PathBuf| p.is_file() && strip_end(&p.to_string_lossy(), ".7z").is_some();
        let (sevens, other): (Vec<PathBuf>, Vec<PathBuf>) = paths(BANKS_ROLE).into_iter().partition(seven);
        let (downloads, mut left) = group(&paths(PHYSICS_ROLE), &paths(MODEL_ROLE), &sevens);
        left.extend(other);
        let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut out: Vec<Outcome> = Vec::new();
        for path in left {
            let item = items.iter().find(|i| i.src.path() == path);
            out.extend(item.map(|i| self.add(i, ctx)).unwrap_or_default());
        }
        if downloads.is_empty() {
            return out;
        }
        ctx.step(t!("content.step.cars"));
        let added = car_packs::add_downloads(&ctx.home.join(car_packs::DIR), &downloads, ctx.report, ctx.cancel);
        out.extend(outcomes(added, downloads.iter().map(|d| name(&d.physics))));
        out
    }
}

/// What became of the cars `names`, for the notice.
pub fn outcomes(added: Result<Vec<Added>, String>, names: impl Iterator<Item = String>) -> Vec<Outcome> {
    let outcome = |a: Added| match a.result {
        Ok((car, model)) => {
            let place = match model {
                Some(_) => t!("content.car.added"),
                None => t!("content.car.stand_in"),
            };
            Outcome::added(&a.download, t!("content.kind.car"), &car, place, Goto::Cars)
        }
        Err(e) => Outcome::failed(&a.download, t!("content.kind.car"), e),
    };
    let outcomes: Vec<Outcome> = match added {
        Ok(added) => added.into_iter().map(outcome).collect(),
        Err(e) => names.map(|name| Outcome::failed(&name, t!("content.kind.car"), e.clone())).collect(),
    };
    outcomes.into_iter().map(|o| o.refreshing(Refresh::Cars)).collect()
}

/// The physics zips of `physics` with the model and the sound banks that go with each, by name; the model and banks
/// archives that go with none.
pub fn group(physics: &[PathBuf], models: &[PathBuf], banks: &[PathBuf]) -> (Vec<Download>, Vec<PathBuf>) {
    let file = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut models: Vec<(String, &PathBuf)> = models.iter().map(|p| (car_name(&file(p), MODEL), p)).collect();
    let mut banks: Vec<(String, &PathBuf)> = banks.iter().map(|p| (car_name(&file(p), BANKS), p)).collect();
    let take = |pool: &mut Vec<(String, &PathBuf)>, car: &str| {
        let names: Vec<&str> = pool.iter().map(|(n, _)| n.as_str()).collect();
        let at = car_packs::pick_model(&[car], &names)?;
        Some(pool.remove(at).1.clone())
    };
    let downloads = physics
        .iter()
        .map(|p| {
            let car = car_name(&file(p), PHYSICS);
            Download {
                physics: p.clone(),
                model: take(&mut models, &car),
                banks: take(&mut banks, &car),
                group: None,
                drive_train: None,
                year: None,
            }
        })
        .collect();
    let left = models.into_iter().chain(banks).map(|(_, p)| p.clone()).collect();
    (downloads, left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::source::Fake;

    #[test]
    fn the_three_pieces_are_told_apart() {
        let role = |name: &str, files: &[&str]| Car.detect(&Fake::new(name, false, files)).map(|f| f.tag);
        assert_eq!(role("Ford Fiesta R5 - NGP Physics.zip", &["common.lsp", "engine.lsp"]), Some("physics"));
        assert_eq!(role("x.zip", &["Ford_Fiesta_R5/common.lsp"]), Some("physics"));
        let model = ["Cars/Ford Fiesta/Ford Fiesta.sgc", "Cars/Ford Fiesta/a.dds"];
        assert_eq!(role("Ford Fiesta - Model.7z", &model), Some("model"));
        let banks = ["AudioFMOD/fiesta.bank", "AudioFMOD/fiesta.strings.bank"];
        assert_eq!(role("Ford Fiesta R5 - banks.7z", &banks), Some("banks"));
        // A sound on its own comes in any archive; a model's archive with its sound is the model's.
        assert_eq!(role("Fiesta_bitto69.rar", &["F/f.bank", "F/f.strings.bank", "F/f.txt"]), Some("banks"));
        assert_eq!(role("a.7z", &["Cars/F/F.sgc", "AudioFMOD/f.bank", "AudioFMOD/f.strings.bank"]), Some("model"));
        assert_eq!(role("a.zip", &["readme.txt"]), None);
        assert_eq!(car_name("Ford Fiesta R5 - NGP Physics.zip", PHYSICS), "Ford Fiesta R5");
    }

    #[test]
    fn cars_are_grouped_by_their_names() {
        let p = |s: &str| PathBuf::from(s);
        let physics = [p("/d/Ford Fiesta R5 - NGP Physics.zip"), p("/d/Audi quattro - NGP Physics.zip")];
        let models = [p("/d/Ford Fiesta - Model.7z"), p("/d/Skoda Fabia - Model.7z")];
        let banks = [p("/d/Audi quattro - banks.7z")];
        let (downloads, left) = group(&physics, &models, &banks);
        assert_eq!(downloads[0].model, Some(p("/d/Ford Fiesta - Model.7z")));
        assert_eq!(downloads[0].banks, None);
        let second = (downloads[1].model.clone(), downloads[1].banks.clone());
        assert_eq!(second, (None, Some(p("/d/Audi quattro - banks.7z"))));
        assert_eq!(left, [p("/d/Skoda Fabia - Model.7z")]);
    }
}

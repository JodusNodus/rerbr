//! Content > Stages: every stage, its details, the stages added and their removal. The stage browser as a page
//! (`StageBrowser::start_page`), over every map, circuits too.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rbr_gameplay::weather::{Draws, Preset};
use rbr_lang::t;
use rbr_session::LapBook;

use crate::get_page::GetMore;
use crate::official;
use crate::pages::Page;
use crate::stage_browser::{self, Action, StageBrowser, StageRow};
use crate::Form;
use rbr_render::upscale;

/// The Stages page's state.
#[derive(Default)]
pub struct StagesPage {
    browser: StageBrowser,
    sizes: Sizes,
}

impl StagesPage {
    /// Shows stage `index` (a catalog position) in the list.
    pub fn show_stage(&mut self, index: usize) {
        self.browser.show_stage(index);
    }
}

/// What upscaling each BTB stage's textures adds (`upscale::folder_added`), by folder, measured on a thread of its own
/// when the stage is first shown: a large stage's take up to half a second to read. `None` while measuring.
#[derive(Default)]
struct Sizes(Arc<Mutex<HashMap<PathBuf, Option<u64>>>>);

impl Sizes {
    /// What upscaling `folder`'s textures adds once measured; starts measuring it otherwise.
    fn get(&self, folder: &Path, ctx: &egui::Context) -> Option<u64> {
        let mut sizes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(size) = sizes.get(folder) {
            return *size;
        }
        sizes.insert(folder.to_owned(), None);
        let (sizes, folder, ctx) = (self.0.clone(), folder.to_owned(), ctx.clone());
        std::thread::spawn(move || {
            let size = upscale::folder_added(&folder);
            sizes.lock().unwrap_or_else(|e| e.into_inner()).insert(folder, size);
            ctx.request_repaint();
        });
        None
    }
}

/// The Textures fact of a stage whose textures upscaling adds `size` to: said only when the upscaler leaves some as they
/// are for the budget (`upscale::stage_plan`).
fn textures_fact(size: Option<u64>) -> Option<(&'static str, String)> {
    let size = size.filter(|&s| s > upscale::STAGE_BUDGET)?;
    let gb = size as f64 / (1u64 << 30) as f64;
    Some((t!("stages.textures"), t!("stages.textures_partly", gb = format_args!("{gb:.1}"))))
}

/// Deletes the added stage's `folder`, which must be a folder directly in `tracks` (`<files>/tracks/`): never
/// anything else.
fn remove_added(tracks: &Path, folder: &Path) -> Result<(), String> {
    let inside = match (tracks.canonicalize(), folder.canonicalize()) {
        (Ok(tracks), Ok(folder)) => folder.parent() == Some(tracks.as_path()),
        _ => false,
    };
    if !inside {
        return Err(t!("stages.not_added", folder = folder.display()));
    }
    std::fs::remove_dir_all(folder).map_err(|e| t!("stages.remove_failed", folder = folder.display(), error = e))
}

impl Form {
    /// The folder the player's stage at `index` is in: `<files>/tracks/` or the packs' (`official`). None for another
    /// source's stage.
    fn added_to(&self, index: usize) -> Option<PathBuf> {
        let map = self.catalog.maps.get(index)?;
        let folder = map.community().map(|s| &s.folder).or(map.btb().map(|b| &b.folder))?;
        [self.here().join(rbr_btb::player::TRACKS), self.pack_stages()].into_iter().find(|dir| folder.starts_with(dir))
    }

    /// The installed stage packs' folder.
    fn pack_stages(&self) -> PathBuf {
        official::Kind::Stage.dir(&self.here())
    }

    /// Lists every map for the Stages page: the circuits too, each with its reason not to start.
    pub fn list_stages_page(&mut self) {
        let rows = (self.catalog.maps.iter().enumerate())
            .map(|(i, map)| {
                let mut row = StageRow::new(i, map, self.catalog.availability(&self.season, map).err());
                let dir = self.added_to(i);
                (row.added, row.pack) = (dir.is_some(), dir == Some(self.pack_stages()));
                row.circuit = self.is_timed_circuit(i);
                row
            })
            .collect();
        self.stages_page.browser.set_rows(rows);
    }

    /// Every stage: its details, the stages added and their removal.
    pub fn stages_page(&mut self, ui: &mut egui::Ui) {
        self.stages_page.browser.start_page(self.map);
        let packs = self.pack_stages();
        let added = (0..self.catalog.maps.len()).filter(|&i| self.added_to(i).is_some_and(|dir| dir != packs)).count();
        let stages = t!("stages.count", count = self.catalog.maps.len());
        self.stages_page.browser.heading = format!("{stages} · {}", t!("browser.added_count", count = added));
        let physics_saves = self.physics_saves();
        let profile = self.championship.profile.clone();
        let (catalog, season) = (&self.catalog, &self.season);
        let upscaling = self.graphics.upscale_textures && self.upscaler;
        let (sizes, ctx) = (&self.stages_page.sizes, ui.ctx().clone());
        let facts = |row: &StageRow| {
            let weather = |preset| {
                let found = catalog.stage_weather(season, row.number, preset, Draws::default());
                found.map_or(t!("stages.no_weather").to_owned(), |(_, w)| {
                    crate::catalog::wetness_word(w.mat_words().1).to_owned()
                })
            };
            let (good, bad) = (weather(Preset::Good), weather(Preset::Bad));
            let weather = if good == bad { good } else { t!("stages.weather_good_bad", good = good, bad = bad) };
            let mut facts = vec![(t!("common.weather"), weather)];
            if row.circuit {
                let book = LapBook::load(&physics_saves.path).unwrap_or_default();
                let best = book.best(row.number, &profile);
                facts.push((
                    t!("stages.best_lap"),
                    best.map_or(t!("stages.no_lap").to_owned(), |b| rbr_render::hud::time_label(f64::from(b.lap))),
                ));
            }
            let btb = catalog.maps.get(row.index).and_then(|m| m.btb()).filter(|_| upscaling);
            facts.extend(btb.and_then(|b| textures_fact(sizes.get(&b.folder, &ctx))));
            facts.extend(catalog.also_in_fact(row.number));
            facts
        };
        let env = stage_browser::Env {
            maps: &self.catalog.maps,
            favourites: &self.favourite_maps,
            recent: &self.recent_maps,
            previews: &mut self.previews,
            facts: &facts,
        };
        match self.stages_page.browser.ui(ui, env) {
            Some(Action::Choose(index)) => {
                // Circuits open the Circuit page, which stays behind `RBR_CIRCUIT`; else they play as any stage.
                if self.is_timed_circuit(index) && crate::pages::circuit_enabled() {
                    self.choose_circuit(self.catalog.maps[index].number);
                    self.page = Page::Circuit;
                } else {
                    self.choose_stage(index);
                    self.page = Page::Drive;
                }
            }
            Some(Action::Favourite(number)) => match self.favourite_maps.iter().position(|&n| n == number) {
                Some(at) => drop(self.favourite_maps.remove(at)),
                None => self.favourite_maps.push(number),
            },
            Some(Action::Back) | None => {}
        }
        if std::mem::take(&mut self.stages_page.browser.get_more) {
            self.open_get_more(GetMore::Stages);
        }
        if let Some(index) = self.stages_page.browser.removal.take() {
            self.remove_stage(index);
        }
    }

    /// Removes the added stage at `index` of the catalog: its folder in `<files>/`, then the catalog and the
    /// lists without it. Its records and ghosts stay.
    fn remove_stage(&mut self, index: usize) {
        let Some(dir) = self.added_to(index) else { return };
        let map = &self.catalog.maps[index];
        let Some(folder) = map.community().map(|s| s.folder.clone()).or(map.btb().map(|b| b.folder.clone())) else {
            return;
        };
        if let Err(e) = remove_added(&dir, &folder) {
            self.status = e;
            return;
        }
        let selected = self.catalog.maps.get(self.map).map(|m| m.number).unwrap_or(0);
        self.catalog
            .maps
            .retain(|m| m.community().is_none_or(|s| s.folder != folder) && m.btb().is_none_or(|b| b.folder != folder));
        self.map = self.catalog.maps.iter().position(|m| m.number == selected).unwrap_or(0);
        self.list_maps();
        self.packs = official::installed(&self.here());
        // The pack's stage the player's own copy stood for is listed again.
        if folder.file_name().is_some_and(|name| self.pack_stages().join(name).is_dir()) {
            self.reload = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_directly_in_tracks_is_removed() {
        let dir = crate::test_dir("stages-remove");
        let tracks = dir.join("tracks");
        let stage = tracks.join("9001-Mine");
        std::fs::create_dir_all(stage.join("sub")).unwrap();
        std::fs::write(stage.join("sub/file"), "x").unwrap();
        let outside = dir.join("Maps").join("300-Theirs");
        std::fs::create_dir_all(&outside).unwrap();
        assert!(remove_added(&tracks, &outside).is_err());
        assert!(remove_added(&tracks, &tracks).is_err());
        assert!(remove_added(&tracks, &tracks.join("sub").join("..").join("Maps")).is_err());
        assert!(outside.exists() && tracks.exists());
        remove_added(&tracks, &stage).unwrap();
        assert!(!stage.exists() && tracks.exists());
        assert!(remove_added(&tracks, &stage).is_err(), "gone already");
    }

    #[test]
    fn only_a_stage_over_the_budget_says_so() {
        assert_eq!(textures_fact(None), None);
        assert_eq!(textures_fact(Some(upscale::STAGE_BUDGET)), None);
        let fact = textures_fact(Some(10 * (1 << 30)));
        assert_eq!(fact, Some(("Textures", "partly upscaled: all would add 10.0 GB".to_owned())));
    }
}

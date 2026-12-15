//! The player's DiRT Rally install: its data folder and the routes under `tracks/locations/<location>/<area>/route_<n>`.
//! An area (`ghymno_rally_01`) is one world its routes share (`routesplit.pssg`, `tracksplit.pssg`); a route holds what
//! differs (its course, objects, collision). Read in place, never copied.
//!
//! DiRT Rally 2.0 lays the same tree out inside archives: one `locations/<country>__<area>.nefs` per area and a
//! plain-header `game/game.nefs` with the data-level files ([`crate::nefs`]). An install of either kind exposes the
//! same reads: a [`Route`] reads files of its route and area folders, and the install reads data-level files
//! (`tracks/sponsors/...`, `postprocess/...`, `audio/materials.xml`).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::nefs::Nefs;

/// Where a route's files are read from: loose files under its folder (DiRT Rally), or one entry prefix of a
/// NeFS archive (DiRT Rally 2.0, the archive shared by all of an area's routes and opened once).
#[derive(Clone)]
enum RouteSource {
    Loose,
    Archive { archive: Arc<Nefs>, prefix: String },
}

/// The data-level files of an install: loose under the data folder (DiRT Rally), or the layers of DiRT Rally 2.0
/// (`game/game.nefs`, then the headless `game_1.dat` and `game.dat`; opened on first use and shared).
#[derive(Debug)]
enum DataFiles {
    Loose(PathBuf),
    Game(Game),
}

/// DiRT Rally 2.0's archives besides the location ones, opened at most once.
#[derive(Debug)]
struct Game {
    /// The game folder.
    dir: PathBuf,
    game: OnceLock<Option<Arc<Nefs>>>,
    /// The headless archives by data file name (`game_1.dat`), their headers found in `dirtrally2.exe`.
    dats: OnceLock<Vec<(String, Arc<Nefs>)>>,
    /// `language/language_eng.lng`.
    lng: OnceLock<Option<crate::lng::Lng>>,
}

/// The archives of DiRT Rally 2.0's data-level files, first match wins, and of its patch layers over the location
/// archives (a newer copy of a route's or area's file), in the order read.
const DATA_ORDER: [&str; 3] = ["game.nefs", "game_1.dat", "game.dat"];
const PATCH_ORDER: [&str; 2] = ["game_2_1.dat", "game_2.dat"];

impl Game {
    fn layers(&self, order: &[&str]) -> Vec<Arc<Nefs>> {
        let dats = self.dats.get_or_init(|| {
            crate::exe::headless_archives(&self.dir.join("dirtrally2.exe"), &self.dir.join("game"))
                .into_iter()
                .map(|(name, nefs)| (name, Arc::new(nefs)))
                .collect()
        });
        order
            .iter()
            .filter_map(|name| match *name {
                "game.nefs" => {
                    self.game.get_or_init(|| Nefs::open(&self.dir.join("game/game.nefs")).ok().map(Arc::new)).clone()
                }
                dat => dats.iter().find(|(n, _)| n == dat).map(|(_, a)| a.clone()),
            })
            .collect()
    }

    /// The first archive of `order` holding `path`.
    fn find(&self, order: &[&str], path: &str) -> Option<Arc<Nefs>> {
        self.layers(order).into_iter().find(|n| n.has(path))
    }
}

impl DataFiles {
    fn read(&self, rel: &str) -> Option<Vec<u8>> {
        let rel = rel.trim_matches('/');
        match self {
            DataFiles::Loose(data) => std::fs::read(data.join(rel)).ok(),
            DataFiles::Game(game) => game.find(&DATA_ORDER, rel).and_then(|nefs| nefs.read(rel).ok()),
        }
    }

    fn has(&self, rel: &str) -> bool {
        let rel = rel.trim_matches('/');
        match self {
            DataFiles::Loose(data) => data.join(rel).is_file(),
            DataFiles::Game(game) => game.find(&DATA_ORDER, rel).is_some(),
        }
    }

    /// The English text of `key` (`lng_greece_rally_01_route_0`), DiRT Rally 2.0 only.
    fn text(&self, key: &str) -> Option<String> {
        let DataFiles::Game(game) = self else { return None };
        let lng = game.lng.get_or_init(|| {
            let bytes = game.find(&DATA_ORDER, "language/language_eng.lng")?.read("language/language_eng.lng").ok()?;
            crate::lng::Lng::parse(&bytes).ok()
        });
        lng.as_ref()?.get(key).map(str::to_owned)
    }

    /// The patch layer's copy of the archive path `path` of a route or area file, when it has one.
    fn patched(&self, path: &str) -> Option<Arc<Nefs>> {
        match self {
            DataFiles::Loose(_) => None,
            DataFiles::Game(game) => game.find(&PATCH_ORDER, path),
        }
    }

    /// The names directly in archive folder `folder` (no trailing slash) of the patch layers.
    fn patch_list(&self, folder: &str) -> Vec<String> {
        match self {
            DataFiles::Loose(_) => Vec::new(),
            DataFiles::Game(game) => game.layers(&PATCH_ORDER).iter().flat_map(|n| list_in(n, folder)).collect(),
        }
    }

    /// The file names directly in the data-level folder `rel`, sorted.
    fn list(&self, rel: &str) -> Vec<String> {
        let rel = rel.trim_matches('/');
        match self {
            DataFiles::Loose(data) => {
                let mut names: Vec<String> = std::fs::read_dir(data.join(rel))
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                names.sort();
                names
            }
            DataFiles::Game(game) => {
                let mut names: Vec<String> = game.layers(&DATA_ORDER).iter().flat_map(|n| list_in(n, rel)).collect();
                names.sort();
                names.dedup();
                names
            }
        }
    }
}

/// The file names directly in the archive folder `folder` (`""` for the root).
fn list_in(nefs: &Nefs, folder: &str) -> Vec<String> {
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    nefs.entries()
        .iter()
        .filter(|e| !e.directory)
        .filter_map(|e| e.path.strip_prefix(&prefix))
        .filter(|rest| !rest.contains('/'))
        .map(str::to_owned)
        .collect()
}

/// The folder of the game's data: for DiRT Rally the one holding `tracks/locations`; for DiRT Rally 2.0 the game
/// folder itself (holding `locations/*.nefs` and `game/game.nefs`).
#[derive(Debug, Clone)]
pub struct Install {
    pub data: PathBuf,
    kind: Kind,
    data_files: Arc<DataFiles>,
    /// A DR2 install's routes, from the archives' listings, opened once.
    routes_cache: Arc<OnceLock<Vec<Route>>>,
}

#[derive(Debug, Clone)]
enum Kind {
    Loose,
    Archives {
        /// The folder holding one `<country>__<area>.nefs` per area.
        locations: PathBuf,
    },
}

/// One route of an area.
#[derive(Clone)]
pub struct Route {
    pub location: String,
    pub area: String,
    pub index: u32,
    /// `.../<location>/<area>/route_<index>`. For DiRT Rally 2.0 the archive path joined with the entry prefix
    /// (`<...>/greece__greece_rally_01.nefs/tracks/locations/greece/greece_rally_01/route_0`): it names where the
    /// route is read from, and [`Route::area_dir`] still ends at the area.
    pub dir: PathBuf,
    source: RouteSource,
    data: Arc<DataFiles>,
}

impl std::fmt::Debug for Route {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Route")
            .field("location", &self.location)
            .field("area", &self.area)
            .field("index", &self.index)
            .field("dir", &self.dir)
            .field("dirt2", &self.is_dirt2())
            .finish_non_exhaustive()
    }
}

impl Route {
    /// The area's folder, which its routes share.
    pub fn area_dir(&self) -> &Path {
        self.dir.parent().unwrap_or(&self.dir)
    }

    /// `location/area/route_<n>`, as the command line names it.
    pub fn id(&self) -> String {
        format!("{}/{}/route_{}", self.location, self.area, self.index)
    }

    /// Rally stages only: rallycross circuits and Pikes Peak have their own methods, the frontend holds none.
    pub fn is_rally(&self) -> bool {
        self.area.contains("_rally_")
    }

    /// A rallycross venue's layout (`holjes_rallycross`): a closed lap.
    pub fn is_rallycross(&self) -> bool {
        self.area.ends_with("_rallycross")
    }

    /// A Pikes Peak climb (`pikes_peak`, `pikes_peak_historic`): a stage by its gates, with a name of its own.
    pub fn is_pikes_peak(&self) -> bool {
        self.area.starts_with("pikes_peak")
    }

    /// DiRT Rally 2.0's Twin Peaks hillclimb (`usa/twin_peaks`, routes 0 to 2).
    pub fn is_twin_peaks(&self) -> bool {
        self.area == "twin_peaks"
    }

    /// Read from a DiRT Rally 2.0 archive, not loose files.
    pub fn is_dirt2(&self) -> bool {
        matches!(self.source, RouteSource::Archive { .. })
    }

    /// The bytes of `name` in the route's folder.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let name = name.trim_start_matches('/');
        match &self.source {
            RouteSource::Loose => {
                let path = self.dir.join(name);
                std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
            }
            RouteSource::Archive { archive, prefix } => {
                let path = format!("{prefix}/{name}");
                let from = self.data.patched(&path).unwrap_or_else(|| archive.clone());
                from.read(&path).map_err(|e| format!("{}/{name}: {e}", self.id()))
            }
        }
    }

    /// Whether the route's folder holds `name`.
    pub fn has(&self, name: &str) -> bool {
        let name = name.trim_start_matches('/');
        match &self.source {
            RouteSource::Loose => self.dir.join(name).is_file(),
            RouteSource::Archive { archive, prefix } => {
                let path = format!("{prefix}/{name}");
                archive.has(&path) || self.data.patched(&path).is_some()
            }
        }
    }

    /// The bytes of `name` in the area's folder (shared by the area's routes).
    pub fn read_area(&self, name: &str) -> Result<Vec<u8>, String> {
        let name = name.trim_start_matches('/');
        match &self.source {
            RouteSource::Loose => {
                let path = self.area_dir().join(name);
                std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
            }
            RouteSource::Archive { archive, prefix } => {
                let path = format!("{}/{name}", archive_prefix_area(prefix));
                let from = self.data.patched(&path).unwrap_or_else(|| archive.clone());
                from.read(&path).map_err(|e| format!("{}/{name}: {e}", self.id()))
            }
        }
    }

    /// Whether the area's folder holds `name`.
    pub fn has_area(&self, name: &str) -> bool {
        let name = name.trim_start_matches('/');
        match &self.source {
            RouteSource::Loose => self.area_dir().join(name).is_file(),
            RouteSource::Archive { archive, prefix } => {
                let path = format!("{}/{name}", archive_prefix_area(prefix));
                archive.has(&path) || self.data.patched(&path).is_some()
            }
        }
    }

    /// The game's English text for a language key; DiRT Rally 2.0 only.
    pub fn text(&self, key: &str) -> Option<String> {
        self.data.text(key)
    }

    /// The file names directly in the route's folder, sorted.
    pub fn names(&self) -> Vec<String> {
        self.list_in(false)
    }

    /// The file names directly in the area's folder, sorted.
    pub fn area_names(&self) -> Vec<String> {
        self.list_in(true)
    }

    fn list_in(&self, area: bool) -> Vec<String> {
        match &self.source {
            RouteSource::Loose => {
                let dir = if area { self.area_dir() } else { &self.dir };
                let mut names: Vec<String> = std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                names.sort();
                names
            }
            RouteSource::Archive { archive, prefix } => {
                let base = if area { archive_prefix_area(prefix) } else { prefix.clone() };
                let mut names = list_in(archive, &base);
                names.extend(self.data.patch_list(&base));
                names.sort();
                names.dedup();
                names
            }
        }
    }

    /// A data-level file (`tracks/sponsors/...`, `postprocess/...`, `audio/materials.xml`) of the install;
    /// `None` where it has none.
    pub fn read_data(&self, rel: &str) -> Option<Vec<u8>> {
        self.data.read(rel)
    }

    /// The file names directly in a data-level folder of the install, sorted.
    pub fn list_data(&self, rel: &str) -> Vec<String> {
        self.data.list(rel)
    }
}

impl Route {
    /// A loose route at `dir` with no install behind it (the identity tests' routes).
    #[cfg(test)]
    pub(crate) fn loose_for_tests(location: &str, area: &str, index: u32, dir: PathBuf) -> Route {
        Route {
            location: location.to_owned(),
            area: area.to_owned(),
            index,
            dir,
            source: RouteSource::Loose,
            data: Arc::new(DataFiles::Loose(PathBuf::new())),
        }
    }
}

/// The area prefix of a route's archive prefix (`tracks/locations/greece/greece_rally_01`).
fn archive_prefix_area(prefix: &str) -> String {
    prefix.rsplit_once("/route_").map_or_else(|| prefix.to_owned(), |(area, _)| area.to_owned())
}

/// The Steam folder names of the games.
const STEAM_FOLDER: &str = "DiRT Rally";
const STEAM_FOLDER_2: &str = "DiRT Rally 2.0";

impl Install {
    /// The install at `path`: the game folder (Feral's `share/data` under it), its data folder or `tracks` itself,
    /// for DiRT Rally; the DiRT Rally 2.0 game folder (holding `locations/*.nefs`) or its `locations` folder.
    pub fn at(path: &Path) -> Result<Install, String> {
        for data in [path.join("share/data"), path.to_owned(), path.parent().map(Path::to_owned).unwrap_or_default()] {
            if data.join("tracks/locations").is_dir() {
                let data_files = Arc::new(DataFiles::Loose(data.clone()));
                return Ok(Install { data, kind: Kind::Loose, data_files, routes_cache: Arc::new(OnceLock::new()) });
            }
        }
        // DiRT Rally 2.0: `path` is its game folder or its `locations` folder.
        let dr2 = if has_nefs(&path.join("locations")) {
            Some((path.to_owned(), path.join("locations")))
        } else if has_nefs(path) {
            Some((path.parent().map(Path::to_owned).unwrap_or_default(), path.to_owned()))
        } else {
            None
        };
        if let Some((game, locations)) = dr2 {
            let files = Game { dir: game.clone(), game: OnceLock::new(), dats: OnceLock::new(), lng: OnceLock::new() };
            return Ok(Install {
                data: game,
                kind: Kind::Archives { locations },
                data_files: Arc::new(DataFiles::Game(files)),
                routes_cache: Arc::new(OnceLock::new()),
            });
        }
        Err(format!(
            "{}: no DiRT Rally or DiRT Rally 2.0 data (tracks/locations or locations/*.nefs) found",
            path.display()
        ))
    }

    /// The install in a Steam library: each library of `libraryfolders.vdf` under the usual Steam roots, trying
    /// the DiRT Rally folder first, then DiRT Rally 2.0's.
    pub fn find() -> Option<Install> {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        let roots = [home.join(".local/share/Steam"), home.join(".steam/steam")];
        let libraries = roots.iter().flat_map(|root| {
            let vdf = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
            library_paths(&vdf).into_iter().chain([root.clone()])
        });
        libraries
            .flat_map(|library| {
                [STEAM_FOLDER, STEAM_FOLDER_2].map(|folder| library.join("steamapps/common").join(folder))
            })
            .find_map(|game| Install::at(&game).ok())
    }

    /// Whether this is a DiRT Rally 2.0 install (archives, not loose files).
    pub fn is_dirt2(&self) -> bool {
        matches!(self.kind, Kind::Archives { .. })
    }

    /// A data-level file of the install (`tracks/sponsors/...`, `postprocess/...`, `audio/materials.xml`);
    /// `None` where it has none. For DiRT Rally 2.0 it is read from `game/game.nefs`, in place.
    pub fn read_data(&self, rel: &str) -> Option<Vec<u8>> {
        self.data_files.read(rel)
    }

    /// Whether a data-level file of the install is there.
    pub fn has_data(&self, rel: &str) -> bool {
        self.data_files.has(rel)
    }

    /// The file names directly in a data-level folder of the install, sorted.
    pub fn list_data(&self, rel: &str) -> Vec<String> {
        self.data_files.list(rel)
    }

    /// The game's English text for a language key (`lng_greece_rally_01_route_0`); DiRT Rally 2.0 only.
    pub fn text(&self, key: &str) -> Option<String> {
        self.data_files.text(key)
    }

    /// Every route of every area, sorted.
    pub fn routes(&self) -> Vec<Route> {
        match &self.kind {
            Kind::Loose => self.loose_routes(),
            Kind::Archives { locations } => {
                self.routes_cache.get_or_init(|| archive_routes(locations, &self.data_files)).clone()
            }
        }
    }

    fn loose_routes(&self) -> Vec<Route> {
        let mut routes = Vec::new();
        for location in sorted_dirs(&self.data.join("tracks/locations")) {
            for area in sorted_dirs(&location) {
                for dir in sorted_dirs(&area) {
                    let Some(index) = name(&dir).strip_prefix("route_").and_then(|n| n.parse().ok()) else { continue };
                    routes.push(Route {
                        location: name(&location),
                        area: name(&area),
                        index,
                        dir,
                        source: RouteSource::Loose,
                        data: self.data_files.clone(),
                    });
                }
            }
        }
        routes.sort_by(|a, b| (&a.location, &a.area, a.index).cmp(&(&b.location, &b.area, b.index)));
        routes
    }

    /// The route `location/area/route_<n>` (or `location/area/<n>`).
    pub fn route(&self, id: &str) -> Result<Route, String> {
        let parts: Vec<&str> = id.trim_matches('/').split('/').collect();
        let [location, area, route] = parts[..] else { return Err(format!("{id}: expected LOCATION/AREA/route_N")) };
        let index: u32 =
            route.strip_prefix("route_").unwrap_or(route).parse().map_err(|_| format!("{id}: bad route"))?;
        self.routes()
            .into_iter()
            .find(|r| r.location == location && r.area == area && r.index == index)
            .ok_or_else(|| format!("{id}: no such route in {}", self.data.display()))
    }
}

/// Whether `dir` holds any `.nefs` file.
fn has_nefs(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .any(|e| e.path().extension().is_some_and(|x| x == "nefs"))
}

/// The routes of a DR2 `locations` folder, from each archive's listing: an entry
/// `tracks/locations/<location>/<area>/route_<n>/...` names its route. Each archive is opened once and shared
/// by the routes it holds.
fn archive_routes(locations: &Path, data_files: &Arc<DataFiles>) -> Vec<Route> {
    type Found = BTreeMap<(String, String, u32), (Arc<Nefs>, String, PathBuf)>;
    let mut found: Found = BTreeMap::new();
    let mut archives: Vec<PathBuf> = std::fs::read_dir(locations)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "nefs"))
        .collect();
    archives.sort();
    for path in archives {
        let Ok(nefs) = Nefs::open(&path) else { continue };
        let archive = Arc::new(nefs);
        for entry in archive.entries() {
            if entry.directory {
                continue;
            }
            let Some(rest) = entry.path.strip_prefix("tracks/locations/") else { continue };
            let mut parts = rest.split('/');
            let (Some(location), Some(area), Some(route_dir)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let Some(index) = route_dir.strip_prefix("route_").and_then(|n| n.parse().ok()) else { continue };
            let prefix = format!("tracks/locations/{location}/{area}/{route_dir}");
            found
                .entry((location.to_owned(), area.to_owned(), index))
                .or_insert_with(|| (archive.clone(), prefix, path.clone()));
        }
    }
    found
        .into_iter()
        .map(|((location, area, index), (archive, prefix, archive_path))| Route {
            dir: archive_path.join(&prefix),
            location,
            area,
            index,
            source: RouteSource::Archive { archive, prefix },
            data: data_files.clone(),
        })
        .collect()
}

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn sorted_dirs(path: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// The `"path"` values of Steam's `libraryfolders.vdf`.
fn library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let mut fields = line.split('"').skip(1).step_by(2);
            (fields.next()? == "path").then(|| fields.next().map(|p| PathBuf::from(p.replace("\\\\", "\\"))))?
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_libraries_are_read_from_their_vdf() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/home/me/.local/share/Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"/mnt/data/SteamLibrary\"\n\t\t\"label\"\t\t\"\"\n\t}\n}\n";
        assert_eq!(library_paths(vdf), [PathBuf::from("/home/me/.local/share/Steam"), "/mnt/data/SteamLibrary".into()]);
    }

    #[test]
    fn routes_are_listed_by_location_area_and_index() {
        let root = std::env::temp_dir().join(format!("rbr-dirt-rally-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["greece/ghymno_rally_01/route_1", "greece/ghymno_rally_01/route_0", "usa/pikes_peak/route_0"] {
            std::fs::create_dir_all(root.join("share/data/tracks/locations").join(dir)).unwrap();
        }
        std::fs::create_dir_all(root.join("share/data/tracks/locations/greece/ghymno_rally_01/banks")).unwrap();
        std::fs::write(
            root.join("share/data/tracks/locations/greece/ghymno_rally_01/route_1/progress_track.xml"),
            b"x",
        )
        .unwrap();
        std::fs::write(root.join("share/data/tracks/locations/greece/ghymno_rally_01/tracks_note.txt"), b"y").unwrap();
        let install = Install::at(&root).unwrap();
        assert!(!install.is_dirt2());
        let ids: Vec<String> = install.routes().iter().map(Route::id).collect();
        assert_eq!(ids, ["greece/ghymno_rally_01/route_0", "greece/ghymno_rally_01/route_1", "usa/pikes_peak/route_0"]);
        let route = install.route("greece/ghymno_rally_01/1").unwrap();
        assert!(route.is_rally() && route.area_dir().ends_with("ghymno_rally_01"));
        assert!(
            !route.is_dirt2() && route.has("progress_track.xml") && route.read("progress_track.xml").unwrap() == b"x"
        );
        assert!(route.has_area("tracks_note.txt"));
        assert_eq!(route.names(), ["progress_track.xml"]);
        assert_eq!(install.read_data("tracks/locations/greece/ghymno_rally_01/tracks_note.txt").unwrap(), b"y");
        assert!(!install.route("usa/pikes_peak/route_0").unwrap().is_rally());
        assert!(install.route("greece/ghymno_rally_01/route_7").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Over the DR2 install (`RBR_DIRT_RALLY_2`, the game folder; skipped when unset): the game folder and its
    /// `locations` folder both open, every rally area's routes list (26 areas of 6), the rallycross and Twin Peaks
    /// routes with them, and a route reads its files from its archive.
    #[test]
    fn the_dirt_rally_2_install_lists_every_route() {
        let Some(path) = std::env::var_os("RBR_DIRT_RALLY_2") else { return };
        let game = std::path::Path::new(&path);
        for at in [game.to_owned(), game.join("locations")] {
            let install = Install::at(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
            assert!(install.is_dirt2());
            let routes = install.routes();
            let count = |f: &dyn Fn(&Route) -> bool| routes.iter().filter(|r| f(r)).count();
            eprintln!(
                "{}: {} routes ({} rally, {} rallycross, {} twin peaks)",
                install.data.display(),
                routes.len(),
                count(&|r: &Route| r.is_rally()),
                count(&|r: &Route| r.is_rallycross()),
                count(&|r: &Route| r.is_twin_peaks())
            );
            assert_eq!(count(&|r: &Route| r.is_rally()), 156);
            assert_eq!(count(&|r: &Route| r.is_twin_peaks()), 3);
            assert_eq!(count(&|r: &Route| r.is_rallycross()), 12);
            assert!(routes.iter().all(Route::is_dirt2));
            let route = install.route("greece/greece_rally_01/route_0").unwrap();
            assert!(route.has_area("tracksplit.pssg") && route.has("progress_track.xml"));
            assert!(route.read("progress_track.xml").unwrap().starts_with(&[0x1a, 0x22, b'R', b'r']));
            assert!(install.has_data("audio/materials.xml"));
            // The headless archives: `game_1.dat` holds the materials and language files, `game.dat` is last.
            assert!(install.has_data("surface_materials.xml") && install.has_data("language/language_eng.lng"));
            assert!(!install.list_data("tracks/sponsors").is_empty());
        }
    }

    /// A route file a patch layer holds is read from it, not from the location archive.
    #[test]
    fn patch_layers_come_before_the_location_archive() {
        let Some(path) = std::env::var_os("RBR_DIRT_RALLY_2") else { return };
        let game = std::path::Path::new(&path);
        let install = Install::at(game).unwrap();
        let layers = crate::exe::headless_archives(&game.join("dirtrally2.exe"), &game.join("game"));
        let patch = &layers.iter().find(|(n, _)| n == "game_2_1.dat").unwrap().1;
        let entry = patch
            .entries()
            .iter()
            .find(|e| e.path.ends_with("/route_0/resetlines.cqtc") && e.path.starts_with("tracks/locations/"))
            .expect("a patched resetlines.cqtc");
        let mut parts = entry.path.split('/').skip(2);
        let id = format!("{}/{}/route_0", parts.next().unwrap(), parts.next().unwrap());
        let route = install.route(&id).unwrap();
        assert_eq!(route.read("resetlines.cqtc").unwrap(), patch.read_entry(entry).unwrap(), "{id}");
        assert!(route.names().contains(&"resetlines.cqtc".to_owned()));
    }
}

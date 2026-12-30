//! Stages of a game the player owns, converted into `tracks/` from their own install: DiRT Rally by `rbr_dirt_rally`
//! (`notes/dirt-rally.md`), Assetto Corsa Rally and its stage mods by `rerbr_acr_stages` (`notes/acr.md`). Not a
//! [`super::kind::Kind`]: nothing is recognised in a dropped file. The player chooses the game folder and the routes in
//! the picker (`game_page`), and this runs them as one Add run, one stage after the other. A stage appears whole or not
//! at all, and a cancel leaves nothing of the one it stopped. Each stage keeps its converter's provenance file, which
//! marks it as an import in the Stages list ([`crate::btb::Btb::import`]).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rbr_btb_writer::control::Control;
use rbr_dirt_rally::listing::Kind;

use super::{Goto, Outcome, Refresh};
use crate::job::{Progress, Report, Temp};

/// A game whose installed stages convert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Game {
    DirtRally,
    AssettoCorsaRally,
}

impl Game {
    pub const ALL: [Game; 2] = [Game::DirtRally, Game::AssettoCorsaRally];

    /// What a stage of it is called in the notices.
    pub fn stage(self) -> &'static str {
        match self {
            Game::DirtRally => "DiRT Rally stage",
            Game::AssettoCorsaRally => "Assetto Corsa Rally stage",
        }
    }

    /// The install in `folder`, with the stage mods of the folder `mods` where the game takes any.
    pub fn open(self, folder: &Path, mods: Option<&Path>) -> Result<Install, String> {
        Ok(match self {
            Game::DirtRally => Install::DirtRally(rbr_dirt_rally::install::Install::at(folder)?),
            Game::AssettoCorsaRally => {
                let mods: Vec<PathBuf> = mods.map(Path::to_owned).into_iter().collect();
                Install::AssettoCorsaRally(Box::new(rerbr_acr_stages::content::Content::open(folder, &mods)?))
            }
        })
    }

    /// Whether the converted stage in `folder` runs its road the other way.
    fn is_reverse(self, folder: &Path) -> bool {
        match self {
            Game::DirtRally => rbr_dirt_rally::stage::is_reverse(folder),
            Game::AssettoCorsaRally => rerbr_acr_stages::import::is_reverse(folder),
        }
    }
}

/// A route of an install, as the picker lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// As the game's converter takes it.
    pub id: String,
    /// The stage folder it is written to.
    pub folder: String,
    /// What the stage is called in the notices.
    pub title: String,
    /// Where it is, and its name in the list below that.
    pub place: String,
    pub name: String,
    /// Metres; `None` when its course does not read.
    pub length: Option<f64>,
    /// Its stage's long forward route.
    pub long: bool,
}

/// A game's install, open.
pub enum Install {
    DirtRally(rbr_dirt_rally::install::Install),
    AssettoCorsaRally(Box<rerbr_acr_stages::content::Content>),
}

impl Install {
    /// The routes that convert, each place's together.
    pub fn routes(&self) -> Result<Vec<Route>, String> {
        match self {
            Install::DirtRally(install) => {
                Ok(rbr_dirt_rally::listing::list(install).into_iter().map(dirt_route).collect())
            }
            Install::AssettoCorsaRally(content) => Ok(acr_routes(&rerbr_acr_stages::listing::variants(content)?)),
        }
    }

    /// Converts the route into `tracks`.
    fn import(&self, route: &Route, tracks: &Path, control: Control) -> Result<(), String> {
        let (name, out) = (Some(route.folder.clone()), Some(tracks.to_owned()));
        match self {
            Install::DirtRally(install) => {
                use rbr_dirt_rally::import::{import, Options};
                import(install, &route.id, &Options { name, out, ..Options::new(control) }).map(|_| ())
            }
            Install::AssettoCorsaRally(content) => {
                use rerbr_acr_stages::import::{import, Options};
                import(content, &route.id, &Options { name, out, ..Options::new(control) }).map(|_| ())
            }
        }
    }
}

fn dirt_route(listed: rbr_dirt_rally::listing::Listed) -> Route {
    // `Greece, Ghymno 1, long reverse` is listed under Greece as `Ghymno 1, long reverse`.
    let name = match listed.kind {
        Kind::Rally => listed.title.split_once(", ").map_or(listed.title.as_str(), |(_, rest)| rest).to_owned(),
        Kind::PikesPeak => listed.title.clone(),
    };
    Route {
        place: place(&listed.location),
        name,
        long: listed.kind == Kind::Rally && listed.index == 0,
        id: listed.id,
        folder: listed.folder,
        title: listed.title,
        length: listed.length,
    }
}

/// A DiRT Rally location folder's name as the list shows it.
fn place(location: &str) -> String {
    if location.len() <= 3 {
        return location.to_uppercase();
    }
    // DiRT Rally 2.0's Argentina lies in `south_america`.
    if location == "south_america" {
        return "Argentina".into();
    }
    let word = |w: &str| {
        let mut chars = w.chars();
        chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
    };
    location.split('_').map(word).collect::<Vec<_>>().join(" ")
}

fn acr_routes(variants: &[rerbr_acr_stages::listing::Variant]) -> Vec<Route> {
    let reverse = |title: &str| title.to_lowercase().ends_with("reverse");
    // A stage's long route is the longest of those whose title does not say it runs the other way.
    let long = |v: &rerbr_acr_stages::listing::Variant| {
        !reverse(&v.title)
            && variants.iter().all(|o| o.track != v.track || reverse(&o.title) || o.length() <= v.length())
    };
    let route = |v: &rerbr_acr_stages::listing::Variant| Route {
        id: v.id.clone(),
        folder: rerbr_acr_stages::import::default_name(v),
        title: v.title.clone(),
        place: v.location.clone(),
        name: v.title.clone(),
        length: Some(v.length() * 1000.),
        long: long(v),
    };
    // A circuit has no course to convert yet.
    variants.iter().filter(|v| !v.circuit).map(route).collect()
}

/// Where the player's install is: the game's folder and, where the game takes any, one more folder of stage mods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub game: Game,
    pub folder: PathBuf,
    pub mods: Option<PathBuf>,
}

/// What renders a stage's picture after its conversion: the viewer, the game's `Maps` folder and the environment the
/// viewer drives with.
pub struct Previews {
    pub viewer: PathBuf,
    pub maps: PathBuf,
    pub env: Vec<(&'static str, PathBuf)>,
}

/// Converts `picks` of the install at `from` into the player's `home`, in order, and says what happened to each. A
/// stage that came without a picture gets one made after it when `previews` is given; failing to make it does not fail
/// the stage.
pub fn add(
    home: &Path,
    from: &Place,
    picks: &[Route],
    previews: Option<&Previews>,
    report: Report<'_>,
    cancel: &AtomicBool,
) -> Vec<Outcome> {
    let tracks = home.join(rbr_btb::player::TRACKS);
    let install = match from.game.open(&from.folder, from.mods.as_deref()) {
        Ok(install) => install,
        Err(e) => return vec![Outcome::warning(&e)],
    };
    let mut outcomes = Vec::new();
    for (n, pick) in picks.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            let left = picks.len() - n;
            outcomes.push(Outcome::warning(&format!("Cancelled: {left} {} not added", plural(left))));
            break;
        }
        let subject = format!("{} of {}: {}", n + 1, picks.len(), pick.title);
        let step = match from.game {
            Game::DirtRally => "Adding DiRT Rally stage",
            Game::AssettoCorsaRally => "Adding Assetto Corsa Rally stage",
        };
        report(&Progress { step, subject, ..Progress::default() });
        let one = add_one((from.game, &install), &tracks, pick, previews, report, cancel);
        outcomes.push(one.refreshing(Refresh::Stages));
    }
    outcomes
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        "stage"
    } else {
        "stages"
    }
}

fn add_one(
    (game, install): (Game, &Install),
    tracks: &Path,
    pick: &Route,
    previews: Option<&Previews>,
    report: Report<'_>,
    cancel: &AtomicBool,
) -> Outcome {
    let kind = game.stage();
    if tracks.join(&pick.folder).exists() {
        return Outcome::failed(&pick.title, kind, "already added");
    }
    if let Err(e) = std::fs::create_dir_all(tracks) {
        return Outcome::failed(&pick.title, kind, format!("{}: {e}", tracks.display()));
    }
    if let Err(e) = convert(install, pick, tracks, cancel) {
        return Outcome::failed(&pick.title, kind, format!("can't be converted: {e}"));
    }
    let folder = tracks.join(&pick.folder);
    let made = cancel.load(Ordering::Relaxed) || folder.join(rbr_btb_writer::preview::FILE).is_file();
    let picture = previews.filter(|_| !made).map(|previews| {
        report(&Progress { step: "Making the picture of", subject: pick.title.clone(), ..Progress::default() });
        picture(game, &folder, previews)
    });
    let note = match picture {
        Some(Err(e)) => {
            eprintln!("launcher: no picture for {}: {e}", pick.folder);
            " (its picture couldn't be made)"
        }
        _ => "",
    };
    let text = format!("Added {} ({kind}): it's in Stages{note}", pick.title);
    Outcome::said(&pick.title, kind, text, Goto::Stage(pick.folder.clone()))
}

/// Converts the route into `tracks`, stopping when `cancel` is set: the conversion runs on a thread of its own while
/// this one watches the flag.
fn convert(install: &Install, pick: &Route, tracks: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let stop = Arc::new(AtomicBool::new(false));
    let control = Control::new(|_| {}, stop.clone());
    std::thread::scope(|scope| {
        let work = scope.spawn(|| install.import(pick, tracks, control));
        while !work.is_finished() {
            if cancel.load(Ordering::Relaxed) {
                stop.store(true, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        work.join().unwrap_or_else(|_| Err("it stopped unexpectedly".into()))
    })
}

/// The stage's preview picture, rendered by the viewer in a scratch folder that is removed after.
fn picture(game: Game, folder: &Path, previews: &Previews) -> Result<(), String> {
    let scratch = Temp::create(&std::env::temp_dir(), "rerbr-stage-picture")?;
    let Previews { viewer, maps, env } = previews;
    rbr_btb_writer::preview::render(folder, game.is_reverse(folder), viewer, maps, &scratch.0.join("render"), env)
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;

    fn pick(id: &str, folder: &str, title: &str) -> Route {
        let (place, name) = (String::new(), title.into());
        Route { id: id.into(), folder: folder.into(), title: title.into(), place, name, length: None, long: false }
    }

    fn dirt(folder: &Path) -> Place {
        Place { game: Game::DirtRally, folder: folder.to_owned(), mods: None }
    }

    fn lines(done: &[Outcome]) -> Vec<String> {
        done.iter().map(|o| format!("{} {}", if o.ok() { "ok" } else { "no" }, o.line())).collect()
    }

    /// An install of two empty routes: enough to list, not to convert.
    fn hollow_install(dir: &Path) -> PathBuf {
        let data = dir.join("game");
        for route in ["greece/ghymno_rally_01/route_0", "greece/ghymno_rally_01/route_1"] {
            fs::create_dir_all(data.join("tracks/locations").join(route)).unwrap();
        }
        data
    }

    #[test]
    fn a_folder_without_stages_is_one_warning_and_a_failed_stage_leaves_nothing() {
        let dir = crate::test_dir("content-games-fails");
        let home = dir.join("home");
        let off = |_: &Progress| {};
        let done = add(&home, &dirt(&dir), &[pick("a/b/route_0", "DR_a", "A")], None, &off, &AtomicBool::new(false));
        assert_eq!(done.len(), 1);
        assert!(!done[0].ok() && done[0].line().contains("no DiRT Rally or DiRT Rally 2.0 data"), "{}", done[0].line());
        let data = hollow_install(&dir);
        let missing = pick("greece/nowhere_rally_01/route_0", "DR_greece_nowhere_rally_01_route_0", "Nowhere");
        let empty = pick("greece/ghymno_rally_01/route_0", "DR_greece_ghymno_rally_01_route_0", "Ghymno");
        let done = add(&home, &dirt(&data), &[missing, empty], None, &off, &AtomicBool::new(false));
        let got = lines(&done);
        assert!(got[0].starts_with("no Couldn't add Nowhere: can't be converted: "), "{got:?}");
        assert!(got[1].starts_with("no Couldn't add Ghymno: can't be converted: "), "{got:?}");
        assert!(done.iter().all(|o| o.refresh == Refresh::Stages));
        assert!(fs::read_dir(home.join("tracks")).unwrap().next().is_none(), "no folder, no staging left");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stage_already_there_is_not_converted_again_and_progress_names_each_stage() {
        let dir = crate::test_dir("content-games-again");
        let (home, data) = (dir.join("home"), hollow_install(&dir));
        fs::create_dir_all(home.join("tracks/DR_one")).unwrap();
        let seen = Mutex::new(Vec::new());
        let on = |p: &Progress| seen.lock().unwrap().push(p.line());
        let picks = [pick("greece/ghymno_rally_01/route_0", "DR_one", "One"), pick("x/y/route_0", "DR_two", "Two")];
        let done = add(&home, &dirt(&data), &picks, None, &on, &AtomicBool::new(false));
        assert_eq!(lines(&done)[0], "no Couldn't add One: already added");
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen, ["Adding DiRT Rally stage 1 of 2: One…", "Adding DiRT Rally stage 2 of 2: Two…"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_cancel_stops_before_the_next_stage_and_says_how_many_were_left() {
        let dir = crate::test_dir("content-games-cancel");
        let (home, data) = (dir.join("home"), hollow_install(&dir));
        let picks = [pick("a/b/route_0", "DR_a", "A"), pick("a/b/route_1", "DR_b", "B")];
        let done = add(&home, &dirt(&data), &picks, None, &|_| {}, &AtomicBool::new(true));
        assert_eq!(lines(&done), ["no Cancelled: 2 stages not added"]);
        assert!(!home.join("tracks").exists() || fs::read_dir(home.join("tracks")).unwrap().next().is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The route `id` of the install at `from` converts into a temp home, lists as an import of `import`, and the same
    /// route again is "already added". With `RBR_VIEWER` (a `viewer` program) and `RBR_DATA` too, its picture is made as
    /// the launcher makes it.
    fn adds_and_lists(from: &Place, id: &str, import: crate::btb::Import) {
        let dir = crate::test_dir(&format!("content-games-real-{}", from.game as usize));
        let home = dir.join("home");
        let routes = from.game.open(&from.folder, from.mods.as_deref()).unwrap().routes().unwrap();
        let route = routes.iter().find(|r| r.id == id).expect("the route is listed");
        let previews = std::env::var_os("RBR_VIEWER").map(|viewer| Previews {
            viewer: viewer.into(),
            maps: Path::new(&std::env::var_os("RBR_DATA").expect("RBR_VIEWER needs RBR_DATA")).join("Maps"),
            env: ["RBR_DATA", "RBR_PATCH", "RBR_RSF", "RBR_NGP_DLL"]
                .into_iter()
                .filter_map(|key| std::env::var_os(key).map(|value| (key, PathBuf::from(value))))
                .collect(),
        });
        let picks = [route.clone()];
        let done = add(&home, from, &picks, previews.as_ref(), &|_| {}, &AtomicBool::new(false));
        let (stage, tracks) = (from.game.stage(), home.join("tracks"));
        assert_eq!(done[0].line(), format!("Added {} ({stage}): it's in Stages", route.title));
        assert_eq!(tracks.join(&route.folder).join(rbr_btb_writer::preview::FILE).is_file(), previews.is_some());
        assert_eq!(done[0].goto, Some(Goto::Stage(route.folder.clone())));
        let maps = crate::btb::folder_maps(&tracks, |_| false);
        assert_eq!(maps.iter().map(|m| m.btb().unwrap().import).collect::<Vec<_>>(), [Some(import)]);
        let again = add(&home, from, &picks, None, &|_| {}, &AtomicBool::new(false));
        assert_eq!(again[0].result, Err("already added".into()), "{again:?}");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Over the installs (`RBR_DIRT_RALLY`, `RBR_ACR`: the games' folders; each skipped when unset).
    #[test]
    fn a_real_route_adds_and_lists() {
        use crate::btb::Import;
        let installs = [
            ("RBR_DIRT_RALLY", Game::DirtRally, "greece/ghymno_rally_01/route_2", Import::DirtRally),
            ("RBR_ACR", Game::AssettoCorsaRally, "WelesS4HafrenSouthFullForward", Import::AssettoCorsaRally),
        ];
        for (key, game, id, import) in installs {
            match std::env::var_os(key) {
                Some(folder) => adds_and_lists(&Place { game, folder: folder.into(), mods: None }, id, import),
                None => eprintln!("skipping: {key} not set"),
            }
        }
    }

    #[test]
    fn dirt_rallys_routes_are_listed_under_their_places() {
        let names = ["uk", "greece", "new_zealand", "south_america"].map(place);
        assert_eq!(names, ["UK", "Greece", "New Zealand", "Argentina"]);
        let dir = crate::test_dir("content-games-routes");
        let routes = Game::DirtRally.open(&hollow_install(&dir), None).unwrap().routes().unwrap();
        let got: Vec<_> = routes.iter().map(|r| (r.place.as_str(), r.name.as_str(), r.long)).collect();
        assert_eq!(got, [("Greece", "Ghymno 1, long forward", true), ("Greece", "Ghymno 1, long reverse", false)]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A mod's own names decide which of its routes is the long one: Goesselsberg's `_reverse` is its forward stage.
    #[test]
    fn the_long_route_is_the_longest_that_is_not_called_a_reverse() {
        let variant = |track: &str, title: &str, km: f64| rerbr_acr_stages::listing::Variant {
            id: title.replace(' ', ""),
            title: title.into(),
            track: track.into(),
            location: "Austria".into(),
            country: String::new(),
            level: String::new(),
            layers: Vec::new(),
            sectors: vec![km],
            place: None,
            circuit: false,
            list: PathBuf::new(),
            picture: None,
            kit: None,
        };
        let all = [
            variant("a", "Hill Half 1", 7.),
            variant("a", "Hill Reverse", 15.3),
            variant("a", "Hill", 15.1),
            variant("b", "Dale", 5.),
        ];
        let long: Vec<String> = acr_routes(&all).into_iter().filter(|r| r.long).map(|r| r.title).collect();
        assert_eq!(long, ["Hill", "Dale"]);
    }
}

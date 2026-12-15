//! The player's folder and its [`TRACKS`] folder: BTB stages dropped there, by hand or by a converter
//! (`rbr-ac-tracks`), are listed by the launcher beside the RSF install's. The player's folder (the launcher's files:
//! settings, saves, records) is the platform's user data folder (macOS `~/Library/Application Support/ReRBR`, Windows
//! `%APPDATA%\ReRBR`, Linux `$XDG_DATA_HOME/rerbr`, default `~/.local/share/rerbr`), or the folder its [`LOCATION`]
//! file names once the player moved it (issue #11), or `$RERBR_HOME`; the launcher and the converters take it from here.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The folder of the player's own stages in the player's folder, one folder per stage: a BTB stage's `tracks/<name>/`,
/// or a classic stage the launcher added, `tracks/<number>-<name>/` in the shape of a RallySimFans stage folder.
pub const TRACKS: &str = "tracks";
/// The folder of the player's own spec cars in the player's folder, one folder per car (`vehicles/<id>/`:
/// `car.json`, its model and its bank; the launcher lists each folder, `rbr-ac-cars` writes its imports there).
pub const VEHICLES: &str = "vehicles";
/// The no-install game folder (phase 7): a dedicated, otherwise-empty folder inside the player folder
/// (`<player folder>/game`), so the game's `Cars/` etc. can never collide with the player's own `cars/`,
/// `tracks/` and other content. `Data::new(<player folder>/game, None)` with no install set.
pub const GAME: &str = "game";

/// The file in the platform's folder naming the folder the player moved their files to: one line, an absolute path.
/// It stays behind when the files move, so that every program finds them.
pub const LOCATION: &str = "location.txt";

/// The player's folder: `$RERBR_HOME`, else the folder the platform's folder's [`LOCATION`] names, else the platform's
/// folder; `None` without `HOME` (or `APPDATA` on Windows).
pub fn player_folder() -> Option<PathBuf> {
    let (env, os) = (|key: &str| std::env::var_os(key), std::env::consts::OS);
    if let Some(dir) = rerbr_home(env) {
        return Some(dir);
    }
    let default = folder(env, os)?;
    Some(moved(&default).unwrap_or(default))
}

/// The platform's user data folder, where [`LOCATION`] is; `None` while `$RERBR_HOME` decides the folder.
pub fn default_folder() -> Option<PathBuf> {
    let env = |key: &str| std::env::var_os(key);
    rerbr_home(env).is_none().then(|| folder(env, std::env::consts::OS)).flatten()
}

/// The folder the platform's folder `default`'s [`LOCATION`] names; none without the file.
pub fn moved(default: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(default.join(LOCATION)).ok()?;
    Some(PathBuf::from(text.trim())).filter(|p| p.is_absolute())
}

/// Points the platform's folder `default` at `to`: writes its [`LOCATION`], or removes it when `to` is `default`.
pub fn point(default: &Path, to: &Path) -> std::io::Result<()> {
    let file = default.join(LOCATION);
    if to == default {
        return std::fs::remove_file(&file).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) });
    }
    std::fs::create_dir_all(default)?;
    let temp = default.join(format!("{LOCATION}.tmp"));
    std::fs::write(&temp, format!("{}\n", to.display()))?;
    std::fs::rename(temp, file)
}

fn rerbr_home(env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    env("RERBR_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The player's stages, `<player folder>/tracks`.
pub fn tracks() -> Option<PathBuf> {
    player_folder().map(|p| p.join(TRACKS))
}

/// The player's spec cars, `<player folder>/vehicles`.
pub fn vehicles() -> Option<PathBuf> {
    player_folder().map(|p| p.join(VEHICLES))
}

/// The platform's folder on `os` (`std::env::consts::OS`).
fn folder(env: impl Fn(&str) -> Option<OsString>, os: &str) -> Option<PathBuf> {
    let var = |key| env(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    if os == "windows" {
        return var("APPDATA").map(|d| d.join("ReRBR"));
    }
    let home = var("HOME");
    if os == "macos" {
        return home.map(|h| h.join("Library/Application Support/ReRBR"));
    }
    // The XDG spec ignores a relative XDG_DATA_HOME.
    let data = var("XDG_DATA_HOME").filter(|d| d.is_absolute()).or_else(|| home.map(|h| h.join(".local/share")));
    data.map(|d| d.join("rerbr"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn env<'a>(vars: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |key| vars.iter().find(|(k, _)| *k == key).map(|(_, v)| OsString::from(v))
    }

    #[test]
    fn the_folder_is_the_platforms() {
        let home = [("HOME", "/h")];
        assert_eq!(folder(env(&home), "macos"), Some(PathBuf::from("/h/Library/Application Support/ReRBR")));
        assert_eq!(folder(env(&home), "linux"), Some(PathBuf::from("/h/.local/share/rerbr")));
        // Absolute on the host the test runs on.
        let x = if cfg!(windows) { r"C:\x" } else { "/x" };
        let xdg = [("HOME", "/h"), ("XDG_DATA_HOME", x)];
        assert_eq!(folder(env(&xdg), "linux"), Some(Path::new(x).join("rerbr")));
        let relative = [("HOME", "/h"), ("XDG_DATA_HOME", "x")];
        assert_eq!(folder(env(&relative), "linux"), Some(PathBuf::from("/h/.local/share/rerbr")));
        let set = [("HOME", "/h"), ("RERBR_HOME", "/r")];
        assert_eq!(rerbr_home(env(&set)), Some(PathBuf::from("/r")));
        assert_eq!(rerbr_home(env(&[("RERBR_HOME", "")])), None);
        assert_eq!(folder(env(&[]), "linux"), None);
        let windows = [("HOME", "/h"), ("APPDATA", r"C:\Users\p\AppData\Roaming")];
        assert_eq!(folder(env(&windows), "windows"), Some(Path::new(r"C:\Users\p\AppData\Roaming").join("ReRBR")));
        assert_eq!(folder(env(&home), "windows"), None);
    }

    /// Pointing writes the location the folder is read back from; pointing back at the platform's folder removes it.
    #[test]
    fn the_location_file_moves_the_folder() {
        let default = std::env::temp_dir().join(format!("rbr-btb-location-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&default);
        assert_eq!(moved(&default), None);
        let to = std::env::temp_dir().join("elsewhere").join("ReRBR");
        point(&default, &to).unwrap();
        assert_eq!(moved(&default), Some(to));
        point(&default, &default).unwrap();
        assert_eq!(moved(&default), None);
        point(&default, &default).unwrap();
        std::fs::write(default.join(LOCATION), "relative\n").unwrap();
        assert_eq!(moved(&default), None);
        std::fs::remove_dir_all(&default).unwrap();
    }
}

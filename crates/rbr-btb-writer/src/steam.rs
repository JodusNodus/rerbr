//! Where Steam keeps a game: its libraries, from `libraryfolders.vdf` under the usual Steam roots.
use std::path::PathBuf;

/// The folder `name` of every library that has it.
pub fn games(name: &str) -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    [home.join(".local/share/Steam"), home.join(".steam/steam")]
        .into_iter()
        .flat_map(|root| {
            let vdf = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
            library_paths(&vdf).into_iter().chain([root])
        })
        .map(|library| library.join("steamapps/common").join(name))
        .filter(|game| game.is_dir())
        .collect()
}

/// The `"path"` values of `libraryfolders.vdf`.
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
}

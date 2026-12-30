//! Tells SimHub about ReRBR (Windows): its definition of our packet (`rbr-standalone --simhub`) in the player's folder,
//! and the link to it in SimHub's registrations. Written again at each drive, as SimHub's manual asks, so a moved folder
//! or a new version's definition is followed.

use std::path::Path;

use rbr_lang::t;

const DEFINITION: &str = include_str!("../../../data/simhub/ReRBR.simdef");
/// The definition's `UniqueId`, which the link's name must be.
const ID: &str = "09b81c87-e0d5-48cb-99eb-0fe935513677";

/// Registers the definition with this PC's SimHub, from the player's folder `here`. Windows only: elsewhere there is no
/// SimHub to tell.
pub fn register(here: &Path) -> Result<(), String> {
    match std::env::var_os("LOCALAPPDATA").filter(|_| cfg!(windows)) {
        Some(local) => write(here, Path::new(&local)).map_err(|e| t!("controls.simhub_failed", error = e)),
        None => Ok(()),
    }
}

fn write(here: &Path, local: &Path) -> std::io::Result<()> {
    let folder = here.join("simhub");
    std::fs::create_dir_all(&folder)?;
    let definition = std::path::absolute(folder.join("ReRBR.simdef"))?;
    std::fs::write(&definition, DEFINITION)?;
    // `.simlink`, as SimHub's generated sender writes it (its manual also says `.shlink`).
    let links = local.join("SimHub").join("ExternalSims").join("Registrations");
    std::fs::create_dir_all(&links)?;
    std::fs::write(links.join(format!("{ID}.simlink")), definition.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_is_named_by_the_definition_s_id_and_holds_its_path() {
        let root = std::env::temp_dir().join(format!("rerbr-simhub-{}", std::process::id()));
        let (here, local) = (root.join("player é"), root.join("local"));
        // Twice: a later drive writes over the first.
        for _ in 0..2 {
            write(&here, &local).unwrap();
        }
        let links = local.join("SimHub/ExternalSims/Registrations");
        let path = std::fs::read_to_string(links.join(format!("{ID}.simlink"))).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(Path::new(&path).is_absolute() && Path::new(&path).starts_with(&here), "{path}");
        assert!(text.contains(&format!("\"UniqueId\": \"{ID}\"")));
        std::fs::remove_dir_all(&root).unwrap();
    }
}

//! The map's backdrop: what lies under the vector layers. `Stage` is today's render from above (as before),
//! `Ortho` the SPW 2023 orthophoto's cached tiles, `Lidar` the baked LiDAR tiles (`rbr_track_maker::lidar_map`),
//! `None` a plain ground. `Ortho` and `Lidar` come from the stage's project folder, never fetched: `--map-data DIR`
//! names it, else the installed stage's `tm-build.json` `source` (the route path, whose parent's parent is the
//! project) does. With neither only `Stage` and `None` are offered.

use std::path::{Path, PathBuf};

/// The map's backdrop, cycled with B in map mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    Stage,
    Ortho,
    Lidar,
    None,
}

impl Backdrop {
    /// Parses the serve `map` command's `backdrop` (default [`Backdrop::Stage`).
    pub fn parse(name: &str) -> Option<Backdrop> {
        match name {
            "stage" => Some(Backdrop::Stage),
            "ortho" => Some(Backdrop::Ortho),
            "lidar" => Some(Backdrop::Lidar),
            "none" => Some(Backdrop::None),
            _ => Option::None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Backdrop::Stage => "stage",
            Backdrop::Ortho => "ortho",
            Backdrop::Lidar => "lidar",
            Backdrop::None => "none",
        }
    }

    /// The corner credit the licence asks for (the canvas uppercases it; `©` becomes `(C)` there).
    pub fn credit(self) -> &'static str {
        match self {
            Backdrop::Stage | Backdrop::None => "",
            Backdrop::Ortho => "Orthophotos SPW 2023 (CC BY 4.0)",
            Backdrop::Lidar => "LiDAR SPW 2021-2022 (CC BY 4.0)",
        }
    }

    /// The overlay's credit, shown whenever the OSM layer is on.
    pub const OSM_CREDIT: &'static str = "© OpenStreetMap contributors";
}

/// The stage's project folder: its `cache/` holds the ortho's and the LiDAR tiles and the OSM answers.
#[derive(Clone, Debug)]
pub struct MapData {
    pub dir: PathBuf,
}

impl MapData {
    /// Whether the imagery cache `what` (`ortho`, `lidar-map`, `osm`) holds any tiles.
    pub fn has(&self, what: &str) -> bool {
        let root = self.dir.join("cache").join(what);
        match std::fs::read_dir(&root) {
            Ok(dirs) => dirs.filter_map(|d| d.ok()).any(|d| {
                d.path().is_dir() && std::fs::read_dir(d.path()).map(|mut f| f.next().is_some()).unwrap_or(false)
            }),
            Err(_) => false,
        }
    }

    pub fn root(&self, what: &str) -> PathBuf {
        self.dir.join("cache").join(what)
    }
}

/// Finds the project folder: `--map-data DIR` when it is one, else the installed stage's `tm-build.json` `source`
/// (the route path, e.g. `<project>/sources/route.geojson ...`: the parent's parent). `None` with neither.
pub fn resolve(explicit: Option<&Path>, stage_folder: &Path) -> Option<MapData> {
    if let Some(dir) = explicit.filter(|d| d.is_dir()) {
        return Some(MapData { dir: dir.to_owned() });
    }
    let text = std::fs::read_to_string(stage_folder.join("tm-build.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let source = json.get("source")?.as_str()?;
    let route = source.split(" km ").next()?;
    let project = Path::new(route).parent()?.parent()?;
    project.is_dir().then(|| MapData { dir: project.to_owned() })
}

/// The backdrops offered with this map data (always at least the stage's render and the plain ground).
pub fn available(data: Option<&MapData>) -> Vec<Backdrop> {
    let mut out = vec![Backdrop::Stage];
    if let Some(data) = data {
        if data.has("ortho") {
            out.push(Backdrop::Ortho);
        }
        if data.has("lidar-map") {
            out.push(Backdrop::Lidar);
        }
    }
    out.push(Backdrop::None);
    out
}

/// The next offered backdrop after `current` (B cycles them in order); an unknown one restarts the cycle.
pub fn next(current: Backdrop, data: Option<&MapData>) -> Backdrop {
    let offered = available(data);
    match offered.iter().position(|&b| b == current) {
        Some(i) => offered[(i + 1) % offered.len()],
        Option::None => offered[0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse_and_credit_the_licences() {
        assert_eq!(Backdrop::parse("ortho"), Some(Backdrop::Ortho));
        assert_eq!(Backdrop::parse("lidar"), Some(Backdrop::Lidar));
        assert!(Backdrop::parse("satellite").is_none());
        assert_eq!(Backdrop::Ortho.name(), "ortho");
        assert!(Backdrop::Ortho.credit().contains("SPW 2023"));
        assert_eq!(Backdrop::Stage.credit(), "");
        assert!(Backdrop::OSM_CREDIT.contains("OpenStreetMap"));
    }

    #[test]
    fn cycling_offers_what_the_cache_holds() {
        assert_eq!(available(Option::None), [Backdrop::Stage, Backdrop::None]);
        assert_eq!(next(Backdrop::Stage, Option::None), Backdrop::None);
        assert_eq!(next(Backdrop::None, Option::None), Backdrop::Stage);
        // An unknown current backdrop restarts the cycle.
        assert_eq!(next(Backdrop::Ortho, Option::None), Backdrop::Stage);
    }

    #[test]
    fn an_explicit_folder_wins_and_tm_build_json_names_the_project() {
        let dir = std::env::temp_dir().join(format!("rbr-mapdata-{}", std::process::id()));
        let stage = dir.join("installed");
        let project = dir.join("project");
        let ortho = stage.join("cache").join("ortho").join("0.5");
        std::fs::create_dir_all(&ortho).unwrap();
        std::fs::write(ortho.join("0_0_128.png"), b"tile").unwrap();
        let lidar = project.join("cache").join("lidar-map").join("1");
        std::fs::create_dir_all(&lidar).unwrap();
        std::fs::write(lidar.join("0_0_128.png"), b"tile").unwrap();
        // The stage folder's own cache counts only through the explicit folder.
        assert!(resolve(Some(&stage), &stage).unwrap().has("ortho"));
        // `source` names the route: its parent's parent is the project.
        std::fs::write(
            stage.join("tm-build.json"),
            serde_json::json!({"origin": [1.0, 2.0],
                "source": format!("{}/sources/route.geojson km 0.06-13.55; terrain x", project.display())})
            .to_string(),
        )
        .unwrap();
        let data = resolve(Option::None, &stage).unwrap();
        assert_eq!(data.dir, project);
        assert!(data.has("lidar-map") && !data.has("ortho"));
        assert_eq!(available(Some(&data)), [Backdrop::Stage, Backdrop::Lidar, Backdrop::None]);
        // Without either there is no map data.
        let _ = std::fs::remove_dir_all(&dir);
        assert!(resolve(Option::None, std::path::Path::new("/nothing-there")).is_none());
    }
}

//! OpenStreetMap building footprints (ODbL) through the Overpass API: asked for in 1 km squares of the stage frame
//! along the route, the answers kept as JSON under `<cache>/osm/` and never asked for again.
use crate::geo;
use std::collections::HashSet;
use std::path::Path;

/// The credit line the licence asks for.
pub const CREDIT: &str = "Buildings, walls and fences: © OpenStreetMap contributors (ODbL)";

/// Overpass servers, tried in turn: the main one times out or answers 502 for hours at a time, and on 3 Dec the kumi
/// mirror answered every query with a runtime error page while mail.ru's served the data. `RBR_OVERPASS` (a URL) goes
/// first when set.
const OVERPASS: [&str; 3] = [
    "https://overpass-api.de/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
];
/// Side of a request's square, metres.
const TILE: f64 = 1000.;

/// A building outline in the stage frame, counter-clockwise, the closing point not repeated.
#[derive(Clone, Debug)]
pub struct Footprint {
    pub id: i64,
    pub ring: Vec<[f64; 2]>,
    /// `building:levels` and `height` (metres), `roof:shape`, as tagged.
    pub levels: Option<f64>,
    pub height: Option<f64>,
    pub roof_shape: Option<String>,
    /// The `building` tag's value (`yes`, `house`, `shed`...).
    pub class: Option<String>,
    /// Made from the point cloud, not from OSM.
    pub from_lidar: bool,
}

pub fn area(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    (0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f64>() / 2.
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The server that last answered (an index into the list `download` tries): the next query starts there.
#[cfg(feature = "fetch")]
static ANSWERED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A query's answer, from the server that last answered first, then each other in turn, twice round with a growing
/// pause: the servers fail for minutes at a time (502, 504, error pages) and one mirror's intermittent 504s ended
/// a 20-minute build on its sixth try.
#[cfg(feature = "fetch")]
fn download(query: &str) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    let own = std::env::var("RBR_OVERPASS").ok();
    let servers: Vec<&str> = own.as_deref().into_iter().chain(OVERPASS).collect();
    let first = ANSWERED.load(Ordering::Relaxed) % servers.len();
    let mut failures = Vec::new();
    for attempt in 0..3 * servers.len() {
        let at = (first + attempt) % servers.len();
        let server = servers[at];
        let url = format!("{server}?data={}", encode(query));
        let result = ureq::get(&url).header("User-Agent", "rerbr-track-maker").call();
        let failure = match result {
            Ok(mut r) => match r.body_mut().read_to_string() {
                Ok(text) if text.trim_start().starts_with('{') => {
                    ANSWERED.store(at, Ordering::Relaxed);
                    return Ok(text);
                }
                Ok(text) => text.chars().filter(|c| !c.is_control()).take(120).collect::<String>(),
                Err(e) => format!("body: {e}"),
            },
            Err(e) => e.to_string(),
        };
        failures.push(format!("{server}: {failure}"));
        std::thread::sleep(std::time::Duration::from_secs(3 + 4 * (attempt / servers.len()) as u64));
    }
    Err(format!("overpass: no server answered: {}", failures.join("; ")))
}

#[cfg(not(feature = "fetch"))]
fn download(_query: &str) -> Result<String, String> {
    Err("fetching is not built in (feature `fetch`)".into())
}

/// The answers of the 1 km squares within `reach` metres of `line`, from `<cache>/osm/<prefix>_<E>_<N>.json` or else
/// Overpass (`query` of the square's box widened by `reach`).
fn squares(
    cache: &Path,
    line: &[[f64; 2]],
    reach: f64,
    prefix: &str,
    query: impl Fn(f64, f64, f64, f64) -> String,
) -> Result<Vec<String>, String> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in line {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let mut out = Vec::new();
    let mut e = (lo[0] / TILE).floor() * TILE;
    while e <= hi[0] {
        let mut n = (lo[1] / TILE).floor() * TILE;
        while n <= hi[1] {
            let near = line
                .iter()
                .any(|p| p[0] > e - reach && p[0] < e + TILE + reach && p[1] > n - reach && p[1] < n + TILE + reach);
            if near {
                let path = cache.join("osm").join(format!("{prefix}_{e}_{n}.json"));
                out.push(match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(_) => {
                        let text = download(&query(e - reach, n - reach, e + TILE + reach, n + TILE + reach))?;
                        std::fs::create_dir_all(path.parent().ok_or("no parent")?).map_err(|x| x.to_string())?;
                        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
                        std::fs::write(&tmp, &text).map_err(|x| format!("write {}: {x}", tmp.display()))?;
                        std::fs::rename(&tmp, &path).map_err(|x| format!("cache {}: {x}", path.display()))?;
                        text
                    }
                });
            }
            n += TILE;
        }
        e += TILE;
    }
    Ok(out)
}

/// The buildings of the squares within `reach` metres of `line`, from the cache or else Overpass. Returns them and the
/// number of multipolygon relations skipped (more than one outer ring).
pub fn fetch(cache: &Path, line: &[[f64; 2]], reach: f64) -> Result<(Vec<Footprint>, usize), String> {
    let (mut seen, mut out, mut skipped) = (HashSet::new(), Vec::new(), 0);
    for text in squares(cache, line, reach, "buildings", query)? {
        let (found, s) = parse(&text, &mut seen)?;
        out.extend(found);
        skipped += s;
    }
    Ok((out, skipped))
}

/// What a barrier way is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    Wall,
    RetainingWall,
    CityWall,
    Fence,
    Hedge,
    GuardRail,
}

/// A barrier way in the stage frame, as mapped (open or closed), with its tagged height in metres.
#[derive(Clone, Debug)]
pub struct Way {
    pub id: i64,
    pub kind: Barrier,
    pub line: Vec<[f64; 2]>,
    pub height: Option<f64>,
    /// Half the thickness of a wall, metres, where it is not the default.
    pub half: Option<f64>,
}

/// How far (m) beyond the route the barrier squares reach.
pub const BARRIER_REACH: f64 = 120.;

/// The barrier ways within [`BARRIER_REACH`] of `line` (one file per square, `barriers_<E>_<N>.json`).
pub fn fetch_barriers(cache: &Path, line: &[[f64; 2]]) -> Result<Vec<Way>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for text in squares(cache, line, BARRIER_REACH, "barriers", barrier_query)? {
        out.extend(parse_barriers(&text, &mut seen)?);
    }
    Ok(out)
}

/// A roadside object mapped as an OSM node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Furniture {
    /// `traffic_sign=city_limit`: the village name board.
    CityLimit,
    GiveWay,
    Stop,
    Bench,
    WasteBasket,
    PostBox,
    Bollard,
}

#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub id: i64,
    pub kind: Furniture,
    pub e: f64,
    pub n: f64,
}

/// How far (m) beyond the route the node squares reach.
pub const NODE_REACH: f64 = 40.;

/// The roadside nodes within [`NODE_REACH`] of `line` (one file per square, `furniture_<E>_<N>.json`).
pub fn fetch_furniture(cache: &Path, line: &[[f64; 2]]) -> Result<Vec<Node>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for text in squares(cache, line, NODE_REACH, "furniture", furniture_query)? {
        out.extend(parse_furniture(&text, &mut seen)?);
    }
    Ok(out)
}

fn furniture_query(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let bbox = bbox_of(e0, n0, e1, n1);
    format!(
        "[out:json][timeout:120];node[~\"^(highway|traffic_sign|amenity|barrier)$\"~\"^(stop|give_way|city_limit|bench|waste_basket|post_box|bollard)$\"]({bbox});out body;"
    )
}

pub fn parse_furniture(text: &str, seen: &mut HashSet<i64>) -> Result<Vec<Node>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("overpass json: {e}"))?;
    let mut out = Vec::new();
    for el in json["elements"].as_array().ok_or("overpass: no elements")? {
        let id = el["id"].as_i64().unwrap_or(0);
        let tag = |k: &str| el["tags"][k].as_str();
        let kind = match (tag("highway"), tag("traffic_sign"), tag("amenity"), tag("barrier")) {
            (Some("stop"), ..) => Furniture::Stop,
            (Some("give_way"), ..) => Furniture::GiveWay,
            (_, Some("city_limit"), ..) => Furniture::CityLimit,
            (_, _, Some("bench"), _) => Furniture::Bench,
            (_, _, Some("waste_basket"), _) => Furniture::WasteBasket,
            (_, _, Some("post_box"), _) => Furniture::PostBox,
            (.., Some("bollard")) => Furniture::Bollard,
            _ => continue,
        };
        let (Some(lon), Some(lat)) = (el["lon"].as_f64(), el["lat"].as_f64()) else { continue };
        if el["type"] == "node" && seen.insert(id) {
            let [e, n] = geo::to_lambert(lon, lat);
            out.push(Node { id, kind, e, n });
        }
    }
    Ok(out)
}

/// A mapped power line (`power=line|minor_line`) in the stage frame: the medium-voltage lines whose poles the
/// stage draws, and the high-voltage lines the pylons carry.
#[derive(Clone, Debug)]
pub struct PowerLine {
    pub id: i64,
    pub line: Vec<[f64; 2]>,
}

/// A mapped power pole or tower (`power=pole|tower`) in the stage frame.
#[derive(Clone, Debug)]
pub struct PowerPole {
    pub id: i64,
    pub tower: bool,
    pub e: f64,
    pub n: f64,
}

/// The power lines and poles within `reach` metres of `line` (one file per square, `power_<E>_<N>.json`).
pub fn fetch_power(cache: &Path, line: &[[f64; 2]], reach: f64) -> Result<(Vec<PowerLine>, Vec<PowerPole>), String> {
    let (mut seen_ways, mut seen_nodes) = (HashSet::new(), HashSet::new());
    let (mut ways, mut poles) = (Vec::new(), Vec::new());
    for text in squares(cache, line, reach, "power", power_query)? {
        let (w, p) = parse_power(&text, &mut seen_ways, &mut seen_nodes)?;
        ways.extend(w);
        poles.extend(p);
    }
    Ok((ways, poles))
}

fn power_query(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let bbox = bbox_of(e0, n0, e1, n1);
    format!(
        "[out:json][timeout:120];(way[\"power\"~\"^(line|minor_line)$\"]({bbox});node[\"power\"~\"^(pole|tower)$\"]({bbox}););out geom;"
    )
}

pub fn parse_power(
    text: &str,
    seen_ways: &mut HashSet<i64>,
    seen_nodes: &mut HashSet<i64>,
) -> Result<(Vec<PowerLine>, Vec<PowerPole>), String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("overpass json: {e}"))?;
    let (mut ways, mut poles) = (Vec::new(), Vec::new());
    for el in json["elements"].as_array().ok_or("overpass: no elements")? {
        let id = el["id"].as_i64().unwrap_or(0);
        if el["type"] == "way" {
            if !matches!(el["tags"]["power"].as_str(), Some("line" | "minor_line")) || !seen_ways.insert(id) {
                continue;
            }
            let line: Vec<[f64; 2]> = el["geometry"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| Some(geo::to_lambert(p["lon"].as_f64()?, p["lat"].as_f64()?)))
                .collect();
            if line.len() >= 2 {
                ways.push(PowerLine { id, line });
            }
        } else if el["type"] == "node" {
            let tower = match el["tags"]["power"].as_str() {
                Some("pole") => false,
                Some("tower") => true,
                _ => continue,
            };
            if !seen_nodes.insert(id) {
                continue;
            }
            let (Some(lon), Some(lat)) = (el["lon"].as_f64(), el["lat"].as_f64()) else { continue };
            let [e, n] = geo::to_lambert(lon, lat);
            poles.push(PowerPole { id, tower, e, n });
        }
    }
    Ok((ways, poles))
}
#[derive(Clone, Debug)]
pub struct Highway {
    pub id: i64,
    pub line: Vec<[f64; 2]>,
    /// The `highway` tag (`tertiary`, `track`, `service`...).
    pub class: String,
    /// `width` in metres, as tagged.
    pub width: Option<f64>,
    pub surface: Option<String>,
    /// `tracktype` (`grade1` paved to `grade5` grass) as tagged.
    pub tracktype: Option<String>,
    pub bridge: bool,
    pub tunnel: bool,
    pub layer: i32,
    /// `service` (`parking_aisle`, `driveway`...) and `access` (`private`, `no`...) as tagged.
    pub service: Option<String>,
    pub access: Option<String>,
}

/// How far (m) beyond the route the highway squares reach.
pub const HIGHWAY_REACH: f64 = 80.;

/// The highway ways within [`HIGHWAY_REACH`] of `line` (one file per square, `highways_<E>_<N>.json`).
pub fn fetch_highways(cache: &Path, line: &[[f64; 2]]) -> Result<Vec<Highway>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for text in squares(cache, line, HIGHWAY_REACH, "highways", highway_query)? {
        out.extend(parse_highways(&text, &mut seen)?);
    }
    Ok(out)
}

fn highway_query(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let bbox = bbox_of(e0, n0, e1, n1);
    format!("[out:json][timeout:120];way[\"highway\"]({bbox});out geom;")
}

pub fn parse_highways(text: &str, seen: &mut HashSet<i64>) -> Result<Vec<Highway>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("overpass json: {e}"))?;
    let mut out = Vec::new();
    for el in json["elements"].as_array().ok_or("overpass: no elements")? {
        let id = el["id"].as_i64().unwrap_or(0);
        let tags = &el["tags"];
        let Some(class) = tags["highway"].as_str() else { continue };
        if el["type"] != "way" || !seen.insert(id) {
            continue;
        }
        let line: Vec<[f64; 2]> = el["geometry"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some(geo::to_lambert(p["lon"].as_f64()?, p["lat"].as_f64()?)))
            .collect();
        let yes = |k: &str| tags[k].as_str().is_some_and(|v| v != "no");
        if line.len() >= 2 {
            out.push(Highway {
                id,
                line,
                class: class.to_owned(),
                width: tags["width"].as_str().and_then(|v| v.trim_end_matches(" m").trim().parse().ok()),
                surface: tags["surface"].as_str().map(str::to_owned),
                tracktype: tags["tracktype"].as_str().map(str::to_owned),
                bridge: yes("bridge"),
                tunnel: yes("tunnel"),
                layer: tags["layer"].as_str().and_then(|v| v.parse().ok()).unwrap_or(0),
                service: tags["service"].as_str().map(str::to_owned),
                access: tags["access"].as_str().map(str::to_owned),
            });
        }
    }
    Ok(out)
}

/// A yard or unpaved area in the stage frame, counter-clockwise, with the surface id it gives (`yards`).
#[derive(Clone, Debug)]
pub struct Area {
    pub id: i64,
    pub ring: Vec<[f64; 2]>,
    pub surface: u8,
}

/// How far (m) beyond the route the yard squares reach.
pub const YARD_REACH: f64 = 40.;

/// The farmyards and unpaved areas within [`YARD_REACH`] of `line` (one file per square, `yards_<E>_<N>.json`).
pub fn fetch_areas(cache: &Path, line: &[[f64; 2]]) -> Result<Vec<Area>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for text in squares(cache, line, YARD_REACH, "yards", yard_query)? {
        out.extend(parse_areas(&text, &mut seen)?);
    }
    Ok(out)
}

const UNPAVED: &str = "^(gravel|fine_gravel|pebblestone|compacted|dirt|ground|unpaved|earth|mud|sand)$";

fn yard_query(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let bbox = bbox_of(e0, n0, e1, n1);
    format!(
        "[out:json][timeout:120];(way[\"landuse\"=\"farmyard\"]({bbox});relation[\"landuse\"=\"farmyard\"]({bbox});way[\"surface\"~\"{UNPAVED}\"][!\"highway\"][!\"building\"]({bbox}););out geom;"
    )
}

/// The areas of an Overpass answer not seen yet: farmyards (gravel) and closed ways with an unpaved `surface` tag, as
/// a relation only with a single outer ring. Under 20 m² they are dropped.
pub fn parse_areas(text: &str, seen: &mut HashSet<(char, i64)>) -> Result<Vec<Area>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("overpass json: {e}"))?;
    let mut out = Vec::new();
    for el in json["elements"].as_array().ok_or("overpass: no elements")? {
        let (kind, id) =
            (el["type"].as_str().unwrap_or("?").chars().next().unwrap_or('?'), el["id"].as_i64().unwrap_or(0));
        let tags = &el["tags"];
        let surface = tags["surface"]
            .as_str()
            .and_then(crate::yards::tagged)
            .or_else(|| (tags["landuse"] == "farmyard").then_some(crate::yards::GRAVEL));
        let Some(surface) = surface else { continue };
        if !seen.insert((kind, id)) {
            continue;
        }
        let ring = if kind == 'w' {
            ring_of(&el["geometry"])
        } else {
            let outer: Vec<_> =
                el["members"].as_array().into_iter().flatten().filter(|m| m["role"] == "outer").collect();
            if let [only] = outer.as_slice() {
                ring_of(&only["geometry"])
            } else {
                None
            }
        };
        if let Some(ring) = ring.filter(|r| area(r) >= 20.) {
            out.push(Area { id, ring, surface });
        }
    }
    Ok(out)
}

/// Land use around the near ground as rings with a zone code of `landclass` (1 lawn, 2 meadow, 3 farmland, 4 yard),
/// biggest first.
pub struct Landuse(Vec<(Vec<[f64; 2]>, u8)>);

impl Landuse {
    pub fn rings(&self) -> impl Iterator<Item = (&[[f64; 2]], u8)> {
        self.0.iter().map(|(r, z)| (r.as_slice(), *z))
    }
}

/// The zone of an element's tags, `None` for the land use the picture tells better (woods, water, roads).
fn zone_of(tags: &serde_json::Value) -> Option<u8> {
    let tag = |k: &str| tags[k].as_str().unwrap_or("");
    match (tag("landuse"), tag("natural"), tag("leisure")) {
        ("farmyard", _, _) => Some(4),
        ("residential" | "village_green" | "recreation_ground" | "cemetery" | "allotments", _, _) => Some(1),
        (_, _, "garden" | "park" | "playground" | "pitch") => Some(1),
        ("meadow" | "grass" | "orchard" | "greenfield", _, _) => Some(2),
        (_, "grassland" | "heath" | "scrub" | "wetland", _) => Some(2),
        ("farmland", _, _) => Some(3),
        _ => None,
    }
}

/// Land use within `reach` metres of `line` (`landuse_<E>_<N>.json` per square).
pub fn fetch_landuse(cache: &Path, line: &[[f64; 2]], reach: f64) -> Result<Landuse, String> {
    let query = |e0: f64, n0: f64, e1: f64, n1: f64| {
        let b = bbox_of(e0, n0, e1, n1);
        format!(
            "[out:json][timeout:180];(way[\"landuse\"~\"^(farmyard|residential|village_green|recreation_ground|cemetery|allotments|meadow|grass|orchard|greenfield|farmland)$\"]({b});relation[\"landuse\"~\"^(farmyard|residential|village_green|recreation_ground|cemetery|allotments|meadow|grass|orchard|greenfield|farmland)$\"]({b});way[\"leisure\"~\"^(garden|park|playground|pitch)$\"]({b});way[\"natural\"~\"^(grassland|heath|scrub|wetland)$\"]({b}););out geom;"
        )
    };
    let mut seen = HashSet::new();
    let mut out: Vec<(Vec<[f64; 2]>, u8)> = Vec::new();
    for text in squares(cache, line, reach, "landuse", query)? {
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("overpass json: {e}"))?;
        for el in json["elements"].as_array().ok_or("overpass: no elements")? {
            let kind = el["type"].as_str().unwrap_or("?").chars().next().unwrap_or('?');
            let Some(zone) = zone_of(&el["tags"]) else { continue };
            if !seen.insert((kind, el["id"].as_i64().unwrap_or(0))) {
                continue;
            }
            if kind == 'w' {
                out.extend(ring_of(&el["geometry"]).map(|r| (r, zone)));
            } else {
                for m in el["members"].as_array().into_iter().flatten().filter(|m| m["role"] == "outer") {
                    out.extend(ring_of(&m["geometry"]).map(|r| (r, zone)));
                }
            }
        }
    }
    out.sort_by(|a, b| area(&b.0).total_cmp(&area(&a.0)));
    Ok(Landuse(out))
}

fn bbox_of(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let corners = [[e0, n0], [e0, n1], [e1, n0], [e1, n1]].map(|[e, n]| geo::from_lambert(e, n));
    let range = |k: usize| corners.iter().map(|c| c[k]).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (lon, lat) = (range(0), range(1));
    format!("{:.6},{:.6},{:.6},{:.6}", lat.0, lon.0, lat.1, lon.1)
}

fn barrier_query(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let bbox = bbox_of(e0, n0, e1, n1);
    format!(
        "[out:json][timeout:120];way[\"barrier\"~\"^(wall|retaining_wall|city_wall|fence|hedge|guard_rail)$\"]({bbox});out geom;"
    )
}

pub fn parse_barriers(text: &str, seen: &mut HashSet<i64>) -> Result<Vec<Way>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("overpass json: {e}"))?;
    let mut out = Vec::new();
    for el in json["elements"].as_array().ok_or("overpass: no elements")? {
        let id = el["id"].as_i64().unwrap_or(0);
        let kind = match el["tags"]["barrier"].as_str() {
            Some("wall") => Barrier::Wall,
            Some("retaining_wall") => Barrier::RetainingWall,
            Some("city_wall") => Barrier::CityWall,
            Some("fence") => Barrier::Fence,
            Some("hedge") => Barrier::Hedge,
            Some("guard_rail") => Barrier::GuardRail,
            _ => continue,
        };
        if el["type"] != "way" || !seen.insert(id) {
            continue;
        }
        let line: Vec<[f64; 2]> = el["geometry"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some(geo::to_lambert(p["lon"].as_f64()?, p["lat"].as_f64()?)))
            .collect();
        let height = el["tags"]["height"].as_str().and_then(|v| v.trim_end_matches(" m").trim().parse::<f64>().ok());
        if line.len() >= 2 {
            out.push(Way { id, kind, line, height, half: None });
        }
    }
    Ok(out)
}

/// The Overpass query for the buildings in the stage-frame box.
fn query(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let bbox = bbox_of(e0, n0, e1, n1);
    format!("[out:json][timeout:120];(way[\"building\"]({bbox});relation[\"building\"]({bbox}););out geom;")
}

fn ring_of(geometry: &serde_json::Value) -> Option<Vec<[f64; 2]>> {
    let mut ring: Vec<[f64; 2]> = geometry
        .as_array()?
        .iter()
        .filter_map(|p| Some(geo::to_lambert(p["lon"].as_f64()?, p["lat"].as_f64()?)))
        .collect();
    if ring.len() >= 2 && ring.first() == ring.last() {
        ring.pop();
    }
    if ring.len() < 3 {
        return None;
    }
    if area(&ring) < 0. {
        ring.reverse();
    }
    Some(ring)
}

/// The footprints of an Overpass answer not seen yet (`seen`: element kind and id), and the relations skipped.
pub fn parse(text: &str, seen: &mut HashSet<(char, i64)>) -> Result<(Vec<Footprint>, usize), String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("overpass json: {e}"))?;
    let (mut out, mut skipped) = (Vec::new(), 0);
    for el in json["elements"].as_array().ok_or("overpass: no elements")? {
        let (kind, id) =
            (el["type"].as_str().unwrap_or("?").chars().next().unwrap_or('?'), el["id"].as_i64().unwrap_or(0));
        let tags = &el["tags"];
        if !seen.insert((kind, id)) || matches!(tags["building"].as_str(), Some("no" | "roof")) {
            continue;
        }
        let ring = if kind == 'w' {
            ring_of(&el["geometry"])
        } else {
            let outer: Vec<_> =
                el["members"].as_array().into_iter().flatten().filter(|m| m["role"] == "outer").collect();
            if outer.len() == 1 {
                ring_of(&outer[0]["geometry"])
            } else {
                skipped += 1;
                None
            }
        };
        let number = |k: &str| tags[k].as_str().and_then(|v| v.trim_end_matches(" m").trim().parse::<f64>().ok());
        if let Some(ring) = ring.filter(|r| area(r) >= 6.) {
            out.push(Footprint {
                id,
                ring,
                levels: number("building:levels"),
                height: number("height"),
                roof_shape: tags["roof:shape"].as_str().map(str::to_owned),
                class: tags["building"].as_str().map(str::to_owned),
                from_lidar: false,
            });
        }
    }
    Ok((out, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farmyards_and_unpaved_areas_give_surfaces() {
        let ring = r#""geometry":[{"lat":50.4,"lon":5.7},{"lat":50.4,"lon":5.70014},{"lat":50.40009,"lon":5.70014},{"lat":50.40009,"lon":5.7},{"lat":50.4,"lon":5.7}]"#;
        let el = |id: i64, tags: &str| format!(r#"{{"type":"way","id":{id},"tags":{{{tags}}},{ring}}}"#);
        let text = format!(
            r#"{{"elements":[{},{},{},{}]}}"#,
            el(1, r#""landuse":"farmyard""#),
            el(2, r#""surface":"dirt""#),
            el(3, r#""surface":"asphalt""#),
            el(1, r#""landuse":"farmyard""#)
        );
        let found = parse_areas(&text, &mut HashSet::new()).unwrap();
        let ids: Vec<_> = found.iter().map(|a| (a.id, a.surface)).collect();
        assert_eq!(ids, [(1, crate::yards::GRAVEL), (2, crate::yards::DIRT)]);
    }

    #[test]
    fn ways_and_single_outer_relations_become_counter_clockwise_rings() {
        let way = |id: i64, extra: &str| {
            format!(
                r#"{{"type":"way","id":{id},"tags":{{"building":"yes"{extra}}},"geometry":[{{"lat":50.4,"lon":5.7}},{{"lat":50.4,"lon":5.70014}},{{"lat":50.40009,"lon":5.70014}},{{"lat":50.40009,"lon":5.7}},{{"lat":50.4,"lon":5.7}}]}}"#
            )
        };
        let text = format!(
            r#"{{"elements":[{},{},{{"type":"way","id":3,"tags":{{"building":"roof"}},"geometry":[]}},{{"type":"relation","id":9,"tags":{{"building":"yes"}},"members":[{{"role":"outer","geometry":[]}},{{"role":"outer","geometry":[]}}]}}]}}"#,
            way(1, r#","building:levels":"2","roof:shape":"gabled""#),
            way(1, "")
        );
        let mut seen = HashSet::new();
        let (found, skipped) = parse(&text, &mut seen).unwrap();
        assert_eq!((found.len(), skipped), (1, 1));
        let f = &found[0];
        assert_eq!((f.ring.len(), f.levels, f.roof_shape.as_deref()), (4, Some(2.), Some("gabled")));
        assert!(area(&f.ring) > 80. && area(&f.ring) < 120., "{}", area(&f.ring));
    }

    #[test]
    fn power_lines_and_poles_parse_and_dedupe() {
        let text = r#"{"elements":[
            {"type":"way","id":7,"tags":{"power":"minor_line"},"geometry":[{"lat":50.4,"lon":5.7},{"lat":50.4001,"lon":5.7002}]},
            {"type":"way","id":7,"tags":{"power":"minor_line"},"geometry":[{"lat":50.4,"lon":5.7},{"lat":50.4001,"lon":5.7002}]},
            {"type":"way","id":8,"tags":{"power":"line"},"geometry":[{"lat":50.4,"lon":5.7}]},
            {"type":"way","id":9,"tags":{"highway":"track"},"geometry":[{"lat":50.4,"lon":5.7},{"lat":50.4001,"lon":5.7002}]},
            {"type":"node","id":3,"lat":50.4,"lon":5.7,"tags":{"power":"pole"}},
            {"type":"node","id":4,"lat":50.4001,"lon":5.7002,"tags":{"power":"tower"}},
            {"type":"node","id":3,"lat":50.4,"lon":5.7,"tags":{"power":"pole"}},
            {"type":"node","id":5,"lat":50.4,"lon":5.7,"tags":{"amenity":"bench"}}
        ]}"#;
        let (ways, poles) = parse_power(text, &mut HashSet::new(), &mut HashSet::new()).unwrap();
        assert_eq!(ways.len(), 1);
        assert_eq!((ways[0].id, ways[0].line.len()), (7, 2));
        assert_eq!(poles.len(), 2);
        assert!(!poles[0].tower && poles[1].tower);
        assert!((poles[0].e - poles[1].e).abs() > 1.);
    }
}

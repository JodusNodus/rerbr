//! DiRT Rally's surface codes to RBR surface ids. A collision cell names its surfaces with four-character codes, a
//! trailing `+` marking a driven one (`DRT+`); `audio/materials.xml`'s closing comment lists them with their sound and
//! force-feedback class, `wet_materials_remap.xml` the wet code each dry one becomes. The game declares no grip of its
//! own (its car physics files are encrypted), so a code takes the RBR surface of its kind by name, as the AC
//! converter's names do (`notes/dirt-rally.md`); ids from `data/physics-lsp-fields.md`, dry, their weather from the
//! stage's `mat.ini` rows ([`weathers`]).
//!
//! DiRT Rally 2.0 names most ground by a two-letter kind and a digit, the area's variant of it (`GD2`, `TS0`). Its
//! `surface_materials.xml` (`game_1.dat`, [`Materials`]) gives every material a `base_name` and the numbered codes
//! inherit from DiRT Rally's: `GD0+ > GLD+ > GLD_`, `GH0+ > GHD+`, `GR0+ > GRS+`, `TS0+ > TSD+`, `DR1+ > DRT+`,
//! `GB0+ > GBK+`, `GV0+ > GVO+`, `GM2+ > GMD+`, `DB1+ > DBK+`, `SN1+ > SND+`. A code takes the surface of the first
//! of itself and its ancestors DiRT Rally's table knows ([`rbr_with`]); so DiRT Rally 2.0's `GD#`, the road of most
//! areas, is `GLD`'s gravel, not the hard `GHD` its place on Greece's road suggested; `GGL+ > GSL+` is grass,
//! `GLL/GLF/GLS+ > GLE+` and `GWS+ > GMW+` medium gravel. The file's `MECHANICS` give each the depth of its loose
//! layer, which orders the gravels' ids ([`known`]). Only `SSS+` (`> SWL_`, the loose-snow
//! class, no DiRT Rally code) keeps the packed-snow guess ([`inferred`]); every code of the 40 areas' collision (first routes)
//! resolve. `ROK+` and `RBK+` (rock, 14 areas) inherit `TRM_`, the hard class, and stay DiRT Rally's 49.
//! DiRT Rally has its own `GD2`/`GM2` and no materials file ([`rbr`]).

/// The kind of ground a code stands for, before the stage's own default is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// An RBR surface id.
    Id(u8),
    /// No surface of its own (`DEFA`, `DEFF`): the stage's road surface.
    Default,
}

/// DiRT Rally 2.0's `surface_materials.xml` (`game_1.dat`): each material's `base_name`, which a numbered code
/// (`GD0+`, the area's variant) inherits its kind of ground through (`GD0+ > GLD+ > GLD_ > PBSE`).
#[derive(Debug, Clone, Default)]
pub struct Materials(std::collections::HashMap<String, String>);

impl Materials {
    /// The `MATERIAL` elements of the file's Codemasters BXML (`\0BXML`, not the `"Rr` binary XML of `binxml`): each
    /// is a count byte, `MATERIAL\0` and that many NUL-terminated name and value pairs; only the attributes are read
    /// (`name`, `base_name`), found by scanning for the element name and checked by the pairs' text.
    pub fn parse(bytes: &[u8]) -> Materials {
        const TAG: &[u8] = b"MATERIAL\0";
        let text = |at: usize| -> Option<(&str, usize)> {
            let end = at + bytes.get(at..)?.iter().position(|&c| c == 0)?;
            let s = std::str::from_utf8(&bytes[at..end]).ok()?;
            (s.bytes().all(|c| (0x20..0x7f).contains(&c))).then_some((s, end + 1))
        };
        let mut map = std::collections::HashMap::new();
        for at in (1..bytes.len().saturating_sub(TAG.len())).filter(|&i| bytes[i..].starts_with(TAG)) {
            let (mut pos, mut name, mut base) = (at + TAG.len(), None, None);
            let mut ok = true;
            for _ in 0..bytes[at - 1] {
                let Some((key, v)) = text(pos) else {
                    ok = false;
                    break;
                };
                let Some((value, next)) = text(v) else {
                    ok = false;
                    break;
                };
                pos = next;
                match key {
                    "name" => name = Some(value),
                    "base_name" => base = Some(value),
                    _ => {}
                }
            }
            if let (true, Some(name)) = (ok, name) {
                map.insert(name.to_owned(), base.unwrap_or_default().to_owned());
            }
        }
        Materials(map)
    }

    /// The material's `base_name`, `None` for a root material or an unknown name.
    pub fn base(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str).filter(|b| !b.is_empty())
    }

    /// The first of `code` and its ancestors that `known` maps, so DiRT Rally 2.0's `GH0+` is DiRT Rally's `GHD`'s
    /// ground. A bare code is its driven (`+`) material.
    pub fn resolve<T>(&self, code: &str, known: impl Fn(&str) -> Option<T>) -> Option<T> {
        let mut at = if self.0.contains_key(code) { code.to_owned() } else { format!("{code}+") };
        for _ in 0..8 {
            if let Some(found) = known(&at) {
                return Some(found);
            }
            at = self.base(&at)?.to_owned();
        }
        None
    }

    /// The number of materials read.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The RBR surface of `code` (`DRT+`, `GVO`, the wet `DTW`); `None` for a code this table does not know.
pub fn rbr(code: &str) -> Option<Surface> {
    rbr_with(code, None)
}

/// [`rbr`], and for DiRT Rally 2.0 a code of its own (`GD0+`) takes the surface of the DiRT Rally code it inherits
/// from in `materials`; the codes the chain does not reach keep the table's own guess ([`inferred`]).
pub fn rbr_with(code: &str, materials: Option<&Materials>) -> Option<Surface> {
    let code = code.trim_end_matches(['+', '_', ' ', '\0']);
    known(code)
        .or_else(|| match materials {
            Some(m) => m.resolve(code, known),
            None => legacy(code),
        })
        .or_else(|| inferred(code))
}

/// DiRT Rally's own `GD2` (hard gravel, on its `GHD`) and `GM2`; DiRT Rally 2.0's `GD2+` inherits `GLD`, so these
/// stand only where there is no `surface_materials.xml`.
fn legacy(code: &str) -> Option<Surface> {
    match code {
        "GD2" | "GM2" => Some(Surface::Id(41)),
        _ => None,
    }
}

/// DiRT Rally's codes: a material name (`GLD+`, a class `GLD_`) by its kind of ground.
fn known(code: &str) -> Option<Surface> {
    let id = match dry(code.trim_end_matches(['+', '_'])) {
        "DEFA" | "DEFF" => return Some(Surface::Default),
        // Gravel by the depth of its loose layer (DiRT Rally 2.0's `surface_materials.xml` `depth`: GLD 5 mm, GMD, GHD,
        // GLE and GVO 8 mm, DRT 10 mm; one tyre class for all) on NGP's deep gravels, which RSF's gravel stages
        // drive on: NGP's shallow ones (17, 21: 9 mm) hold the tyre almost as hard-pack.
        "GLD" => 13,
        "GMD" | "GVO" | "GLE" | "GHD" => 41,
        "GBK" | "GTP" => 1,
        // Rock among gravel roads (Greece), loose and coarse: never tarmac on a gravel stage, though DiRT Rally 2.0
        // files it under its tarmac class (`TRM_`): its rocky verges would grip like a road.
        "ROK" | "RBK" => 49,
        // Sand: DiRT Rally 2.0's deepest loose layer (`SND+` 30 mm), NGP's deepest gravel.
        "SND" | "SIL" | "SDC" | "SDT" => 33,
        // Dirt is gravel's class in DiRT Rally 2.0 (`GLD_`), 10 mm deep.
        "DRT" | "DTA" => 5,
        "DBK" | "DLE" => 141,
        "MUD" | "MDL" | "MDB" | "MRW" => 149,
        "GRS" | "GSO" | "GSL" | "GWL" => 113,
        "TSD" | "TRC" | "AST" => 37,
        "TRD" | "TRO" | "COB" => 69,
        "TLE" => 45,
        "CON" | "CPO" | "CNR" | "CPR" | "CWP" | "RBL" | "RRL" | "RRM" | "MRD" | "MET" => 65,
        "WDB" | "WDS" => 85,
        // Snow: packed snow and ice is the road (snow on ice), loose snow lies on gravel by its depth.
        "SWC" | "ICS" | "ICR" => 117,
        "SWS" | "SST" | "SNO" | "DSN" | "DSC" => 101,
        "SNB" => 102,
        "SWD" | "DSD" => 103,
        // `CBW+` (Hafren's ford) sounds as water over a mud bed (`audio/materials.xml`).
        "WATR" | "DWTR" | "CBW" => 157,
        "CATG" | "CLE" => 65,
        "MKNG" => 37,
        "TYRW" => 64,
        "WALL" | "GATE" | "PLAS" | "RUBB" | "DRUB" | "CONE" | "TYRE" | "FENC" | "BBND" | "VBND" => 64,
        _ => return None,
    };
    Some(Surface::Id(id))
}

/// What a DiRT Rally 2.0 code takes when `surface_materials.xml` is not at hand or its chain reaches no DiRT Rally
/// code: the guesses made by the code's name before the file was read (`GLL`... forest gravel, `SSS` packed snow,
/// whose base class `SWL_` is DiRT Rally's loose snow; `GWS`). Lists only codes with no ancestor in the table.
fn inferred(code: &str) -> Option<Surface> {
    Some(Surface::Id(match code {
        "SSS" => 117,
        _ => return None,
    }))
}

/// The dry code a wet one stands for (`wet_materials_remap.xml`, read the other way); others unchanged.
fn dry(code: &str) -> &str {
    match code {
        "DTW" => "DRT",
        "GWT" => "GRS",
        "GXO" => "GSO",
        "GWO" => "GVO",
        "GHW" => "GHD",
        "GLW" => "GLD",
        "GMW" => "GMD",
        "GBW" => "GBK",
        "GVW" => "GLE",
        "RKW" => "ROK",
        "MDW" => "MUD",
        "MBW" => "MDB",
        "TSW" => "TSD",
        "TRW" => "TRD",
        "CNW" => "CON",
        "CRW" => "COB",
        "ATW" => "AST",
        "SDW" => "SND",
        other => other,
    }
}

/// A surface id in dry, damp and wet weather: a `_Dry` gravel, tarmac, grass or dirt id's next two
/// (`rbr_btb_writer::surfaces::weathers`); snow, water and the others stay, as their ids are depths, not weather.
pub fn weathers(id: u8) -> [u8; 3] {
    match id {
        101..=103 | 117..=119 | 129..=139 | 157 => [id; 3],
        _ => rbr_btb_writer::surfaces::weathers(id),
    }
}

/// The stage's `physics=`: snow where over half of the drive lies on snow ids, else gravel where over half lies on
/// gravel or dirt, else tarmac. `along` pairs a surface id with the length of road it covers.
pub fn physics(along: impl IntoIterator<Item = (u8, f64)>) -> &'static str {
    let (mut snow, mut loose, mut all) = (0., 0., 0.);
    for (id, length) in along {
        all += length;
        if matches!(id, 101..=103 | 117..=119) {
            snow += length;
        } else if matches!(id, 1..=23 | 33..=35 | 41..=43 | 49..=51 | 133..=151) {
            loose += length;
        }
    }
    if snow * 2. > all {
        "snow"
    } else if loose * 2. > all {
        "gravel"
    } else {
        "tarmac"
    }
}

/// The stage's road surface for [`Surface::Default`] by its `physics=`.
pub fn default_for(physics: &str) -> u8 {
    match physics {
        "tarmac" => 37,
        "snow" => 117,
        _ => 13,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_map_by_kind_and_wet_codes_by_their_dry_one() {
        assert_eq!(rbr("DRT+"), Some(Surface::Id(5)));
        assert_eq!(rbr("DTW"), rbr("DRT"));
        assert_eq!(rbr("GLD+"), Some(Surface::Id(13)));
        assert_eq!(rbr("ROK+"), Some(Surface::Id(49)));
        assert_eq!(rbr("TSD+"), Some(Surface::Id(37)));
        assert_eq!(rbr("SWC+"), Some(Surface::Id(117)));
        assert_eq!(rbr("DEFA"), Some(Surface::Default));
        assert_eq!(rbr("XYZ+"), None);
        // DiRT Rally's own numbered codes; without the materials file others of DiRT Rally 2.0 are unknown.
        assert_eq!((rbr("GD2+"), rbr("GM2+")), (Some(Surface::Id(41)), Some(Surface::Id(41))));
        assert_eq!(rbr("GD0+"), None);
        assert_eq!(rbr("SSS+"), Some(Surface::Id(117)));
    }

    /// BXML of `MATERIAL` elements: a count byte, the name, then the NUL-terminated pairs (the rest of each element
    /// is skipped by the scan).
    fn bxml(materials: &[(&str, &str)]) -> Vec<u8> {
        let mut b = b"\0BXML\0\x11\0\0\0\0MATERIALS_V2\0\0\x32\0\0\0".to_vec();
        for (name, base) in materials {
            let attrs: Vec<(&str, &str)> =
                [("base_name", *base), ("name", *name)].into_iter().filter(|(_, v)| !v.is_empty()).collect();
            b.push(attrs.len() as u8);
            b.extend(b"MATERIAL\0");
            for (k, v) in attrs {
                b.extend(format!("{k}\0{v}\0").bytes());
            }
            b.extend([0, 0, 4, 5, 0, 0, 0, 0, 0x7a, 0, 0, 0]);
        }
        b
    }

    #[test]
    fn numbered_codes_take_the_surface_of_the_code_they_inherit_from() {
        let m = Materials::parse(&bxml(&[
            ("GLD_", "PBSE"),
            ("GLD+", "GLD_"),
            ("GD0+", "GLD+"),
            ("GHD+", "GVH_"),
            ("GH0+", "GHD+"),
            ("GLE+", "GLD_"),
            ("GLL+", "GLE+"),
            ("SWL_", "PBSE"),
            ("SSS+", "SWL_"),
            ("XX1+", "XXX_"),
        ]));
        assert_eq!(m.len(), 10);
        assert_eq!(m.base("GD0+"), Some("GLD+"));
        let id = |c| rbr_with(c, Some(&m));
        // GD# inherits GLD (loose gravel), not the hard GHD.
        assert_eq!((id("GD0+"), id("GH0+")), (Some(Surface::Id(13)), Some(Surface::Id(41))));
        assert_eq!(id("GLL+"), Some(Surface::Id(41)));
        assert_eq!((id("SSS+"), id("XX1+")), (Some(Surface::Id(117)), None));
        // DiRT Rally's own codes are read first.
        assert_eq!(id("GLD+"), Some(Surface::Id(13)));
    }

    #[test]
    fn depths_are_not_weather() {
        assert_eq!(weathers(37), [37, 38, 39]);
        assert_eq!(weathers(101), [101; 3]);
        assert_eq!(weathers(117), [117; 3]);
        assert_eq!(weathers(129), [129; 3]);
        assert_eq!(weathers(64), [64; 3]);
        assert_eq!(default_for("snow"), 117);
        assert_eq!(physics([(117, 6.), (17, 4.)]), "snow");
        assert_eq!(physics([(49, 6.), (37, 4.)]), "gravel");
        assert_eq!(physics([(37, 6.), (133, 4.)]), "tarmac");
    }

    /// Over the DiRT Rally 2.0 install (`RBR_DIRT_RALLY_2`; skipped when unset): every code under Greece's route 0
    /// resolves through `surface_materials.xml`, with `GD#` on loose `GLD` gravel and `GH#` on the hard `GHD`.
    #[test]
    fn every_surface_code_of_greece_resolves() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2") else { return };
        let install = crate::install::Install::at(std::path::Path::new(&game)).unwrap();
        let materials = Materials::parse(&install.read_data("surface_materials.xml").expect("surface_materials.xml"));
        assert!(materials.len() > 300, "{} materials", materials.len());
        let route = install.route("greece/greece_rally_01/route_0").unwrap();
        let codes: std::collections::BTreeSet<String> =
            crate::collision::read(&route).unwrap().iter().map(|f| f.code()).collect();
        assert!(codes.len() > 5);
        for code in &codes {
            assert!(rbr_with(code, Some(&materials)).is_some(), "{code} does not resolve");
        }
        assert_eq!(rbr_with("GD2+", Some(&materials)), Some(Surface::Id(13)));
        assert_eq!(rbr_with("GH0+", Some(&materials)), Some(Surface::Id(41)));
        assert_eq!(rbr_with("GM2+", Some(&materials)), Some(Surface::Id(41)));
    }
}

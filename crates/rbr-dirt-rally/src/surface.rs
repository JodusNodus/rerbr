//! DiRT Rally's surface codes to RBR surface ids. A collision cell names its surfaces with four-character codes, a
//! trailing `+` marking a driven one (`DRT+`); `audio/materials.xml`'s closing comment lists them with their sound and
//! force-feedback class, `wet_materials_remap.xml` the wet code each dry one becomes. The game declares no grip of its
//! own (its car physics files are encrypted), so a code takes the RBR surface of its kind by name, as the AC
//! converter's names do (`notes/dirt-rally.md`); ids from `data/physics-lsp-fields.md`, dry, their weather from the
//! stage's `mat.ini` rows ([`weathers`]).
//!
//! DiRT Rally 2.0 names most ground by a two-letter kind and a digit, the area's variant of it (`GD2`, `TS0`), where
//! DiRT Rally's third letter is the dry state (`GHD`, `TSD`); it keeps some of the old codes (Finland's `GMD`, `GLD`)
//! and has no wet ones: wet is weather there. Its car physics tables are encrypted and the executable names no codes,
//! so a code's kind is read from its place on the same road: the 172 routes of the 40 areas were surveyed (every
//! triangle by code, and the code under each of their 111,689 gates, all on collision), and Greece's two areas laid on
//! DiRT Rally's `ghymno` (each DR2 triangle's centre against DR1's triangle at the same plan position and height
//! within 0.3 m; each gate's code against DR1's at the same gate), the rallycross venues Hell, Höljes and Lydden Hill
//! likewise. One line of evidence a family (`G` gravel, `D` dirt):
//!
//! - `GD#` gravel road: Greece's GD2 lies on DR1's `GHD` (3166 of 3186 gates: hard); it is the dominant road code
//!   in Greece, New Zealand, USA, Wales, Scotland and Australia (GD0, GD3, GD5, GD8, GD9: 14 026 gates for GD0 alone),
//!   with `GM#` beside it. **Uncertain** off Greece: only its place in the road's set says it is the same kind. Taken
//!   as `GHD`, 49. `GD6` and `GD7` (Hell's shoulders: on DR1's `GLD`, 601 of the 1016 matched) 17.
//! - `GH#` hard gravel road, 49: Greece's GH0 on `GHD` 1175 of 1505 gates (287 on `GLD`); Argentina's whole road is
//!   GH4.
//! - `GM#` medium, 21: Greece's GM2 on `GMD` 876 of 957 gates, Hell and Höljes's GM6 on `GMD` (30401, 34939).
//! - `GB#` bank 1 (Greece's GB0 on `GBK` 32487 of 58896, rest gravel), `GT#` trap 1 (Hell's GT1 on `GTP` 15642 of
//!   17261), `GV#` outfield 21 (Greece's GV0 on `GVO` 23366 of 29202; `GVO` is 21 here).
//! - `GR#`, `GS#` grass 113 (GR0 on `GRS` 48028 of 66616, GR1 at Hell and Höljes 35946 and 21616; GS0 on `GSO`
//!   101552 of 128476, GS2 at Lydden Hill on `GRS` and `GSO`); `audio/materials.xml` lists GS0, GR3 and DL0 as
//!   Australian grass and GR2 as Welsh.
//! - `DB#` dirt bank 141 (Hell's DB2 on `DBK` 728, `GRS` 1429, `GBK` 478: a bank in grass), `DR#` dirt 133 (Greece's DR1 on `DRT` 29935 of 33641,
//!   Lydden Hill's DR2 on `DRT` 12868), `DL0` leaf dirt 141 (`DLE`; by the name).
//! - `MB0`, `MD0` mud bank and mud 149, by the names (Wales only, no overlap with DR1).
//! - `TS#` smooth tarmac 37 (TS0 on `TSD` 46913 of 48384 at Hell, 35105 at Höljes), `TR#` rough 69 (TR0 on `TRD`).
//! - `CO#`, `CN#` concrete 65 (CO1 on `CON` 1296 of 1857 at Hell; CN0 on `CNR` at Höljes), `SN#`, `ST#`, `SC#`
//!   sand 9 (Höljes's SN1 on `SND`, ST0 on `SDT` 4474 of 5100), `CATG` (cattle grid) 65, `MKNG` (road marking) 37.
//! - `GLL`, `GLF`, `GLS`, `GGL` (Finland, USA, Twin Peaks; 14 gates, all Twin Peaks's) loose forest gravel 17 and 21:
//!   **uncertain**, taken as `GLD` and `GMD` by the name, off the road but for Twin Peaks's 14 gates.
//! - `GWS` (Sweden, no gate) 113 by the name's family (`GWL`, `GWT` are grass); `SSS` (Sweden: 1438 and 1268 gates
//!   beside `SWC`'s 2201 and 2719) 117, packed snow: **uncertain**, its name is in no list; it is the other half of
//!   the road, so it takes the road's kind.

/// The kind of ground a code stands for, before the stage's own default is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// An RBR surface id.
    Id(u8),
    /// No surface of its own (`DEFA`, `DEFF`): the stage's road surface.
    Default,
}

/// The RBR surface of `code` (`DRT+`, `GVO`, the wet `DTW`); `None` for a code this table does not know.
pub fn rbr(code: &str) -> Option<Surface> {
    let code = code.trim_end_matches(['+', '_', ' ', '\0']);
    if let Some(id) = numbered(code) {
        return Some(Surface::Id(id));
    }
    let id = match dry(code) {
        "DEFA" | "DEFF" => return Some(Surface::Default),
        // Gravel by its stones, shallow on the road (Greece's road is GHD, GMD and GLD under the gates), banks deeper.
        "GLD" => 17,
        "GMD" | "GVO" | "GM2" | "GLE" => 21,
        "GHD" | "GD2" => 49,
        "GBK" | "GTP" => 1,
        // Rock among gravel roads (Greece), loose and coarse: never tarmac on a gravel stage.
        "ROK" | "RBK" => 49,
        "SND" | "SIL" | "SDC" | "SDT" => 9,
        "DRT" | "DTA" => 133,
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
        // DiRT Rally 2.0 only: forest gravel (`GLD` and `GMD` by the name), grass-and-snow, packed snow, a cattle grid.
        "GLL" | "GLF" | "GLS" => 17,
        "GGL" => 21,
        "GWS" => 113,
        "SSS" => 117,
        "CATG" | "CLE" => 65,
        "MKNG" => 37,
        "TYRW" => 64,
        "WALL" | "GATE" | "PLAS" | "RUBB" | "DRUB" | "CONE" | "TYRE" | "FENC" | "BBND" | "VBND" => 64,
        _ => return None,
    };
    Some(Surface::Id(id))
}

/// DiRT Rally 2.0's two letters and a digit (`GD2`): the kind's id; the digit is the area's variant.
fn numbered(code: &str) -> Option<u8> {
    let [a, b, d] = code.as_bytes() else { return None };
    if !d.is_ascii_digit() {
        return None;
    }
    Some(match (a, b, d) {
        // Hell's `GD6` lies on loose gravel; the others of the family on the hard, dominant road.
        (b'G', b'D', b'6' | b'7') => 17,
        (b'G', b'D' | b'H', _) => 49,
        (b'G', b'M' | b'V', _) => 21,
        (b'G', b'B' | b'T', _) => 1,
        (b'G', b'R' | b'S', _) => 113,
        (b'D', b'B' | b'L', _) => 141,
        (b'D', b'R', _) => 133,
        (b'M', b'B' | b'D', _) => 149,
        (b'T', b'S', _) => 37,
        (b'T', b'R', _) => 69,
        (b'C', b'O' | b'N', _) => 65,
        (b'S', b'N' | b'T' | b'C', _) => 9,
        _ => return None,
    })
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
        _ => 17,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_map_by_kind_and_wet_codes_by_their_dry_one() {
        assert_eq!(rbr("DRT+"), Some(Surface::Id(133)));
        assert_eq!(rbr("DTW"), rbr("DRT"));
        assert_eq!(rbr("GLD+"), Some(Surface::Id(17)));
        assert_eq!(rbr("ROK+"), Some(Surface::Id(49)));
        assert_eq!(rbr("TSD+"), Some(Surface::Id(37)));
        assert_eq!(rbr("SWC+"), Some(Surface::Id(117)));
        assert_eq!(rbr("DEFA"), Some(Surface::Default));
        assert_eq!(rbr("XYZ+"), None);
        // DiRT Rally 2.0: the kind's two letters and the area's digit.
        assert_eq!(rbr("GD2+"), Some(Surface::Id(49)));
        assert_eq!(rbr("GH0+"), Some(Surface::Id(49)));
        assert_eq!(rbr("GM9+"), Some(Surface::Id(21)));
        assert_eq!(rbr("GD6+"), Some(Surface::Id(17)));
        assert_eq!(rbr("GR3+"), Some(Surface::Id(113)));
        assert_eq!(rbr("DB1+"), Some(Surface::Id(141)));
        assert_eq!(rbr("TS0+"), Some(Surface::Id(37)));
        assert_eq!(rbr("TR2+"), Some(Surface::Id(69)));
        assert_eq!(rbr("SN1+"), Some(Surface::Id(9)));
        assert_eq!(rbr("SSS+"), Some(Surface::Id(117)));
        assert_eq!(rbr("XX1+"), None);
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
}

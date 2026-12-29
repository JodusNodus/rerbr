//! DiRT Rally 2.0's language files (`language/language_<lang>.lng`, in `game_1.dat`): a key to text table. Big
//! endian chunks `tag, size, data` after the `LNGT` file header (tag, file size): `HSHS` and `HSHT` (a hash table
//! over the keys, not needed to read), `SIDA` (a count, then per key a pair of offsets: its name in `SIDB`, its text
//! in `LNGB`; `SIDA`'s size leaves out the count), `SIDB` (NUL terminated key names), `LNGB` (NUL terminated UTF-8
//! texts). Checked on `language_eng.lng`: 12597 keys, every offset a string.

use rbr_formats::le::cstr_at;
use std::collections::HashMap;

/// A language file's texts by key.
#[derive(Debug, Default)]
pub struct Lng(HashMap<String, String>);

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn string(blob: &[u8], at: usize) -> Option<String> {
    Some(String::from_utf8_lossy(cstr_at(blob, at)?).into_owned())
}

impl Lng {
    pub fn parse(bytes: &[u8]) -> Result<Lng, String> {
        if !bytes.starts_with(b"LNGT") {
            return Err("not a LNGT language file".to_string());
        }
        let bad = || "truncated language file".to_string();
        let (mut pairs, mut keys, mut texts) = (None, None, None);
        let mut at = 8;
        while let Some(tag) = bytes.get(at..at + 4) {
            let size = u32_at(bytes, at + 4).ok_or_else(bad)?;
            let data = at + 8;
            let len = if tag == b"SIDA" { 4 + 8 * u32_at(bytes, data).ok_or_else(bad)? } else { size };
            let chunk = bytes.get(data..data + len).ok_or_else(bad)?;
            match tag {
                b"SIDA" => pairs = Some(chunk),
                b"SIDB" => keys = Some(chunk),
                b"LNGB" => texts = Some(chunk),
                _ => {}
            }
            at = data + len;
        }
        let (Some(pairs), Some(keys), Some(texts)) = (pairs, keys, texts) else {
            return Err("language file without SIDA, SIDB and LNGB".to_string());
        };
        let map = (0..(pairs.len() - 4) / 8)
            .filter_map(|i| Some((string(keys, u32_at(pairs, 4 + 8 * i)?)?, string(texts, u32_at(pairs, 8 + 8 * i)?)?)))
            .collect();
        Ok(Lng(map))
    }

    /// The text of `key`, trimmed (the game's names end with a space).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(|t| t.trim())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(tag: &[u8], size: usize, data: &[u8]) -> Vec<u8> {
        let mut c = tag.to_vec();
        c.extend((size as u32).to_be_bytes());
        c.extend(data);
        c
    }

    #[test]
    fn keys_and_texts_are_paired_by_offset() {
        let keys = b"lng_a\0lng_b\0";
        let texts = b"Alpha \0Beta\0";
        let mut pairs = 2u32.to_be_bytes().to_vec();
        for (k, t) in [(6u32, 7u32), (0, 0)] {
            pairs.extend(k.to_be_bytes());
            pairs.extend(t.to_be_bytes());
        }
        let mut file = chunk(b"LNGT", 0, &[]);
        file.extend(chunk(b"HSHS", 4, &[0; 4]));
        file.extend(chunk(b"SIDA", 16, &pairs));
        file.extend(chunk(b"SIDB", keys.len(), keys));
        file.extend(chunk(b"LNGB", texts.len(), texts));
        let lng = Lng::parse(&file).unwrap();
        assert_eq!((lng.get("lng_a"), lng.get("lng_b"), lng.get("lng_c")), (Some("Alpha"), Some("Beta"), None));
        assert!(Lng::parse(b"nope").is_err());
        rbr_formats::damage::never_panics(&file, &[0, 0x7f, 0xff], |b| drop(Lng::parse(b)));
    }

    /// Over the DiRT Rally 2.0 install (`RBR_DIRT_RALLY_2`; skipped when unset): the English table's stage names.
    #[test]
    fn the_english_table_names_stages_and_locations() {
        let Some(game) = std::env::var_os("RBR_DIRT_RALLY_2") else { return };
        let install = crate::install::Install::at(std::path::Path::new(&game)).unwrap();
        let lng = Lng::parse(&install.read_data("language/language_eng.lng").unwrap()).unwrap();
        assert!(lng.len() > 12000);
        assert_eq!(lng.get("lng_greece_rally_01_route_0"), Some("Anodou Farmakas"));
        assert_eq!(lng.get("lng_location_full_greece"), Some("Argolis, Greece"));
    }
}

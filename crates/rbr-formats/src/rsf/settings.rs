//! An RSF install's force-feedback sensitivity for one car (`notes/ngp.md` "RSF settings"), resolved as NGP takes it.
//! Reading is pure (text in, typed values out) but for [`Sources::install`]'s file reads.
//!
//! - `RichardBurnsRally.ini` `[NGP]`: `ForceFeedbackSensitivity<Surface>` (NGP `0x1007a500`, default 100) and
//!   `ForceFeedbackSensitivity<Surface>_Car<slot>` (`0x1007a630`, default 0); car init (`0x1003f5b0`) takes the slot's
//!   when above 0, else the global one when above 0, and scales `S` by it unless it is 100.
//! - `rallysimfans_personal.ini` `[car<id>]`: `forcefeedbacksensitivity<surface>` (RSF's per-car override; taken here
//!   before the slot's key, as RSF's launcher offers it; not yet seen set in a drive). Only these keys are read: the
//!   file may hold account data.

use std::path::Path;

use crate::ini;

/// The surfaces of the per-surface values, in NGP's `SetupSpec` order (0 gravel, 1 tarmac, 2 snow).
const SURFACES: [&str; 3] = ["Gravel", "Tarmac", "Snow"];

/// The raw values, as the files hold them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sources {
    /// The `[NGP]` section's entries.
    pub ngp: Vec<(String, String)>,
    /// The car's `forcefeedbacksensitivity<surface>` (empty values left out).
    pub car: Vec<(String, String)>,
}

/// The settings a drive of the car runs with.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// NGP's force-feedback sensitivity percent per surface (100 leaves `S`): gravel, tarmac, snow.
    pub sensitivity: [i32; 3],
}

/// The entries of `section` in `text` (an ini), names as written.
fn section(text: &str, name: &str) -> Vec<(String, String)> {
    ini::parse(text)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.name.eq_ignore_ascii_case(name))
        .flat_map(|s| s.entries)
        .collect()
}

fn get<'a>(entries: &'a [(String, String)], key: &str) -> Option<&'a str> {
    entries.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
}

/// The personal ini's keys the settings read.
fn car_key(key: &str) -> bool {
    SURFACES.iter().any(|s| key.eq_ignore_ascii_case(&format!("forcefeedbacksensitivity{s}")))
}

/// The car's keys of `rallysimfans_personal.ini` (only [`car_key`]s, set ones).
pub fn personal(text: &str, car: u32) -> Vec<(String, String)> {
    section(text, &format!("car{car}")).into_iter().filter(|(k, v)| car_key(k) && !v.is_empty()).collect()
}

impl Sources {
    /// The values of the RSF install at `root` for RSF car `car`; a file that is not there leaves its values unset.
    pub fn install(root: &Path, car: u32) -> Sources {
        let text = |path: &str| std::fs::read(root.join(path)).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
        Sources {
            ngp: text("RichardBurnsRally.ini").map(|t| section(&t, "NGP")).unwrap_or_default(),
            car: text("rallysimfans_personal.ini").map(|t| personal(&t, car)).unwrap_or_default(),
        }
    }

    /// The settings for the car in game slot `slot`.
    pub fn resolve(&self, slot: u32) -> Settings {
        let percent = |entries: &[(String, String)], key: &str| {
            get(entries, key).and_then(|v| v.trim().parse::<f32>().ok()).map(|v| v as i32).filter(|v| *v > 0)
        };
        let sensitivity = SURFACES.map(|surface| {
            let key = format!("ForceFeedbackSensitivity{surface}");
            percent(&self.car, &key)
                .or_else(|| percent(&self.ngp, &format!("{key}_Car{slot}")))
                .or_else(|| percent(&self.ngp, &key))
                .unwrap_or(100)
        });
        Settings { sensitivity }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn a_car_value_then_the_slots_then_the_global_one_as_ngp_takes_them() {
        let s = Sources {
            ngp: entries(&[
                ("ForceFeedbackSensitivityGravel", "280"),
                ("ForceFeedbackSensitivityTarmac", "250"),
                ("ForceFeedbackSensitivitySnow", "0"),
                ("ForceFeedbackSensitivityGravel_Car5", "0"),
                ("ForceFeedbackSensitivityTarmac_Car5", "120"),
                ("ForceFeedbackSensitivityTarmac_Car4", "90"),
            ]),
            car: entries(&[("forcefeedbacksensitivitygravel", "352")]),
        };
        assert_eq!(s.resolve(5).sensitivity, [352, 120, 100]);
        assert_eq!(s.resolve(4).sensitivity, [352, 90, 100]);
        assert_eq!(Sources { car: vec![], ..s }.resolve(5).sensitivity, [280, 120, 100]);
    }

    #[test]
    fn only_the_named_personal_keys_are_read() {
        let text = "[car88]\r\nforcefeedbacksensitivitytarmac=\r\nsteeringrotation=540\r\nlogin=secret\r\n\
                    [car87]\r\nforcefeedbacksensitivitygravel=300\r\n";
        assert_eq!(personal(text, 88), entries(&[]));
        assert_eq!(personal(text, 87), entries(&[("forcefeedbacksensitivitygravel", "300")]));
    }
}

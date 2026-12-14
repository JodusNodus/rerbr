//! `AudioFMOD/AudioFMOD.ini`, NGP's assignment of FMOD banks to the car slots (`notes/sound.md` "AudioFMOD.ini"): a
//! `[CarNN]` section per slot (`NN` as in `Cars.ini`) with `bankName` (`AudioFMOD/<bankName>.bank`, empty for none)
//! and the volumes NGP.dll's FMOD daemon scales the car's sound by (`masterVolume` and one per event group, 1 when
//! absent). RSF writes `[Car05]` and `rsfcarid` into its own copy; `[Settings]` (`enableFMOD`, `enableLiveUpdate`,
//! `profilePort`) is not read here.

use crate::ini;

/// The volume keys, in [`Volumes`]' field order.
pub const KEYS: [&str; 10] = [
    "masterVolume",
    "engineVolume",
    "turboVolume",
    "transmissionVolume",
    "gearVolume",
    "blowoffVolume",
    "backfireVolume",
    "ignitionVolume",
    "wheelVolume",
    "windVolume",
];

/// A car sound's volumes: the master one over every event, and one per event group (linear gains, 1 leaves the bank's
/// level).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub engine: f32,
    pub turbo: f32,
    pub transmission: f32,
    pub gear: f32,
    pub blowoff: f32,
    pub backfire: f32,
    pub ignition: f32,
    pub wheel: f32,
    pub wind: f32,
}

impl Default for Volumes {
    fn default() -> Volumes {
        Volumes::from_array([1.0; 10])
    }
}

impl Volumes {
    fn from_array(v: [f32; 10]) -> Volumes {
        let [master, engine, turbo, transmission, gear, blowoff, backfire, ignition, wheel, wind] = v;
        Volumes { master, engine, turbo, transmission, gear, blowoff, backfire, ignition, wheel, wind }
    }

    fn array(&self) -> [f32; 10] {
        let Volumes { master, engine, turbo, transmission, gear, blowoff, backfire, ignition, wheel, wind } = *self;
        [master, engine, turbo, transmission, gear, blowoff, backfire, ignition, wheel, wind]
    }

    /// The command line's words for them (`--car-volumes`): the ten values in [`KEYS`]' order, comma-separated.
    pub fn to_arg(&self) -> String {
        self.array().map(|v| v.to_string()).join(",")
    }

    /// The values of [`Volumes::to_arg`]; none unless there are ten.
    pub fn from_arg(text: &str) -> Option<Volumes> {
        let values: Vec<f32> = text.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
        Some(Volumes::from_array(values.try_into().ok()?))
    }
}

/// One car slot's section.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Slot {
    /// `bankName`: the bank's name, when it names one.
    pub bank: Option<String>,
    pub volumes: Volumes,
}

/// Slot `slot`'s section of the ini `text` (`[Car05]` for 5; `[Car5]` reads too), when it has one. A volume that is
/// missing, not a number or negative is 1.
pub fn slot(text: &str, slot: u32) -> Option<Slot> {
    let sections = ini::parse(text).ok()?;
    let section = sections.iter().find(|s| {
        let digits = s.name.get(..3).filter(|p| p.eq_ignore_ascii_case("car")).and(s.name.get(3..));
        digits.and_then(|d| d.parse::<u32>().ok()) == Some(slot)
    })?;
    let bank = section.get("bankName").map(str::trim).filter(|b| !b.is_empty()).map(str::to_owned);
    let volume = |key| {
        section
            .get(key)
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(1.0)
    };
    Some(Slot { bank, volumes: Volumes::from_array(KEYS.map(volume)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A player's edit of NGP's sample: spaces around `=`, volumes on some slots only.
    const EDITED: &str =
        "[Car00]\nbackfireVolume = 0\nbankName = Clio_Williams_B\nmasterVolume = 0.58\nwindVolume = 0.2\n\n\
                          [car05]\nbankName=Audi_Sport_Quattro_S1\ngearVolume=2\nengineVolume=1.3\n";

    #[test]
    fn a_slot_reads_its_bank_and_volumes() {
        let slot = slot(EDITED, 0).unwrap();
        assert_eq!(slot.bank.as_deref(), Some("Clio_Williams_B"));
        assert_eq!((slot.volumes.master, slot.volumes.backfire, slot.volumes.wind), (0.58, 0.0, 0.2));
        assert_eq!((slot.volumes.engine, slot.volumes.gear, slot.volumes.wheel), (1.0, 1.0, 1.0));
    }

    #[test]
    fn the_section_name_matches_the_slot_without_case_or_padding() {
        let slot = slot(EDITED, 5).unwrap();
        assert_eq!(slot.bank.as_deref(), Some("Audi_Sport_Quattro_S1"));
        assert_eq!((slot.volumes.engine, slot.volumes.gear), (1.3, 2.0));
        assert_eq!(super::slot("[Car5]\nbankName=x\n", 5).and_then(|s| s.bank).as_deref(), Some("x"));
        assert_eq!(super::slot(EDITED, 6), None);
        assert_eq!(super::slot("[Settings]\nenableFMOD=true\n[Cars]\n[Car]\n", 0), None);
    }

    /// NGP's `AudioFMOD.sample.ini`: every slot empty, master 1.
    #[test]
    fn the_sample_names_no_bank_and_changes_no_volume() {
        let sample = "\n[Settings]\nenableFMOD=true\n\n[Car05]\nbankName=\nmasterVolume=1\n";
        assert_eq!(slot(sample, 5), Some(Slot::default()));
    }

    #[test]
    fn a_bad_volume_is_one() {
        let slot = slot("[Car05]\nmasterVolume=loud\nengineVolume=-2\nturboVolume=\ngearVolume=nan\n", 5).unwrap();
        assert_eq!(slot.volumes, Volumes::default());
    }

    #[test]
    fn volumes_go_through_the_command_line() {
        let volumes = slot(EDITED, 5).unwrap().volumes;
        assert_eq!(Volumes::from_arg(&volumes.to_arg()), Some(volumes));
        assert_eq!(Volumes::from_arg("1,2,3"), None);
        assert_eq!(Volumes::from_arg("1,1,1,1,1,1,1,1,1,x"), None);
    }
}

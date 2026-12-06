//! The air's constants for our lighting ([`air`], [`sun_strength`], [`MIST_SKY`]): the base scattering the froxel
//! volume ([`crate::volumetrics`]) floors its density at and how strongly the sun lights it.

use crate::atmosphere::Atmosphere;

/// The share of the sky's light the mist scatters (`MIST_SKY` in `sky_lut.wgsl`): under a clear sky, and as the
/// whole fog.
pub(crate) const MIST_SKY: [f32; 2] = [0.55, 1.0];
/// The sun's true elevation, degrees, over which the march fades in after sunrise.
const RISEN: [f32; 2] = [0.0, 4.0];

/// The air's scattering outside `UseFog`, as a share of the fog's for the section's range (ours: a
/// faint haze).
const CLEAR_AIR: f32 = 0.2;
/// The same under `UseFog` in a rain section, whose fog stands for the rain's spray and mist (ours: drops are
/// millimetres and scatter far less than fog's, heavy rain still seeing about 2 km).
const RAIN_AIR: f32 = 0.1;

/// The air's scattering per metre (ours): under `UseFog` one over the fog's range, [`RAIN_AIR`] of that in a rain
/// section, else [`CLEAR_AIR`] of it. Our fog off clears the section's fog here too, never above the section's own
/// air, as it does the mist (`height_fog::mist`). The volume's density floor.
pub(crate) fn air(atmosphere: &Atmosphere) -> f32 {
    let fog = 1.0 / (atmosphere.fog_end - atmosphere.fog_start).max(10.0);
    let rain = atmosphere.section.as_deref().is_some_and(|s| s.contains("rain") && !s.contains("norain"));
    let section = match (atmosphere.use_fog, rain) {
        (false, _) => CLEAR_AIR * fog,
        (true, true) => RAIN_AIR * fog,
        (true, false) => fog,
    };
    if atmosphere.fog == Some(crate::atmosphere::Fog::Off) {
        section.min(CLEAR_AIR * fog)
    } else {
        section
    }
}

/// How strongly the sun marches (0 to 1): by day under a sky that is not overcast ([`Atmosphere::overcast`]), fading in
/// over [`RISEN`] past sunrise. `None` at night, under an overcast sky, or with the sun still down: the lamps' beams
/// draw instead, or the map is cleared.
pub(crate) fn sun_strength(atmosphere: &Atmosphere) -> Option<f32> {
    if atmosphere.night || atmosphere.overcast() {
        return None;
    }
    let elevation = atmosphere.sun_elevation.unwrap_or_else(|| (-atmosphere.sun_direction.y).asin().to_degrees());
    let strength = ((elevation - RISEN[0]) / (RISEN[1] - RISEN[0])).clamp(0.0, 1.0);
    (strength > 0.0).then_some(strength)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_marches_by_day() {
        let day = Atmosphere { sun_elevation: Some(10.0), ..Default::default() };
        assert_eq!(sun_strength(&day), Some(1.0));
        // Low over the horizon it fades in; at night or under an overcast sky, none.
        let low = Atmosphere { sun_elevation: Some(2.0), ..day.clone() };
        assert!((sun_strength(&low).unwrap() - 0.5).abs() < 1e-4);
        assert!(sun_strength(&Atmosphere { night: true, ..day.clone() }).is_none());
        let overcast = Atmosphere { section: Some("45O_N_lightrain_heavycloud".into()), ..day };
        assert!(sun_strength(&overcast).is_none());
    }

    #[test]
    fn rain_scatters_the_lamps_less_than_fog_of_its_range() {
        let section = |name: &str| Atmosphere {
            section: Some(name.into()),
            use_fog: true,
            fog_start: -100.0,
            fog_end: 300.0,
            ..Default::default()
        };
        assert_eq!(air(&section("45O_N_lightfog_heavycloud")), 1.0 / 400.0);
        assert_eq!(air(&section("45O_N_heavyrain_heavycloud")), RAIN_AIR / 400.0);
        assert_eq!(air(&section("45O_N_norain_lightcloud")), 1.0 / 400.0);
        assert_eq!(air(&Atmosphere { use_fog: false, ..section("45O_N_heavyrain_heavycloud") }), CLEAR_AIR / 400.0);
    }

    #[test]
    fn our_fog_off_clears_the_section_s_fog() {
        let fogged = Atmosphere {
            section: Some("126O_E_lightfog_heavycloud".into()),
            use_fog: true,
            fog_start: -100.0,
            fog_end: 300.0,
            ..Default::default()
        };
        assert_eq!(air(&Atmosphere { fog: Some(crate::atmosphere::Fog::Off), ..fogged.clone() }), CLEAR_AIR / 400.0);
        assert_eq!(air(&fogged), 1.0 / 400.0);
    }
}

//! The air's constants for our lighting ([`sun_strength`], [`MIST_SKY`]): how strongly the sun lights the froxel
//! volume ([`crate::volumetrics`]) and the mist's share of the sky's light. The volume's clear air is the aerial
//! table's own ([`crate::skylight::air_extinction`]); there is no floor of ours.

use crate::atmosphere::Atmosphere;

/// The share of the sky's light the mist scatters (`MIST_SKY` in `sky_lut.wgsl`): under a clear sky, and as the
/// whole fog.
pub(crate) const MIST_SKY: [f32; 2] = [0.55, 1.0];
/// The sun's true elevation, degrees, over which the march fades in after sunrise.
const RISEN: [f32; 2] = [0.0, 4.0];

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
}

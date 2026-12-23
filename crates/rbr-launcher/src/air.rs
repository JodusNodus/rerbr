//! The air's and the road's temperature on a stage (ours; the game has none): an estimate from the stage's place and
//! date (`time_of_day::site`), the hour and the clouds, for the physical car's tyres, brakes and cooling
//! (`rbr-standalone --air-temp`, `--road-temp`).

use rbr_render::relight::solar;

use crate::time_of_day::Site;

/// The warmest day of the year in the north and in the south, and the warmest hour of the day.
const WARMEST_DAY: [f32; 2] = [205.0, 22.0];
const WARMEST_HOUR: f32 = 15.0;
/// The share of the day's range left under heavy cloud (a guess).
const CLOUDED: f32 = 0.5;
/// The warmest air over a snow stage, °C: its road stays hard (a guess).
const SNOW_MOST: f32 = -2.0;

/// A sunlit road's temperature over the air's per sine of the sun's height, °C, and the share of the sun's heat heavy
/// cloud leaves. SHRP's pavement model has the hottest surface over the hottest air by -0.00618 lat² + 0.2289 lat +
/// 24.4 °C at latitude `lat` (Huber 1994, as FHWA/TX-02/1710-1 eq. 1 gives it): 22.2 at 45°, where June's noon sun
/// gives 22.7 here, 15.9 at 60° (19.6 here). An overcast sky passes a quarter of a clear one's radiation (Kasten &
/// Czeplak, Solar Energy 24 (1980) 177). No sun, the road is at the air's.
const SUNLIT: f32 = 24.4;
const OVERCAST: f32 = 0.25;

/// The climate of each place `rbr_render::relight::site` gives: latitude and longitude; the year's mean temperature,
/// half its swing from winter to summer and the day's mean range, °C. Fitted to the monthly normals of 2001 to 2025
/// (NASA POWER climatology, MERRA-2 `T2M` and `T2M_RANGE`; retrieved 2026-12-23) with the warmest day fixed: within
/// 2.5 °C of every month but Mexico's (3.3).
const CLIMATES: [((f32, f32), [f32; 3]); 44] = [
    ((-31.4, -64.2), [16.8, 6.4, 14.9]), // AR
    ((47.3, 13.3), [5.4, 10.1, 9.4]),    // AT
    ((-32.0, 116.0), [17.7, 7.3, 13.4]), // AU
    ((50.4, 5.5), [9.3, 8.6, 8.0]),      // BE
    ((-23.5, -46.6), [19.6, 3.1, 10.5]), // BR
    ((46.0, -75.0), [4.0, 16.1, 9.8]),   // CA
    ((46.8, 8.2), [7.5, 9.7, 7.9]),      // CH
    ((30.0, 110.0), [11.9, 10.5, 8.9]),  // CN
    ((34.9, 33.0), [20.0, 9.8, 9.2]),    // CY
    ((49.3, 17.6), [8.2, 11.5, 8.9]),    // CZ
    ((49.8, 6.9), [8.8, 9.3, 8.5]),      // DE
    ((58.4, 26.7), [5.3, 13.1, 6.2]),    // EE
    ((41.2, 1.0), [16.8, 7.6, 5.4]),     // ES
    ((62.2, 25.7), [3.7, 13.4, 6.1]),    // FI
    ((46.0, 5.0), [11.4, 9.9, 10.1]),    // FR
    ((52.5, -3.5), [8.7, 5.7, 5.9]),     // GB
    ((38.5, 22.5), [15.6, 10.2, 9.0]),   // GR
    ((47.5, 19.0), [10.8, 12.1, 10.0]),  // HU
    ((54.0, -7.5), [8.9, 5.4, 6.4]),     // IE
    ((44.0, 10.5), [12.4, 9.7, 8.5]),    // IT
    ((35.0, 137.0), [15.4, 11.0, 7.8]),  // JP
    ((-0.7, 36.4), [15.6, 1.1, 11.6]),   // KE
    ((33.9, 35.7), [19.0, 7.5, 6.6]),    // LB
    ((55.2, 23.9), [6.7, 11.8, 8.0]),    // LT
    ((57.0, 23.0), [6.7, 11.1, 6.6]),    // LV
    ((43.9, 7.3), [11.3, 9.7, 8.8]),     // MC
    ((-18.9, 47.5), [16.6, 3.5, 9.0]),   // MG
    ((21.0, -101.3), [17.3, 3.3, 15.2]), // MX
    ((52.0, 5.5), [10.1, 8.1, 8.2]),     // NL
    ((-37.8, 175.3), [14.4, 4.4, 6.7]),  // NZ
    ((53.8, 21.5), [7.3, 11.4, 7.8]),    // PL
    ((41.3, -8.0), [13.0, 7.7, 11.2]),   // PT
    ((45.8, 24.5), [9.8, 12.0, 10.3]),   // RO
    ((60.3, 13.0), [3.8, 11.1, 6.9]),    // SE
    ((46.1, 14.8), [9.6, 10.8, 9.3]),    // SI
    ((48.7, 19.7), [8.8, 12.0, 10.0]),   // SK
    ((43.9, 12.4), [14.6, 9.6, 6.5]),    // SM
    ((49.0, 31.0), [8.8, 14.0, 9.8]),    // UA
    ((45.0, -88.0), [6.6, 15.0, 10.0]),  // US
    ((61.0, 25.0), [4.4, 12.5, 6.9]),    // 1.02's arctic
    ((52.0, -3.5), [8.8, 5.8, 6.4]),     // 1.02's british
    ((46.0, 6.9), [3.3, 10.1, 9.1]),     // 1.02's Mont Blanc
    ((43.0, 143.0), [5.3, 14.3, 9.5]),   // 1.02's Hokkaido
    ((48.0, 8.0), [7.8, 9.4, 8.6]),      // no country known
];

/// The air's temperature, °C, at `site` at `minutes` past midnight (solar time), under heavy cloud (`clouded`) or not, on
/// a `snow` stage or not: the climate of the nearest place known.
pub fn temperature((latitude, longitude, day): Site, minutes: u32, clouded: bool, snow: bool) -> i32 {
    let apart = |(lat, lon): (f32, f32)| {
        let east = (lon - longitude + 540.0).rem_euclid(360.0) - 180.0;
        (lat - latitude).powi(2) + (east * latitude.to_radians().cos()).powi(2)
    };
    let nearest = CLIMATES.iter().min_by(|a, b| apart(a.0).total_cmp(&apart(b.0)));
    let [mean, swing, range] = nearest.expect("the table has places").1;
    let turn = |x: f32, period: f32| (std::f32::consts::TAU * x / period).cos();
    let warmest = WARMEST_DAY[usize::from(latitude < 0.0)];
    let range = if clouded { range * CLOUDED } else { range };
    let air =
        mean + swing * turn(day - warmest, 365.0) + 0.5 * range * turn(minutes as f32 / 60.0 - WARMEST_HOUR, 24.0);
    (if snow { air.min(SNOW_MOST) } else { air }).round() as i32
}

/// The road's temperature over the air's, °C, as [`temperature`] has the stage; a snow road is at the air's.
pub fn road_over_air((latitude, _, day): Site, minutes: u32, clouded: bool, snow: bool) -> i32 {
    let height = solar(latitude, day, minutes as f32 / 60.0).0.max(0.0).to_radians().sin();
    let sun = if clouded { OVERCAST } else { 1.0 };
    (if snow { 0.0 } else { SUNLIT * height * sun }).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_render::relight::site;

    #[test]
    fn the_air_follows_the_place_the_season_the_hour_and_the_weather() {
        let noon = 12 * 60;
        let at = |country, name| site(0, None, Some(country), name, false);
        let july = |country| temperature(at(country, "Summer"), noon, false, false);
        // June's solstice: Finland mild, Greece hot; the seasons turn over south of the equator.
        assert_eq!((july("FI"), july("GR")), (17, 27));
        assert!(temperature(at("AU", "Winter"), noon, false, false) < july("AU") - 10);
        // Cooler at night, and cloud takes from the day and gives to the night.
        let greece = at("GR", "Summer");
        let night = temperature(greece, 3 * 60, false, false);
        assert!(night < july("GR") - 5, "{night}");
        assert!(temperature(greece, noon, true, false) < july("GR"));
        assert!(temperature(greece, 3 * 60, true, false) > night);
        // 1.02's arctic in February, and a snow stage in a mild place.
        assert_eq!(temperature(site(10, None, None, "", true), noon, false, true), -5);
        assert_eq!(temperature(site(0, None, Some("MC"), "", true), noon, false, true), -2);
    }

    #[test]
    fn the_sun_heats_the_road_and_clouds_and_night_do_not() {
        let noon = 12 * 60;
        let summer = site(0, None, None, "Summer", false);
        assert_eq!(road_over_air(summer, noon, false, false), 22);
        assert_eq!(road_over_air(summer, noon, true, false), 6);
        assert_eq!(road_over_air(summer, 0, false, false), 0);
        assert_eq!(road_over_air(summer, noon, false, true), 0);
        let winter = site(0, None, None, "Winter", false);
        assert!(road_over_air(winter, noon, false, false) < 14);
    }
}

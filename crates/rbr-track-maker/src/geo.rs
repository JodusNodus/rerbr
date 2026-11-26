//! WGS84 coordinates, Belgian Lambert 2008 and Web Mercator tiles.

const SEMI_MAJOR_AXIS: f64 = 6_378_137.0;
const INVERSE_FLATTENING: f64 = 298.257_222_101;
const FALSE_EASTING: f64 = 649_328.0;
const FALSE_NORTHING: f64 = 665_262.0;
const STANDARD_PARALLEL_1: f64 = 49.0_f64.to_radians() + 50.0 / 60.0 * std::f64::consts::PI / 180.0;
const STANDARD_PARALLEL_2: f64 = 51.0_f64.to_radians() + 10.0 / 60.0 * std::f64::consts::PI / 180.0;
const LATITUDE_OF_ORIGIN: f64 =
    50.0_f64.to_radians() + 47.0 / 60.0 * std::f64::consts::PI / 180.0 + 52.134 / 3600.0 * std::f64::consts::PI / 180.0;
const CENTRAL_MERIDIAN: f64 =
    4.0_f64.to_radians() + 21.0 / 60.0 * std::f64::consts::PI / 180.0 + 33.177 / 3600.0 * std::f64::consts::PI / 180.0;
const WEB_MERCATOR_MAX_LATITUDE: f64 = 85.051_128_779_806_6;

fn eccentricity() -> f64 {
    let flattening = 1.0 / INVERSE_FLATTENING;
    (flattening * (2.0 - flattening)).sqrt()
}

fn lcc_constants() -> (f64, f64, f64) {
    let eccentricity = eccentricity();
    let m = |latitude: f64| latitude.cos() / (1.0 - eccentricity.powi(2) * latitude.sin().powi(2)).sqrt();
    let t = |latitude: f64| {
        let sine = latitude.sin();
        (std::f64::consts::FRAC_PI_4 - latitude / 2.0).tan()
            / ((1.0 - eccentricity * sine) / (1.0 + eccentricity * sine)).powf(eccentricity / 2.0)
    };
    let t1 = t(STANDARD_PARALLEL_1);
    let t2 = t(STANDARD_PARALLEL_2);
    let n = (m(STANDARD_PARALLEL_1).ln() - m(STANDARD_PARALLEL_2).ln()) / (t1.ln() - t2.ln());
    let f = m(STANDARD_PARALLEL_1) / (n * t1.powf(n));
    let rho_origin = SEMI_MAJOR_AXIS * f * t(LATITUDE_OF_ORIGIN).powf(n);
    (n, f, rho_origin)
}

/// Project longitude and latitude in degrees to EPSG:3812 metres.
pub fn to_lambert(lon: f64, lat: f64) -> [f64; 2] {
    let longitude = lon.to_radians();
    let latitude = lat.to_radians();
    let eccentricity = eccentricity();
    let (n, f, rho_origin) = lcc_constants();
    let sine = latitude.sin();
    let t = (std::f64::consts::FRAC_PI_4 - latitude / 2.0).tan()
        / ((1.0 - eccentricity * sine) / (1.0 + eccentricity * sine)).powf(eccentricity / 2.0);
    let rho = SEMI_MAJOR_AXIS * f * t.powf(n);
    let theta = n * (longitude - CENTRAL_MERIDIAN);
    [FALSE_EASTING + rho * theta.sin(), FALSE_NORTHING + rho_origin - rho * theta.cos()]
}

/// Invert EPSG:3812 metres to longitude and latitude in degrees.
pub fn from_lambert(easting: f64, northing: f64) -> [f64; 2] {
    let eccentricity = eccentricity();
    let (n, f, rho_origin) = lcc_constants();
    let x = easting - FALSE_EASTING;
    let y = rho_origin - (northing - FALSE_NORTHING);
    let rho = n.signum() * x.hypot(y);
    let theta = x.atan2(y);
    let t = (rho / (SEMI_MAJOR_AXIS * f)).powf(1.0 / n);
    let mut latitude = std::f64::consts::FRAC_PI_2 - 2.0 * t.atan();
    for _ in 0..20 {
        let sine = latitude.sin();
        let next = std::f64::consts::FRAC_PI_2
            - 2.0 * (t * ((1.0 - eccentricity * sine) / (1.0 + eccentricity * sine)).powf(eccentricity / 2.0)).atan();
        if (next - latitude).abs() <= 1.0e-12 {
            latitude = next;
            break;
        }
        latitude = next;
    }
    let longitude = CENTRAL_MERIDIAN + theta / n;
    [longitude.to_degrees(), latitude.to_degrees()]
}

/// Return fractional XYZ Web Mercator tile coordinates.
pub fn tile_xy(lon: f64, lat: f64, zoom: u8) -> [f64; 2] {
    let scale = 2.0_f64.powi(i32::from(zoom));
    let latitude = lat.clamp(-WEB_MERCATOR_MAX_LATITUDE, WEB_MERCATOR_MAX_LATITUDE);
    let sine = latitude.to_radians().sin();
    [scale * (lon + 180.0) / 360.0, scale * (0.5 - ((1.0 + sine) / (1.0 - sine)).ln() / (4.0 * std::f64::consts::PI))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lambert_origin_maps_to_false_origin() {
        let origin = to_lambert(CENTRAL_MERIDIAN.to_degrees(), LATITUDE_OF_ORIGIN.to_degrees());
        assert!((origin[0] - FALSE_EASTING).abs() < 0.001);
        assert!((origin[1] - FALSE_NORTHING).abs() < 0.001);
    }

    #[test]
    fn lambert_round_trips_across_belgium() {
        for lon_step in 0..=8 {
            for lat_step in 0..=4 {
                let lon = 2.5 + f64::from(lon_step) * 0.5;
                let lat = 49.5 + f64::from(lat_step) * 0.5;
                let projected = to_lambert(lon, lat);
                let restored = from_lambert(projected[0], projected[1]);
                assert!((restored[0] - lon).abs() <= 1.0e-9, "longitude {lon}: {restored:?}");
                assert!((restored[1] - lat).abs() <= 1.0e-9, "latitude {lat}: {restored:?}");
                assert!(projected[0].is_finite() && projected[1].is_finite());
            }
        }
    }

    #[test]
    fn standard_parallels_have_unit_scale() {
        let eccentricity_squared = eccentricity().powi(2);
        let delta_lon = 1.0e-5_f64.to_radians();
        for latitude in [STANDARD_PARALLEL_1, STANDARD_PARALLEL_2] {
            let longitude = CENTRAL_MERIDIAN.to_degrees();
            let projected_a = to_lambert(longitude, latitude.to_degrees());
            let projected_b = to_lambert(longitude + delta_lon.to_degrees(), latitude.to_degrees());
            let projected_distance = (projected_b[0] - projected_a[0]).hypot(projected_b[1] - projected_a[1]);
            let prime_vertical_radius = SEMI_MAJOR_AXIS / (1.0 - eccentricity_squared * latitude.sin().powi(2)).sqrt();
            let ellipsoidal_distance = prime_vertical_radius * latitude.cos() * delta_lon;
            assert!((projected_distance / ellipsoidal_distance - 1.0).abs() < 1.0e-6);
        }
    }

    /// SPW's ArcGIS geometry service (`Utilities/Geometry/GeometryServer/project`, inSR 4326, outSR 3812), 2026-11-26.
    #[test]
    fn lambert_matches_spw_geometry_service() {
        let reference = [
            ([5.779_302_1, 50.404_931_1], [750_271.613_800, 622_525.462_806]),
            ([5.731_471_3, 50.382_266_4], [746_918.651_498, 619_940.983_966]),
            ([2.6, 51.0], [525_850.347_484, 689_216.196_394]),
            ([6.3, 49.6], [789_616.800_234, 533_863.849_860]),
        ];
        for ([lon, lat], expected) in reference {
            let [e, n] = to_lambert(lon, lat);
            assert!((e - expected[0]).abs() < 0.001 && (n - expected[1]).abs() < 0.001, "{lon} {lat}: {e} {n}");
        }
    }

    #[test]
    fn web_mercator_tiles_match_reference_points() {
        assert_eq!(tile_xy(0.0, 0.0, 0), [0.5, 0.5]);
        let chevron = tile_xy(5.753_354_5, 50.406_746_1, 6);
        assert_eq!((chevron[0].floor() as u32, chevron[1].floor() as u32), (33, 21));
    }
}

//! WGS84 and Belgian Lambert 2008 (EPSG:3812), for the map's OSM overlay: the cached Overpass answers hold
//! longitude and latitude, the map draws EPSG:3812 metres. A copy of `rbr_track_maker::geo`'s projection (the viewer
//! reads no track-maker code); the round trip is tested there and here.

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

/// Invert EPSG:3812 metres to longitude and latitude in degrees (kept beside the projection for its round trip).
#[allow(dead_code)]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chevron_maps_to_the_track_makers_metres() {
        // `rbr_track_maker::geo::to_lambert` gives the same pair (its own test pins the service's tiles).
        let [e, n] = to_lambert(5.75, 50.4);
        assert!((e - 748_199.26).abs() < 0.05 && (n - 621_937.65).abs() < 0.05, "{e} {n}");
        let [e, n] = to_lambert(5.72, 50.37);
        assert!((e - 746_127.94).abs() < 0.05 && (n - 618_561.82).abs() < 0.05, "{e} {n}");
    }

    #[test]
    fn lambert_round_trips_over_the_stage() {
        for (lon, lat) in [(5.70, 50.36), (5.75, 50.40), (5.80, 50.43)] {
            let [e, n] = to_lambert(lon, lat);
            let [lon2, lat2] = from_lambert(e, n);
            assert!((lon - lon2).abs() + (lat - lat2).abs() < 1e-9, "{lon} {lat}: {lon2} {lat2}");
        }
    }
}

//! WGS84 coordinates, Belgian Lambert 2008 and Web Mercator tiles.

const WEB_MERCATOR_MAX_LATITUDE: f64 = 85.051_128_779_806_6;

pub use rbr_stage_edits::lambert::{from_lambert, to_lambert};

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
    fn web_mercator_tiles_match_reference_points() {
        assert_eq!(tile_xy(0.0, 0.0, 0), [0.5, 0.5]);
        let chevron = tile_xy(5.753_354_5, 50.406_746_1, 6);
        assert_eq!((chevron[0].floor() as u32, chevron[1].floor() as u32), (33, 21));
    }
}

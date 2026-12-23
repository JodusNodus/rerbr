//! Temporary (haze investigation, not for merging): scales on the parts of the clear air's veil, read every frame from
//! the file `RBR_AIR_DIAG` names (`key value` lines), so that one loaded stage can be shot under each.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Diag {
    /// The air between the eye and the stage (scattering and extinction together), not the sky's or the light's.
    pub density: f32,
    /// Its in-scattered light alone, and its extinction alone.
    pub scatter: f32,
    pub extinction: f32,
    /// The aerosol's phase toward the sun: 1 the model's, 0 the same light spread evenly.
    pub forward: f32,
    /// The froxel volume's own sun lobe (`SUN_SHARE`).
    pub lobe: f32,
    /// The glare's light.
    pub glare: f32,
    /// The EV100 metered at (0: metered).
    pub ev: f32,
    /// The clear air's aerosol depth and haze reach, km, in place of the climate's (0: the climate's).
    pub aerosol: f32,
    pub reach: f32,
    /// The stage's share of the sky's light (0: the renderer's).
    pub ambient: f32,
    /// 1: the air's reach is the whole air's (the haze is what the aerosol and the air leave of it).
    pub whole: f32,
    /// 1: the volume lights the table's air with the table's light alone, the mist's share only over the mist past it.
    pub medium: f32,
    /// The day's ground haze (`height_fog::DAY_HAZE`).
    pub dayhaze: f32,
}

pub(crate) fn read() -> Diag {
    let mut d = Diag {
        density: 1.0,
        scatter: 1.0,
        extinction: 1.0,
        forward: 1.0,
        lobe: 1.0,
        glare: 1.0,
        ev: 0.0,
        aerosol: 0.0,
        reach: 0.0,
        ambient: 0.0,
        whole: 0.0,
        medium: 0.0,
        dayhaze: 1.0,
    };
    let Some(text) = std::env::var_os("RBR_AIR_DIAG").and_then(|p| std::fs::read_to_string(p).ok()) else { return d };
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(key), Some(Ok(value))) = (words.next(), words.next().map(str::parse::<f32>)) else { continue };
        match key {
            "density" => d.density = value,
            "scatter" => d.scatter = value,
            "extinction" => d.extinction = value,
            "forward" => d.forward = value,
            "lobe" => d.lobe = value,
            "glare" => d.glare = value,
            "ev" => d.ev = value,
            "aerosol" => d.aerosol = value,
            "reach" => d.reach = value,
            "ambient" => d.ambient = value,
            "whole" => d.whole = value,
            "medium" => d.medium = value,
            "dayhaze" => d.dayhaze = value,
            other => eprintln!("air diag: {other}?"),
        }
    }
    d
}

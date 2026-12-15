//! Assetto Corsa's material constants as the renderer's finish keys (`rbr_car_model::Finish`) and the specular alpha
//! baked into a diffuse texture. The mapping is in `notes/ac-cars.md` ("Car models"); this file is its pure part.
//!
//! What AC's shaders do with the constants (`ksPerPixel*`, AcTools' `Kn5Render` and the CSP shader SDK):
//! `colour = texel * (ksAmbient * ambient + ksDiffuse * sun * n.l)`, in gamma space (no linear light); the sun's highlight
//! `ksSpecular * pow(n.h, ksSpecularEXP)`; the sky reflection `fresnelC + (fresnelMaxLevel - fresnelC) * (1 - n.v)^fresnelEXP`
//! (`ksPerPixelReflection`, `...NM`, `...MultiMap`). `ksPerPixelMultiMap` scales them by `txMaps` per texel: red the
//! specular, green the exponent, blue the reflection.
use rbr_ac_tracks::assetto::kn5::Material;
use rbr_car_model::Finish;

/// What a material's lighting constants are: the survey's (`notes/ac-cars.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constants {
    pub ambient: f32,
    pub diffuse: f32,
    pub specular: f32,
    pub exponent: f32,
    /// `fresnelC`, `fresnelEXP`, `fresnelMaxLevel`; 0 for a shader without them.
    pub fresnel: [f32; 3],
}

impl Constants {
    pub fn of(material: &Material) -> Constants {
        Constants {
            ambient: material.property("ksAmbient", 0.4),
            diffuse: material.property("ksDiffuse", 0.5),
            specular: material.property("ksSpecular", 0.0),
            exponent: material.property("ksSpecularEXP", 1.0),
            fresnel: [
                material.property("fresnelC", 0.0),
                material.property("fresnelEXP", 1.0),
                material.property("fresnelMaxLevel", 0.0),
            ],
        }
    }
}

/// What a texel's `txMaps` says (each channel 0 to 1; 1 where the material has no map).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Maps {
    pub specular: f32,
    pub sharpness: f32,
    pub reflection: f32,
}

impl Maps {
    pub const NONE: Maps = Maps { specular: 1.0, sharpness: 1.0, reflection: 1.0 };
}

/// What the baked alpha carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gloss {
    /// Nothing: 255.
    Flat,
    /// The body paint's clear coat: the reflection map, scaled by the paint's Fresnel.
    Paint,
    /// A finish that mirrors the surroundings: the reflection map.
    Mirror,
    /// A finish with only the sun's highlight: the specular map times `ksSpecular`.
    Highlight,
}

/// The ambient and diffuse the converted textures are lit for: the constants most AC materials carry (0.4 and 0.5).
const REFERENCE_LIGHT: f32 = 0.9;
/// The Fresnel level from which a material mirrors the sky; below it only the sun's highlight is kept.
const MIRROR_LEVEL: f32 = 0.25;
/// `ksSpecular` below this is no highlight.
const MIN_SPECULAR: f32 = 0.05;
/// The Phong scale of an exterior highlight (the renderer takes 0.2 of it, `EXTERIOR_PHONG`).
const HIGHLIGHT_SCALE: f32 = 2.5;
/// The longest exponent kept (the renderer's lobe is `pow(r.l, power)`).
const MAX_POWER: f32 = 400.0;
/// Below this exponent the mirror is the renderer's soft cube.
const SOFT_EXPONENT: f32 = 60.0;
/// The paint's alpha per unit of the reflection map, before its Fresnel's share.
const PAINT_BASE: f32 = 0.5;

/// The share of the light a material's colour keeps against the reference, of 1: `(ksAmbient + ksDiffuse) / 0.9`.
/// AC multiplies the texel by it in gamma space, so the converted texel's bytes take it as they are.
pub fn brightness(c: &Constants) -> f32 {
    ((c.ambient + c.diffuse) / REFERENCE_LIGHT).clamp(0.0, 1.0)
}

/// How a material takes its alpha, and its finish (none for paint, which keeps the renderer's clear coat, and for a
/// material with neither a mirror nor a highlight). `interior`: a cabin part, whose finish the renderer lights with the
/// cabin's light.
pub fn finish(c: &Constants, paint: bool, interior: bool, slug: &str, sharpness: f32) -> (Gloss, Option<Finish>) {
    if paint {
        return (Gloss::Paint, None);
    }
    let [fresnel_c, fresnel_exp, fresnel_max] = c.fresnel;
    let power = (c.exponent * sharpness).clamp(1.0, MAX_POWER);
    let mirror = fresnel_max.max(fresnel_c) >= if interior { 0.01 } else { MIRROR_LEVEL };
    let make = |kind: &'static str, fresnel: [f32; 3], environment: Option<[f32; 4]>, scale: f32| Finish {
        slug: slug.to_owned(),
        kind,
        fresnel,
        environment,
        phong: [power, scale, 1.0, 1.0, 1.0],
        noise: None,
        specular: (kind == "exterior").then_some(1.0),
        carbon: None,
    };
    if mirror {
        let blur = if power < SOFT_EXPONENT { 1.0 } else { 0.0 };
        let fresnel = [fresnel_c, fresnel_max.max(fresnel_c), fresnel_exp.max(0.1)];
        let kind = if interior { "plain" } else { "exterior" };
        let scale = if interior { c.specular.min(2.0) } else { HIGHLIGHT_SCALE };
        (Gloss::Mirror, Some(make(kind, fresnel, Some([1.0, 1.0, 1.0, blur]), scale)))
    } else if c.specular >= MIN_SPECULAR && !interior {
        (Gloss::Highlight, Some(make("exterior", [0.0, 0.0, 1.0], None, HIGHLIGHT_SCALE)))
    } else {
        (Gloss::Flat, None)
    }
}

/// The alpha of a texel, 0 to 255.
pub fn alpha(gloss: Gloss, c: &Constants, maps: Maps) -> u8 {
    let a = match gloss {
        Gloss::Flat => 1.0,
        Gloss::Paint => maps.reflection * (PAINT_BASE + c.fresnel[2]),
        Gloss::Mirror => maps.reflection,
        Gloss::Highlight => maps.specular * c.specular.min(1.0),
    };
    (a.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constants(ambient: f32, diffuse: f32, specular: f32, exponent: f32, fresnel: [f32; 3]) -> Constants {
        Constants { ambient, diffuse, specular, exponent, fresnel }
    }

    #[test]
    fn brightness_is_against_the_reference_light() {
        assert_eq!(brightness(&constants(0.4, 0.5, 0.0, 1.0, [0.0; 3])), 1.0);
        assert!((brightness(&constants(0.1, 0.08, 0.0, 1.0, [0.0; 3])) - 0.2).abs() < 1e-6);
        assert_eq!(brightness(&constants(0.6, 0.6, 0.0, 1.0, [0.0; 3])), 1.0);
        assert_eq!(brightness(&constants(0.0, 0.0, 0.0, 0.0, [0.0; 3])), 0.0);
    }

    #[test]
    fn chrome_mirrors_and_rubber_does_not() {
        let chrome = constants(0.2, 0.2, 1.0, 100.0, [0.5, 3.0, 0.8]);
        let (gloss, made) = finish(&chrome, false, false, "m1", 1.0);
        let made = made.unwrap();
        assert_eq!(gloss, Gloss::Mirror);
        assert_eq!((made.kind, made.fresnel, made.specular), ("exterior", [0.5, 0.8, 3.0], Some(1.0)));
        assert_eq!(made.environment, Some([1.0, 1.0, 1.0, 0.0]));
        assert_eq!(made.phong[0], 100.0);
        let rubber = constants(0.1, 0.1, 0.1, 150.0, [0.05, 3.0, 0.02]);
        let (gloss, made) = finish(&rubber, false, false, "m2", 1.0);
        assert_eq!(gloss, Gloss::Highlight);
        let made = made.unwrap();
        assert!(made.environment.is_none());
        assert_eq!(made.fresnel, [0.0, 0.0, 1.0]);
        let dead = constants(0.0, 0.0, 0.0, 0.0, [0.0; 3]);
        assert_eq!(finish(&dead, false, false, "m3", 1.0), (Gloss::Flat, None));
    }

    #[test]
    fn the_cabin_takes_the_interior_kind_and_every_mirror() {
        let plastic = constants(0.2, 0.15, 0.15, 100.0, [0.01, 3.0, 0.025]);
        let (gloss, made) = finish(&plastic, false, true, "m4", 0.5);
        let made = made.unwrap();
        assert_eq!((gloss, made.kind, made.specular), (Gloss::Mirror, "plain", None));
        assert_eq!(made.phong[0], 50.0);
        // A soft exponent is the soft cube.
        let foam = constants(0.2, 0.1, 0.01, 8.0, [0.1, 2.0, 0.5]);
        assert_eq!(finish(&foam, false, true, "m5", 1.0).1.unwrap().environment, Some([1.0, 1.0, 1.0, 1.0]));
        // No Fresnel and no highlight in the cabin: nothing.
        let seat = constants(0.1, 0.1, 0.3, 100.0, [0.0; 3]);
        assert_eq!(finish(&seat, false, true, "m6", 1.0), (Gloss::Flat, None));
    }

    #[test]
    fn paint_keeps_the_clear_coat_and_scales_it_by_the_map() {
        let paint = constants(0.4, 0.35, 0.8, 80.0, [0.05, 4.0, 0.2]);
        assert_eq!(finish(&paint, true, false, "m7", 1.0), (Gloss::Paint, None));
        let full = alpha(Gloss::Paint, &paint, Maps::NONE);
        let half = alpha(Gloss::Paint, &paint, Maps { reflection: 0.5, ..Maps::NONE });
        assert_eq!(full, (0.7f32 * 255.0).round() as u8);
        assert!(half < full && half > full / 3);
        assert_eq!(alpha(Gloss::Paint, &constants(0.4, 0.35, 0.8, 80.0, [0.0, 1.0, 1.0]), Maps::NONE), 255);
    }

    #[test]
    fn the_alpha_follows_the_map_channel_of_its_gloss() {
        let c = constants(0.4, 0.4, 0.5, 100.0, [0.1, 3.0, 0.5]);
        let maps = Maps { specular: 0.8, sharpness: 0.3, reflection: 0.6 };
        assert_eq!(alpha(Gloss::Flat, &c, maps), 255);
        assert_eq!(alpha(Gloss::Mirror, &c, maps), 153);
        assert_eq!(alpha(Gloss::Highlight, &c, maps), 102);
    }
}

//! What the ground under a wheel is made of, by its surface id.

use std::sync::LazyLock;

use rbr_formats::lsp_keys::{Class, KEYS};

/// The kind of ground a wheel throws from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// Bushes, trees, rocks, walls: nothing thrown.
    #[default]
    None,
    Gravel,
    Dirt,
    Grass,
    Tarmac,
    Snow,
    Water,
}

/// A surface as the spray sees it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Material {
    pub kind: Kind,
    /// 0 dry, 0.5 damp, 1 wet.
    pub wet: f32,
    /// How much loose stuff lies on it, 0 to 1: deeper gravel, softer dirt, gravel on tarmac.
    pub loose: f32,
}

/// [`Material`] by the exe's `MaterialManager` name (`Gravel_Coarse_Shallow_Wet`, `BR2_Dirt_Hard_Damp`, ...).
pub fn by_name(name: &str) -> Material {
    let name = name.trim_start_matches("US2_").trim_start_matches("BR2_");
    let has = |part: &str| name.contains(part);
    let wet = if has("_Wet") {
        1.0
    } else if has("_Damp") {
        0.5
    } else {
        0.0
    };
    let pick = |pairs: &[(&str, f32)], default: f32| pairs.iter().find(|(p, _)| has(p)).map_or(default, |&(_, v)| v);
    let (kind, loose) = if name.starts_with("Gravel_") {
        (Kind::Gravel, pick(&[("_Deeper", 1.0), ("_Deep", 0.8), ("_Shallow", 0.15)], 0.6))
    } else if name.starts_with("Dirt_") {
        (Kind::Dirt, pick(&[("_Soft", 0.9), ("_Medium", 0.6)], 0.4))
    } else if name.starts_with("Rough_") {
        (Kind::Dirt, 0.5)
    } else if name.starts_with("Grass_") {
        (Kind::Grass, pick(&[("_Soft", 0.6), ("_Medium", 0.45)], 0.3))
    } else if name.starts_with("Tarmac_") {
        (Kind::Tarmac, pick(&[("_Covered", 0.5), ("_Sprinkled", 0.1)], 0.0))
    } else if name.starts_with("SnowOn") || name == "Snowwall_Bottom" {
        (Kind::Snow, pick(&[("_Deep", 1.0), ("_Medium", 0.7)], 0.4))
    } else if name == "Water_Surface" {
        (Kind::Water, 0.0)
    } else {
        (Kind::None, 0.0)
    };
    let wet = if kind == Kind::Water { 1.0 } else { wet };
    Material { kind, wet, loose }
}

static MATERIALS: LazyLock<[Material; 256]> = LazyLock::new(|| {
    let mut by_id = [Material::default(); 256];
    for key in KEYS.iter().filter(|k| k.class == Class::MaterialManager) {
        if let Some(m) = by_id.get_mut(key.offset as usize) {
            *m = by_name(key.key);
        }
    }
    by_id
});

/// The material of surface id `id`: [`Kind::None`] for an id the exe's table lacks.
pub fn material(id: u32) -> Material {
    MATERIALS.get(id as usize).copied().unwrap_or_default()
}

pub fn smoothstep([from, to]: [f32; 2], x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materials_by_name() {
        let m = by_name("BR2_Gravel_Coarse_Deep_Wet");
        assert_eq!((m.kind, m.wet, m.loose), (Kind::Gravel, 1.0, 0.8));
        assert_eq!(by_name("Dirt_Hard_Damp").wet, 0.5);
        assert_eq!(by_name("Tarmac_Fine_Clean_Dry").loose, 0.0);
        assert_eq!(by_name("Tarmac_Medium_Covered_Wet").loose, 0.5);
        assert_eq!(by_name("SnowOnIce_Deep").kind, Kind::Snow);
        assert_eq!(
            by_name("Snowwall_Bottom").kind,
            Kind::Snow,
            "the ground along the snow walls, most of a snow drive"
        );
        assert_eq!(by_name("Water_Surface").wet, 1.0);
        assert_eq!(by_name("Tree_Large").kind, Kind::None);
        assert!(MATERIALS.iter().any(|m| m.kind == Kind::Gravel && m.wet == 1.0), "the exe's table names wet gravel");
    }
}

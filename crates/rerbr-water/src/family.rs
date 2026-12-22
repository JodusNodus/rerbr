//! A road material's records by wetness: `<Surface>_Dry`, `_Damp` and `_Wet` in the material table
//! (`rbr_formats::world::MATERIALS`, NGP's stage table), the three ids of one surface.

use std::sync::LazyLock;

use rbr_formats::world::{material, TAGS};

/// The kind of road a family is: what water does on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Tarmac: a film over the texture, puddles in its hollows.
    Hard,
    /// Gravel and dirt: the water soaks in, stands in ruts and potholes.
    Loose,
}

/// One road surface's three records.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Family {
    pub kind: Kind,
    /// The dry, damp and wet material ids.
    pub ids: [u32; 3],
    /// Their `WaterFactor`s, rising.
    pub water: [f32; 3],
}

impl Family {
    /// The two records the wetness `w` (0 dry to 1 wet, the map's [`crate::Water::wetness`]) falls between and their
    /// weights (summing to 1): piecewise linear over the records' water factors, held at the ends.
    pub fn at(&self, w: f32) -> [(u32, f32); 2] {
        let [d, m, x] = self.water;
        let [dry, damp, wet] = self.ids;
        if w <= d {
            [(dry, 1.0), (damp, 0.0)]
        } else if w <= m {
            let t = (w - d) / (m - d);
            [(dry, 1.0 - t), (damp, t)]
        } else if w < x {
            let t = (w - m) / (x - m);
            [(damp, 1.0 - t), (wet, t)]
        } else {
            [(damp, 0.0), (wet, 1.0)]
        }
    }
}

/// Each material id's family, by its name in the table.
static FAMILIES: LazyLock<Vec<Option<Family>>> = LazyLock::new(|| {
    let id_of = |name: &str| (0..TAGS).find(|&id| material(id).name == name);
    (0..TAGS)
        .map(|id| {
            let name = material(id).name;
            let stem = ["_Dry", "_Damp", "_Wet"].iter().find_map(|s| name.strip_suffix(s))?;
            let bare = stem.trim_start_matches("US2_").trim_start_matches("BR2_");
            let kind = if bare.starts_with("Tarmac_") {
                Kind::Hard
            } else if bare.starts_with("Gravel_") || bare.starts_with("Dirt_") {
                Kind::Loose
            } else {
                return None;
            };
            let ids = [id_of(&format!("{stem}_Dry"))?, id_of(&format!("{stem}_Damp"))?, id_of(&format!("{stem}_Wet"))?];
            let water = ids.map(|id| material(id).water_factor());
            (water[0] < water[1] && water[1] < water[2]).then_some(Family { kind, ids, water })
        })
        .collect()
});

/// The road family material `tag` belongs to; `None` for a surface that is not a road (grass, snow, scenery) or
/// whose three records are not all in the table.
pub fn family(tag: u32) -> Option<&'static Family> {
    FAMILIES.get(tag as usize)?.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_retail_road_surface_has_its_three_records() {
        let roads: Vec<_> = (0..TAGS).filter_map(family).collect();
        assert!(roads.iter().any(|f| f.kind == Kind::Hard) && roads.iter().any(|f| f.kind == Kind::Loose));
        for f in &roads {
            for (i, id) in f.ids.iter().enumerate() {
                assert_eq!(family(*id), Some(*f), "{} is in its own family", material(*id).name);
                assert!(material(*id).name.ends_with(["_Dry", "_Damp", "_Wet"][i]));
            }
        }
        assert!((0..TAGS).filter(|&t| material(t).name.starts_with("Grass_")).all(|t| family(t).is_none()));
    }

    #[test]
    fn the_weights_are_whole_at_each_record_and_sum_to_one_between() {
        let f = (0..TAGS).find_map(family).expect("a road family");
        assert_eq!(f.at(0.0), [(f.ids[0], 1.0), (f.ids[1], 0.0)]);
        assert_eq!(f.at(f.water[1])[1], (f.ids[1], 1.0));
        assert_eq!(f.at(1.0), [(f.ids[1], 0.0), (f.ids[2], 1.0)]);
        for w in [0.1, 0.3, 0.6, 0.9] {
            let [(_, a), (_, b)] = f.at(w);
            assert!((a + b - 1.0).abs() < 1e-6 && (0.0..=1.0).contains(&a));
        }
    }
}

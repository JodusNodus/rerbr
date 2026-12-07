//! The people a BTB stage author placed as scenery objects. A person is one
//! visible object placement whose mesh is about as tall and narrow as someone
//! standing. The material name words come from a survey of 159 stages
//! (`examples/people_survey.rs`).

use crate::scene::place_point;

/// What a placed person is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Spectator,
    Marshal,
    Photographer,
}

/// One standing person an author placed as a scenery object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Person {
    /// Index into `Scene::objects`.
    pub object: usize,
    /// Index into that object's `placements`.
    pub placement: usize,
    pub role: Role,
    /// The feet, in the scene's frame (y up).
    pub position: [f32; 3],
    /// Metres from the nearest driveline point, measured on x and z only.
    pub road: f32,
}

/// The role a material's names give, or `None` when they do not name people.
/// `text` is the material name and its diffuse texture's file name.
pub fn role(text: &str) -> Option<Role> {
    let text = text.to_lowercase();
    if ["fence", "shadow", "varjo", "sombra"].iter().any(|w| text.contains(w)) {
        return None;
    }
    if ["marshal", "comisari", "guardia", "jarkkari"].iter().any(|w| text.contains(w)) {
        return Some(Role::Marshal);
    }
    if ["kuvaaj", "fotograf"].iter().any(|w| text.contains(w)) {
        return Some(Role::Photographer);
    }
    if [
        "people", "lidi", "specta", "espect", "crowd", "publico", "gente", "katsoj", "yleis", "inimes", "zuschau",
        "kibic", "divak", "ziurov", "henkilo", "moteros", "parejita",
    ]
    .iter()
    .any(|w| text.contains(w))
    {
        return Some(Role::Spectator);
    }
    None
}

/// The feet of a mesh placed by `placement`, if it stands as one person: `None` otherwise.
pub fn stands(positions: &[[f32; 3]], placement: &[f32; 16]) -> Option<[f32; 3]> {
    if positions.is_empty() {
        return None;
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in positions {
        let q = place_point(placement, *p);
        if !q[0].is_finite() || !q[1].is_finite() || !q[2].is_finite() {
            return None;
        }
        for c in 0..3 {
            min[c] = min[c].min(q[c]);
            max[c] = max[c].max(q[c]);
        }
    }
    let height = max[1] - min[1];
    let wide = (max[0] - min[0]).max(max[2] - min[2]);
    if !(1.2..=2.3).contains(&height) || wide > 1.3 {
        return None;
    }
    Some([(min[0] + max[0]) / 2.0, min[1], (min[2] + max[2]) / 2.0])
}

/// Every single standing person of the scene, nearest the road first.
pub fn find(scene: &crate::scene::Scene) -> Vec<Person> {
    let mut people = Vec::new();
    for (object, o) in scene.objects.iter().enumerate() {
        if !o.visible {
            continue;
        }
        let mesh = &scene.meshes[o.mesh];
        let Some(material) = mesh.material.map(|m| &scene.materials[m]) else { continue };
        let text = format!("{} {}", material.name, material.diffuse.as_deref().unwrap_or(""));
        let Some(role) = role(&text) else { continue };
        for (placement, m) in o.placements.iter().enumerate() {
            let Some(position) = stands(&mesh.positions, m) else { continue };
            let mut road = f32::INFINITY;
            for d in &scene.driveline {
                let dx = position[0] - d[0];
                let dz = position[2] - d[2];
                road = road.min((dx * dx + dz * dz).sqrt());
            }
            people.push(Person { object, placement, role, position, road });
        }
    }
    people.sort_by(|a, b| a.road.total_cmp(&b.road).then(a.object.cmp(&b.object)).then(a.placement.cmp(&b.placement)));
    people
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_names_the_people_materials() {
        assert_eq!(role("people2\\Materials\\publico46 publico46.dds"), Some(Role::Spectator));
        assert_eq!(role("x\\Materials\\comisarior c.dds"), Some(Role::Marshal));
        assert_eq!(role("people2\\Materials\\fotografa f.dds"), Some(Role::Photographer));
        assert_eq!(role("GreatBritain(RBR)\\Materials\\x FENCE_MARSHALL.DDS"), None);
        assert_eq!(role("PL_Vegetation\\Materials\\PL_TREES_2 PL_TREES_2.dds"), None);
        assert_eq!(role("RALLYRoadelement\\Materials\\ZIUROV01 ZIUROV.dds"), Some(Role::Spectator));
    }

    #[test]
    fn stands_takes_a_person_sized_mesh_standing_up() {
        let identity: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let quad = [[0.0, 0.0, 0.0], [0.7, 0.0, 0.0], [0.7, 1.75, 0.0], [0.0, 1.75, 0.0]];
        let feet = stands(&quad, &identity).expect("a standing quad is one person");
        assert!((feet[0] - 0.35).abs() < 1e-6, "{feet:?}");
        assert!((feet[1] - 0.0).abs() < 1e-6, "{feet:?}");
        assert!((feet[2] - 0.0).abs() < 1e-6, "{feet:?}");
        let flat = [[0.0, 0.0, 0.0], [0.7, 0.0, 0.0], [0.7, 0.0, 1.75], [0.0, 0.0, 1.75]];
        assert_eq!(stands(&flat, &identity), None);
        let panel = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 1.8, 0.0], [0.0, 1.8, 0.0]];
        assert_eq!(stands(&panel, &identity), None);
        let empty: [[f32; 3]; 0] = [];
        assert_eq!(stands(&empty, &identity), None);
    }

    #[test]
    fn stands_moves_the_feet_with_the_placement() {
        let moved: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 2.0, -5.0, 1.0];
        let quad = [[0.0, 0.0, 0.0], [0.7, 0.0, 0.0], [0.7, 1.75, 0.0], [0.0, 1.75, 0.0]];
        let feet = stands(&quad, &moved).expect("a standing quad is one person");
        assert!((feet[0] - 10.35).abs() < 1e-4, "{feet:?}");
        assert!((feet[1] - 2.0).abs() < 1e-6, "{feet:?}");
        assert!((feet[2] - -5.0).abs() < 1e-6, "{feet:?}");
    }
}

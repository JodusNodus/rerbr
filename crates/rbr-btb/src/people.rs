//! The people a BTB stage author placed as scenery objects. A person is one
//! visible object placement whose mesh is about as tall and narrow as someone
//! standing. The material name words come from a survey of 159 stages
//! (`examples/people_survey.rs`). A converted stage names its people instead
//! ([`Figure`], `people.ini`, ours): they are drawn as our own figures.

use crate::scene::place_point;

/// What a placed person is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Spectator,
    Marshal,
    Photographer,
}

/// The file of a stage folder that lists its [`Figure`]s.
pub const FILE: &str = "people.ini";

/// One person of a converted stage, for one of our own figures to stand in for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figure {
    pub role: Role,
    /// The feet, as `driveline.ini` has its points: height last.
    pub position: [f64; 3],
    /// Where it looks, on the plan.
    pub facing: [f64; 2],
}

const ROLES: [(&str, Role); 3] =
    [("spectator", Role::Spectator), ("marshal", Role::Marshal), ("photographer", Role::Photographer)];

/// [`FILE`]'s text: a `K<i>` a person, its role, its feet and where it looks.
pub fn figures_ini(figures: &[Figure]) -> String {
    let mut text = format!("[PEOPLE]\ncount={}\n", figures.len());
    for (i, Figure { role, position: [x, y, z], facing: [u, v] }) in figures.iter().enumerate() {
        let role = ROLES.iter().find(|r| r.1 == *role).map_or("", |r| r.0);
        text += &format!("K{i}={role}, {x:.3}, {y:.3}, {z:.3}, {u:.3}, {v:.3}\n");
    }
    text
}

/// Reads [`FILE`].
pub fn figures(sections: &[rbr_formats::ini::Section]) -> Result<Vec<Figure>, String> {
    let people = rbr_formats::ini::section(sections, "PEOPLE").ok_or("people.ini: no [PEOPLE]")?;
    let count: usize = people.get("count").and_then(|v| v.parse().ok()).ok_or("people.ini: bad count")?;
    let one = |i: usize| {
        let mut values = people.get(&format!("K{i}"))?.split(',').map(str::trim);
        let name = values.next()?;
        let role = ROLES.iter().find(|r| r.0 == name)?.1;
        let mut number = || values.next()?.parse::<f64>().ok().filter(|v| v.is_finite());
        Some(Figure { role, position: [number()?, number()?, number()?], facing: [number()?, number()?] })
    };
    (0..count).map(|i| one(i).ok_or_else(|| format!("people.ini: bad K{i}"))).collect()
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

fn bounds(positions: &[[f32; 3]], placement: &[f32; 16]) -> Option<([f32; 3], [f32; 3])> {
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
    Some((min, max))
}

/// The feet of a mesh placed by `placement`, if it stands as one person: `None` otherwise.
pub fn stands(positions: &[[f32; 3]], placement: &[f32; 16]) -> Option<[f32; 3]> {
    let (min, max) = bounds(positions, placement)?;
    let height = max[1] - min[1];
    let wide = (max[0] - min[0]).max(max[2] - min[2]);
    if !(1.2..=2.3).contains(&height) || wide > 1.3 {
        return None;
    }
    Some([(min[0] + max[0]) / 2.0, min[1], (min[2] + max[2]) / 2.0])
}

/// The feet of a mesh placed by `placement` and how many people it shows: one for a standing figure
/// (`stands`), `wide / 0.6` rounded (at most 40) for a panel of people wider than 1.3 m. `None` when the mesh is
/// not 1.2 to 3.0 m tall, or is empty or not finite.
pub fn heads(positions: &[[f32; 3]], placement: &[f32; 16]) -> Option<([f32; 3], u32)> {
    let (min, max) = bounds(positions, placement)?;
    let height = max[1] - min[1];
    let wide = (max[0] - min[0]).max(max[2] - min[2]);
    if !(1.2..=3.0).contains(&height) {
        return None;
    }
    let count = if wide <= 1.3 { 1 } else { ((wide / 0.6).round() as u32).clamp(2, 40) };
    Some(([(min[0] + max[0]) / 2.0, min[1], (min[2] + max[2]) / 2.0], count))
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

/// People standing together, as the sound places a crowd.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Group {
    pub role: Role,
    /// The middle of its members' feet, in the scene's frame (y up).
    pub position: [f32; 3],
    /// How many people.
    pub count: u32,
    /// Metres from the nearest driveline point to its nearest member, on x and z only.
    pub road: f32,
}

/// Every visible people placement of the scene (figures and panels, `heads`) gathered into groups: a placement
/// joins the first group of its role whose middle is within `reach` metres on x and z, else starts one.
/// Nearest the road first.
pub fn groups(scene: &crate::scene::Scene, reach: f32) -> Vec<Group> {
    let mut members: Vec<Member> = Vec::new();
    for o in &scene.objects {
        if !o.visible {
            continue;
        }
        let mesh = &scene.meshes[o.mesh];
        let Some(material) = mesh.material.map(|m| &scene.materials[m]) else { continue };
        let text = format!("{} {}", material.name, material.diffuse.as_deref().unwrap_or(""));
        let Some(role) = role(&text) else { continue };
        for m in &o.placements {
            let Some((position, count)) = heads(&mesh.positions, m) else { continue };
            let mut road = f32::INFINITY;
            for d in &scene.driveline {
                let dx = position[0] - d[0];
                let dz = position[2] - d[2];
                road = road.min((dx * dx + dz * dz).sqrt());
            }
            members.push((role, position, count, road));
        }
    }
    gather(members, reach)
}

/// One people placement for [`gather`]: who, the feet, how many, and the metres to the road.
pub type Member = (Role, [f32; 3], u32, f32);

/// `members` gathered into groups, nearest the road first: taken nearest the road first, a member joins the first
/// group of its role whose middle is within `reach` metres on x and z, else starts one.
pub fn gather(mut members: Vec<Member>, reach: f32) -> Vec<Group> {
    let by_road = |a: (f32, [f32; 3]), b: (f32, [f32; 3])| {
        a.0.total_cmp(&b.0).then(a.1[0].total_cmp(&b.1[0])).then(a.1[2].total_cmp(&b.1[2]))
    };
    members.sort_by(|a, b| by_road((a.3, a.1), (b.3, b.1)));
    let mut out: Vec<Group> = Vec::new();
    for (role, feet, count, road) in members {
        let within = |g: &Group| (g.position[0] - feet[0]).hypot(g.position[2] - feet[2]) <= reach;
        match out.iter_mut().find(|g| g.role == role && within(g)) {
            Some(g) => {
                let total = (g.count + count) as f32;
                g.position = std::array::from_fn(|c| (g.position[c] * g.count as f32 + feet[c] * count as f32) / total);
                g.count += count;
                g.road = g.road.min(road);
            }
            None => out.push(Group { role, position: feet, count, road }),
        }
    }
    out.sort_by(|a, b| by_road((a.road, a.position), (b.road, b.position)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stage_lists_its_people_and_reads_them_back() {
        let one = Figure { role: Role::Photographer, position: [12.5, -340.25, 8.], facing: [0., -1.] };
        let two = Figure { role: Role::Spectator, position: [0., 0.5, -2.], ..one };
        let read = |text: &str| figures(&rbr_formats::ini::sections(text));
        assert_eq!(read(&figures_ini(&[one, two])), Ok(vec![one, two]));
        assert!(read("[PEOPLE]\ncount=1\nK0=horse, 1, 2, 3, 0, 1\n").is_err());
        assert!(read("[PEOPLE]\ncount=1\nK0=spectator, 1, nan, 3, 0, 1\n").is_err());
    }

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

    #[test]
    fn heads_counts_a_panel() {
        let identity: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let quad = [[0.0, 0.0, 0.0], [0.7, 0.0, 0.0], [0.7, 1.75, 0.0], [0.0, 1.75, 0.0]];
        assert_eq!(heads(&quad, &identity).map(|(_, n)| n), Some(1));
        let panel = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 1.8, 0.0], [0.0, 1.8, 0.0]];
        assert_eq!(heads(&panel, &identity).map(|(_, n)| n), Some(10));
        let short = [[0.0, 0.0, 0.0], [0.7, 0.0, 0.0], [0.7, 0.5, 0.0], [0.0, 0.5, 0.0]];
        assert_eq!(heads(&short, &identity), None);
        let tall = [[0.0, 0.0, 0.0], [0.7, 0.0, 0.0], [0.7, 5.0, 0.0], [0.0, 5.0, 0.0]];
        assert_eq!(heads(&tall, &identity), None);
    }

    #[test]
    fn gather_groups_people_standing_together() {
        let members: [Member; 5] = [
            (Role::Spectator, [0.0, 0.0, 0.0], 1, 5.0),
            (Role::Spectator, [2.0, 0.0, 0.0], 1, 5.0),
            (Role::Spectator, [4.0, 0.0, 1.0], 1, 5.0),
            (Role::Spectator, [100.0, 0.0, 0.0], 4, 3.0),
            (Role::Marshal, [1.0, 0.0, 0.0], 1, 6.0),
        ];
        let out = gather(members.to_vec(), 10.0);
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!(out[0].role, Role::Spectator);
        assert!((out[0].position[0] - 100.0).abs() < 1e-4, "{:?}", out[0]);
        assert_eq!(out[0].count, 4);
        assert!((out[0].road - 3.0).abs() < 1e-6, "{:?}", out[0]);
        assert_eq!(out[1].role, Role::Spectator);
        assert_eq!(out[1].count, 3);
        assert!((out[1].position[0] - 2.0).abs() < 1e-4, "{:?}", out[1]);
        assert_eq!(out[2].role, Role::Marshal);
        assert_eq!(out[2].count, 1);
    }
}

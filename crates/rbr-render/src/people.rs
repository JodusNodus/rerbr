//! The people standing along a stage, as the sound hears them (`rbr_sound::cues::crowd`, ours): our figures on
//! the stage (the `.lbs` people items, `characters::crowd`) and the people a BTB stage's author stood along it as
//! scenery ([`Stage::people`], `rbr_btb::people`), gathered into groups, in the physics frame (z up). Read only: no
//! figure is added, moved or hidden for it.

use std::sync::Arc;

use rbr_btb::people::{gather, Role as Standing};
use rbr_sound::context::{Group, Role};

use crate::characters::Characters;
use crate::stage::Stage;

/// People within this many metres of a group's middle stand in it.
pub const REACH: f32 = 12.0;

/// The groups of `stage` with its `characters`.
pub fn groups(stage: &Stage, characters: Option<&Characters>) -> Arc<[Group]> {
    let figures = characters.into_iter().flat_map(Characters::crowd).map(|(role, at)| (role, at.to_array(), 1, 0.0));
    let figures = gather(figures.collect(), REACH);
    let groups: Arc<[Group]> = (stage.people.iter().chain(&figures))
        .map(|g| Group {
            role: match g.role {
                Standing::Spectator => Role::Spectator,
                Standing::Marshal => Role::Marshal,
                Standing::Photographer => Role::Photographer,
            },
            // The stage's y up is the physics' z up (`crate::coords`).
            at: [g.position[0], g.position[2], g.position[1]],
            count: g.count,
        })
        .collect();
    if !groups.is_empty() {
        let people: u32 = groups.iter().map(|g| g.count).sum();
        eprintln!("sound: {people} people along the stage in {} groups", groups.len());
    }
    groups
}

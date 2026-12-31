//! What the sound hears of the stage about the car (ours), as the host sees it at a frame, in one value; what it hears
//! of the car itself is in the step's record (`rbr_recording::car::CarState`). The host builds it once a frame
//! (`rbr_render::sound::context`) and hands it to [`Player::set_context`](crate::Player::set_context); the models only
//! read it. The default plays as 1.02 does: no water, glass or verge model, nobody at the road.
//!
//! Positions are the physics frame's (z up), as [`crate::Scene`]'s.

use std::sync::Arc;

use crate::{effects, tyre, verge};

/// One frame's context.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Context {
    /// Each wheel's water as the renderer sees it ([`tyre::Water`]); `None` plays 1.02's splash.
    pub water: Option<[tyre::Water; 4]>,
    /// The windscreen as the renderer's glass model shows it ([`effects::Glass`]): the wipers play from it; `None` plays 1.02's wipers.
    pub glass: Option<effects::Glass>,
    /// The car at the verge ([`verge::Verge`]); `None` plays nothing of it.
    pub verge: Option<verge::Verge>,
    /// How wooded the roadside at the car is, 0 to 1 (`cues::weather`).
    pub woods: f32,
    /// No bird sings: it is night, or the land lies under snow.
    pub birdless: bool,
    /// The people standing along the stage (`cues::crowd`); shared, as they stay where they are.
    pub people: Arc<[Group]>,
    /// The people cheering at the car they put back on the road, while they do.
    pub cheering: Option<Group>,
}

/// Who a group is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Spectator,
    Marshal,
    Photographer,
}

/// People standing together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Group {
    pub role: Role,
    pub at: [f32; 3],
    pub count: u32,
}

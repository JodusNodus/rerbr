//! The stage's chimney smoke (ours; `.dls` table 4, the rows `Chimney` and `Chimney_Smoke` of stages 10, 14, 41 and
//! 46): each row whose dummy is active (table-2 word 11) smokes while the camera is within its distance.

use glam::Vec3;
use rbr_formats::dls::DlsFile;

use super::sim::{EmitterDef, Simulation};

/// One chimney.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    /// The dummy's position, physics axes.
    at: Vec3,
    /// The squared distance within which the camera must be.
    reach2: f32,
}

/// The stage's chimneys and their smoke's pool.
#[derive(Debug, Clone, Default)]
pub struct TrackEmitters {
    rows: Vec<Row>,
    pool: Option<usize>,
}

/// The most rows (the game's: "Too many emitters").
const MAX_ROWS: usize = 0x40;
/// The chimney smoke's particles a second, life (s), rise and how much it follows the wind.
const SMOKE_RATE: f32 = 5.0;
const SMOKE_LIFE: f32 = 9.0;
const SMOKE_RISE: f32 = 1.2;
const SMOKE_WIND: f32 = 0.15;
/// The seconds of smoke made at once when the playback starts over, so the plumes stand at once.
const WARM: f32 = SMOKE_LIFE;

impl TrackEmitters {
    /// The active rows of `dls` whose dummy exists, at most [`MAX_ROWS`], with their smoke's pool added to `sim` when
    /// there is one.
    pub fn new(dls: &DlsFile<'_>, sim: &mut Simulation) -> TrackEmitters {
        let rows: Vec<Row> = dls
            .emitters
            .iter()
            .take(MAX_ROWS)
            .filter_map(|&[_, id, reach2]| {
                let dummy = dls.table_2.iter().find(|t| t.ids[0] == id)?;
                (dummy.word_11 != 0.0).then(|| Row { at: Vec3::from(dummy.position), reach2: f32::from_bits(reach2) })
            })
            .collect();
        let pool = (!rows.is_empty()).then(|| chimney_smoke(sim, rows.len()).map(|def| sim.add_pool(def))).flatten();
        TrackEmitters { rows, pool }
    }

    /// One frame of `dt` seconds with the camera at `eye`, physics axes.
    pub fn step(&self, sim: &mut Simulation, eye: Vec3, dt: f32) {
        let Some(pool) = self.pool else { return };
        for row in self.rows.iter().filter(|r| r.at.distance_squared(eye) < r.reach2) {
            sim.emit(pool, row.at, row.at, Vec3::ZERO, SMOKE_RATE * dt, f32::MIN);
        }
    }

    /// Makes [`WARM`] seconds of smoke at once (the playback starting over), stepping only its pool.
    pub fn warm(&self, sim: &mut Simulation, eye: Vec3, dt: f32) {
        let Some(pool) = self.pool else { return };
        let mut gone = 0.0;
        while gone < WARM {
            self.step(sim, eye, dt);
            sim.step_pool(pool, dt);
            gone += dt;
        }
    }
}

/// A chimney's wood smoke for `rows` chimneys, from the fire smoke's pool: its sprite, made pale grey, larger, slower
/// and longer lived, rising and drifting with the wind.
fn chimney_smoke(sim: &Simulation, rows: usize) -> Option<EmitterDef> {
    let mut def = sim.pools[sim.find("g_firesmoke_emitter")?].def.clone();
    def.name = "chimney smoke (ours)".to_owned();
    def.max = (SMOKE_RATE * SMOKE_LIFE * 1.3) as usize * rows.max(1);
    def.emit_rate = SMOKE_RATE;
    def.shape = super::sim::Shape::Cone { speed: -SMOKE_RISE, diversion: 0.4 };
    def.force_variance = 0.3;
    def.acceleration = Vec3::new(0.0, 0.0, 0.5);
    def.friction = 0.25;
    def.wind = SMOKE_WIND;
    def.lands = false;
    def.look.colors = [[0.62, 0.62, 0.64, 0.0], [0.66, 0.66, 0.68, 0.4], [0.72, 0.72, 0.74, 0.0]];
    def.look.color_at = 0.12;
    def.look.sizes = [[0.7, 0.7], [3.0, 3.0], [7.0, 7.0]];
    def.look.size_at = 0.4;
    def.look.size_variance = 0.6;
    def.look.life = SMOKE_LIFE;
    // Heavy enough that the simulation's air friction (10) does not stop it.
    def.look.weight = 10.0;
    def.look.trail = 0.0;
    def.look.additive = false;
    def.look.offset_height = 0.5;
    Some(def)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chimney_smokes_within_its_reach_only() {
        let mut sim = super::super::builtin::simulation();
        let pool = chimney_smoke(&sim, 1).map(|def| sim.add_pool(def));
        let emitters = TrackEmitters { rows: vec![Row { at: Vec3::new(10.0, 0.0, 0.0), reach2: 100.0 }], pool };
        emitters.step(&mut sim, Vec3::new(-0.5, 0.0, 0.0), 1.0);
        assert_eq!(sim.spawned().len(), 0, "past 10 m");
        emitters.step(&mut sim, Vec3::new(5.0, 0.0, 0.0), 1.0);
        assert_eq!(sim.spawned().len(), SMOKE_RATE as usize, "within 10 m");
    }
}

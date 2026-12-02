//! Bush strikes (ours): leaves and twigs thrown when the car goes through a bush or another soft object, on the game's
//! damping event (`CSolid::Emit`; the event's material is below 255 for a soft object). Physics frame, z up.
//!
//! Each handler throws `(penetration + add) * scale` particles (truncated, none below one) at the event's contact
//! point, launched along its push vector times the velocity modifier. The particles die 1 m below the contact point.

use glam::Vec3;

use super::sim::Simulation;

/// How far below the contact point the thrown particles die, metres.
const FLOOR_BELOW: f32 = 1.0;

/// The handlers: pool, penetration add and scale, velocity modifier. Leaves fly with the push, twigs less.
const HANDLERS: [(&str, f32, f32, f32); 2] =
    [("g_leaf_emitter", -0.04, 60.0, 0.6), ("g_twig_emitter", -0.08, 20.0, 0.35)];

#[derive(Debug, Clone)]
struct Handler {
    pool: usize,
    penetration: [f32; 2],
    velocity: f32,
}

#[derive(Debug, Clone)]
pub struct Damping {
    handlers: Vec<Handler>,
}

impl Damping {
    /// The leaf and twig handlers over the pools of `sim`.
    pub fn new(sim: &Simulation) -> Damping {
        let handlers = HANDLERS
            .iter()
            .filter_map(|&(name, add, scale, velocity)| {
                Some(Handler { pool: sim.find(name)?, penetration: [add, scale], velocity })
            })
            .collect();
        Damping { handlers }
    }

    /// One damping event.
    pub fn event(&self, sim: &mut Simulation, penetration: f32, material: u32, at: Vec3, push: Vec3) {
        if material >= 0xff {
            return;
        }
        for h in &self.handlers {
            let count = (penetration + h.penetration[0]) * h.penetration[1];
            if count < 1.0 {
                continue;
            }
            sim.emit(h.pool, at, at, push * h.velocity, count.trunc(), at.z - FLOOR_BELOW);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bush_throws_leaves_and_twigs_by_its_penetration() {
        let mut sim = super::super::builtin::simulation();
        let damping = Damping::new(&sim);
        damping.event(&mut sim, 0.03, 12, Vec3::ZERO, Vec3::X);
        assert_eq!(sim.spawned().len(), 0, "a graze throws nothing");
        damping.event(&mut sim, 0.3, 12, Vec3::ZERO, Vec3::X);
        assert_eq!(sim.spawned().len(), 15 + 4, "(0.3 - 0.04) * 60 leaves and (0.3 - 0.08) * 20 twigs, truncated");
        damping.event(&mut sim, 0.3, 0xff, Vec3::ZERO, Vec3::X);
        assert_eq!(sim.spawned().len(), 19, "no event for material 255");
    }
}

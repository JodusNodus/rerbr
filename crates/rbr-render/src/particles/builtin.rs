//! Our particles: every pool's look and size, authored by eye and physics sense (rates against the speed, colours
//! against the stage's own ground), emitted by [`super::sim`] and moved on the GPU. Documented per pool; retune with
//! the reference shots (`notes/renderer.md` "Particles").
//!
//! - the wheel spray ([`super::wheel_spray`]), in the dust colour [`Drawn::load`](super::Drawn::load) measures;
//! - the exhaust, debris, sparks, fire, steam and pops at the car's points;
//! - bush strikes' leaves and twigs ([`super::damping`]);
//! - the track emitters' chimney smoke, from the `.dls`.

use glam::Vec3;

use super::sim::{EmitterDef, Look, Shape, Simulation};
use super::wheel_spray::sprites;

/// A pool of our description: emitted by count from the game's rules (`car.rs`, `wheel_spray`), never by rate, except
/// the fire and its smoke (level times [`FIRE_RATE`]/[`FIRE_SMOKE_RATE`).
fn def(name: &str, max: usize, look: Look) -> EmitterDef {
    EmitterDef {
        name: name.to_owned(),
        max,
        emit_rate: 0.0,
        shape: Shape::Point,
        force_variance: 0.0,
        look,
        acceleration: Vec3::ZERO,
        friction: 0.0,
        wind: 0.0,
        lands: false,
        water: false,
    }
}

/// A smoke's look: `rgb` at `alpha`, growing from `small` to `big` over `life` seconds.
fn smoke(sprite: u32, rgb: [f32; 3], alpha: f32, small: f32, big: f32, life: f32) -> Look {
    Look {
        sprite,
        colors: [[rgb[0], rgb[1], rgb[2], alpha], [rgb[0], rgb[1], rgb[2], alpha * 0.7], [rgb[0], rgb[1], rgb[2], 0.0]],
        color_at: 0.4,
        sizes: [[small, small], [(small + big) * 0.5, (small + big) * 0.5], [big, big]],
        size_at: 0.4,
        size_variance: 0.6,
        life,
        weight: 0.02,
        trail: 0.0,
        additive: false,
        attenuation: [0.0, 0.0],
        offset_height: 0.5,
        stone: false,
        spark: false,
        wisp: false,
    }
}

/// The simulation with our pools.
pub fn simulation() -> Simulation {
    let mut sim = Simulation::empty(0x5eed_0010);
    // Exhaust puffs at the car's point (6 to 30 a second): small grey puffs that grow and thin as they drift back.
    let mut exhaust = def("g_exhaust_emitter", 160, smoke(sprites::PUFF, [0.5, 0.5, 0.53], 0.12, 0.12, 0.55, 1.1));
    exhaust.acceleration = Vec3::new(0.0, 0.0, 0.6);
    exhaust.friction = 1.0;
    exhaust.wind = 0.5;
    sim.add_pool(exhaust);
    // A broken engine's oil smoke: darker and denser than the exhaust.
    let mut broken =
        def("g_exhaust_broken_emitter", 120, smoke(sprites::PUFF, [0.22, 0.22, 0.25], 0.45, 0.06, 0.3, 1.0));
    broken.acceleration = Vec3::new(0.0, 0.0, 0.6);
    broken.friction = 1.0;
    broken.wind = 0.5;
    sim.add_pool(broken);
    // Backfire flashes at the exhaust: brief additive sparks of flame.
    let pop = def(
        "g_pop_emitter",
        32,
        Look {
            sprite: sprites::DROP,
            colors: [[1.0, 0.75, 0.35, 0.9], [1.0, 0.5, 0.15, 0.5], [0.6, 0.15, 0.05, 0.0]],
            color_at: 0.3,
            sizes: [[0.12, 0.12], [0.1, 0.1], [0.06, 0.06]],
            size_at: 0.5,
            size_variance: 0.3,
            life: 0.18,
            weight: 1.0,
            trail: 0.0,
            additive: true,
            attenuation: [0.0, 0.0],
            offset_height: 0.5,
            stone: false,
            spark: false,
            wisp: false,
        },
    );
    sim.add_pool(pop);
    // Engine fire at the engine strip: additive flames over dark smoke.
    let mut fire = def(
        "g_fire_emitter",
        60,
        Look {
            sprite: sprites::PUFF,
            colors: [[1.0, 0.55, 0.12, 0.85], [0.9, 0.25, 0.06, 0.6], [0.35, 0.05, 0.02, 0.0]],
            color_at: 0.35,
            sizes: [[0.25, 0.3], [0.4, 0.5], [0.15, 0.2]],
            size_at: 0.4,
            size_variance: 0.5,
            life: 0.5,
            weight: 1.0,
            trail: 0.0,
            additive: true,
            attenuation: [0.0, 0.0],
            offset_height: 0.5,
            stone: false,
            spark: false,
            wisp: false,
        },
    );
    fire.emit_rate = FIRE_RATE;
    fire.acceleration = Vec3::new(0.0, 0.0, 1.5);
    fire.friction = 0.5;
    fire.wind = 0.1;
    sim.add_pool(fire);
    let mut fire_smoke = def("g_firesmoke_emitter", 160, smoke(sprites::DUST, [0.18, 0.18, 0.19], 0.5, 0.4, 2.8, 3.0));
    fire_smoke.emit_rate = FIRE_SMOKE_RATE;
    fire_smoke.acceleration = Vec3::new(0.0, 0.0, 1.2);
    fire_smoke.friction = 0.6;
    fire_smoke.wind = 0.4;
    sim.add_pool(fire_smoke);
    // Engine steam at the strip: pale puffs that rise and drift with the wind.
    let mut steam = def("g_engine_steam_emitter", 60, smoke(sprites::PUFF, [0.86, 0.88, 0.9], 0.32, 0.18, 1.15, 1.6));
    steam.acceleration = Vec3::new(0.0, 0.0, 0.9);
    steam.friction = 0.8;
    steam.wind = 0.35;
    sim.add_pool(steam);
    // Impact debris: dark chunks that fall and rest where they land, and the dust they kick up.
    for (k, name) in ["g_debris_a_emitter", "g_debris_b_emitter", "g_debris_c_emitter"].into_iter().enumerate() {
        let shade = [0.5 - 0.05 * k as f32, 0.44 - 0.05 * k as f32, 0.38 - 0.05 * k as f32];
        let mut chunk = def(
            name,
            150,
            Look {
                sprite: sprites::STONE,
                colors: [[shade[0], shade[1], shade[2], 1.0], shade_pad(shade, 0.9), shade_pad(shade, 0.0)],
                color_at: 0.5,
                sizes: [[0.035, 0.035], [0.03, 0.03], [0.02, 0.02]],
                size_at: 0.5,
                size_variance: 0.8,
                life: 1.4,
                weight: 0.5,
                trail: 0.0,
                additive: false,
                attenuation: [0.0, 0.0],
                offset_height: 0.5,
                stone: true,
                spark: false,
                wisp: false,
            },
        );
        chunk.shape = Shape::Cone { speed: 2.0, diversion: 0.5 };
        chunk.force_variance = 0.3;
        chunk.acceleration = Vec3::new(0.0, 0.0, -9.81);
        chunk.friction = 0.2;
        chunk.wind = 0.05;
        chunk.lands = true;
        sim.add_pool(chunk);
    }
    let mut dust = def("g_debris_smoke_emitter", 200, smoke(sprites::PUFF, [0.62, 0.6, 0.57], 0.4, 0.3, 1.7, 1.6));
    dust.shape = Shape::Cone { speed: 1.5, diversion: 0.6 };
    dust.force_variance = 0.3;
    dust.acceleration = Vec3::new(0.0, 0.0, 0.4);
    dust.friction = 0.8;
    dust.wind = 0.3;
    dust.lands = true;
    sim.add_pool(dust);
    // Bush strikes (`damping.rs`): green leaves that flutter down and brown twigs that drop fast, both resting where
    // they land.
    for (name, rgb, size, weight, life) in [
        ("g_leaf_emitter", [0.32, 0.45, 0.14], 0.045, 0.25, 2.2),
        ("g_twig_emitter", [0.30, 0.22, 0.14], 0.03, 0.7, 1.4),
    ] {
        let mut look = smoke(sprites::STONE, rgb, 1.0, size, size * 0.8, life);
        look.colors = [[rgb[0], rgb[1], rgb[2], 1.0], [rgb[0], rgb[1], rgb[2], 0.9], [rgb[0], rgb[1], rgb[2], 0.0]];
        look.weight = weight;
        look.stone = true;
        let mut pool = def(name, 160, look);
        pool.shape = Shape::Cone { speed: 1.2, diversion: 0.7 };
        pool.force_variance = 0.4;
        pool.acceleration = Vec3::new(0.0, 0.0, -6.0);
        pool.friction = 1.2;
        pool.wind = 0.4;
        pool.lands = true;
        sim.add_pool(pool);
    }
    // Impact sparks: the look is replaced by `car.rs`'s own (additive streaks); the sprite stays.
    let spark = def("g_car_sparks_emitter", 160, smoke(sprites::STONE, [0.5, 0.45, 0.4], 1.0, 0.03, 0.02, 0.35));
    sim.add_pool(spark);
    sim
}

/// The fire and its smoke a second at full fire level (the pools' `emit_rate`, read by `car.rs`).
const FIRE_RATE: f32 = 6.0;
const FIRE_SMOKE_RATE: f32 = 8.0;

fn shade_pad(shade: [f32; 3], alpha: f32) -> [f32; 4] {
    [shade[0], shade[1], shade[2], alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pools_the_game_looks_up_are_there() {
        let sim = simulation();
        for name in [
            "g_exhaust_emitter",
            "g_exhaust_broken_emitter",
            "g_pop_emitter",
            "g_fire_emitter",
            "g_firesmoke_emitter",
            "g_engine_steam_emitter",
            "g_debris_a_emitter",
            "g_debris_b_emitter",
            "g_debris_c_emitter",
            "g_debris_smoke_emitter",
            "g_car_sparks_emitter",
        ] {
            assert!(sim.find(name).is_some(), "{name}");
        }
    }
}

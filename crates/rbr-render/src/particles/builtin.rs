//! The built-in particles: our own description for stages with no particle file (disc-less, or a BTB stage with
//! none), on the existing CPU simulation ([`super::sim`]). Nothing is read from the install; every value below is
//! authored by eye and physics sense (rates against the file-driven throws at the same speed, colours against the
//! stage's own ground), not measured from any retail `PS_*.ini`, `particletextures.ini` or `particles.dat`. Documented
//! per pool; retune with the disc-less screenshots (`notes/renderer.md` "Particles", "Built-in particles").
//!
//! What it holds, and what it leaves out:
//!
//! - the wheel spray ([`super::wheel_spray`], always on: there are no file handlers to fall back to), in the dust
//!   colour [`Drawn::load`](super::Drawn::load) measures, or [`NEUTRAL_DUST`](super::wheel_spray::NEUTRAL_DUST);
//! - rain and snow ([`rain_look`], through [`super::rain::Rain::builtin`]), by the section's preset as with a file;
//! - the exhaust, debris, sparks, fire, steam and pops at the car's points, as with a file;
//! - our skid table ([`skidmarks`]) and a procedurally generated skid texture ([`skid_texture`]);
//! - the track emitters' chimney smoke, from the `.dls` as with a file.
//!
//! Left out, with the reason [`super::Drawn::load`] logs: the water waves (`splashcolor.dds`/`splashalpha.tga` have no
//! procedural stand-in yet; the wheel spray's splash covers the visual), and the damping handlers (bush strikes throw
//! nothing).

use glam::Vec3;
use rbr_formats::pss::Shape;
use rbr_formats::skidmarks::{Record, Skidmarks};

use super::sim::{EmitterDef, Look, Simulation};
use super::wheel_spray::ground::{self, Kind};
use super::wheel_spray::sprites;

/// The skid texture's size, texels: eight trail strips side by side, as the file's (`skidmarks_pass.rs`).
pub const SKID_WIDTH: u32 = 256;
pub const SKID_HEIGHT: u32 = 64;

/// A pool of our description: emitted by count from the game's rules (`car.rs`, `tyres.rs`), never by rate, except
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

/// The simulation with our pools. The rain and snow pools are added by [`super::rain::Rain::builtin`], not here.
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

/// The rain's or the snow's look: streaks for rain (thin and additive, drawn along the fall by `trail`), soft flakes
/// for snow. Sizes are floored at 7 cm by the billboards, as the files' zero-size streaks are.
pub fn rain_look(snow: bool) -> Look {
    if snow {
        Look {
            sprite: sprites::PUFF,
            colors: [[0.94, 0.96, 1.0, 0.85], [0.94, 0.96, 1.0, 0.7], [0.94, 0.96, 1.0, 0.0]],
            color_at: 0.5,
            sizes: [[0.035, 0.035], [0.05, 0.05], [0.07, 0.07]],
            size_at: 0.5,
            size_variance: 0.5,
            life: 1.0,
            weight: 1.0,
            trail: 0.0,
            additive: false,
            attenuation: [0.0, 0.0],
            offset_height: 0.5,
            stone: false,
            spark: false,
            wisp: false,
        }
    } else {
        Look {
            sprite: sprites::RAIN,
            colors: [[0.55, 0.62, 0.72, 0.35], [0.55, 0.62, 0.72, 0.3], [0.55, 0.62, 0.72, 0.0]],
            color_at: 0.5,
            sizes: [[0.02, 0.02], [0.02, 0.02], [0.02, 0.02]],
            size_at: 0.5,
            size_variance: 0.3,
            life: 1.0,
            weight: 1.0,
            trail: 0.03,
            additive: true,
            attenuation: [0.0, 0.0],
            offset_height: 0.5,
            stone: false,
            spark: false,
            wisp: false,
        }
    }
}

/// Our skid table: one record per surface id that lays a mark, from the exe's material table (`ground.rs`). Tarmac
/// lays dark rubber with slip only; gravel and dirt a pale loose trail; grass a faint flattened one; snow a soft light
/// trail even driving straight (general 0.22, as packed snow keeps tracks); water and props lay none.
pub fn skidmarks() -> Skidmarks {
    let mut records = Vec::new();
    for id in 0..256 {
        let (rgb, texture, flush, general, rubber) = match ground::material(id).kind {
            Kind::Tarmac => ([0.10, 0.10, 0.105], 0, 0.3, 0.0, 0.6),
            Kind::Gravel => ([0.45, 0.38, 0.31], 1, 0.45, 0.0, 0.5),
            Kind::Dirt => ([0.32, 0.26, 0.20], 1, 0.45, 0.0, 0.5),
            Kind::Grass => ([0.24, 0.32, 0.17], 2, 0.5, 0.0, 0.35),
            Kind::Snow => ([0.78, 0.81, 0.88], 3, 0.35, 0.22, 0.5),
            Kind::Water | Kind::None => continue,
        };
        records.push(Record {
            material: id,
            label: String::new(),
            texture,
            rgb,
            size: 1.0,
            flush,
            general,
            rubber_reduction: 0.0,
            rubber_multiplier: rubber,
            depth_reduction: 0.0,
            depth_multiplier: 0.0,
            dirt_reduction: 0.0,
            dirt_multiplier: 0.0,
        });
    }
    Skidmarks { records, aliases: Vec::new() }
}

/// The skid texture's cells by record texture index: twin tread bands on tarmac, a broken trail on loose ground, a
/// faint smudge on grass, a soft band on snow, and alternate densities of the same after them.
pub fn skid_texture() -> Vec<u8> {
    let (w, h) = (SKID_WIDTH as usize, SKID_HEIGHT as usize);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        for col in 0..w {
            let (cell, u) = (col / 32, (col % 32) as f32 / 32.0);
            let v = row as f32 / h as f32;
            let alpha = skid_alpha(cell as u32, u, v);
            rgba.extend([255, 255, 255, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8]);
        }
    }
    rgba
}

/// The texture's alpha at `u` across the mark (0 edge a, 1 edge b) and `v` along it, in cell `cell`.
fn skid_alpha(cell: u32, u: f32, v: f32) -> f32 {
    // Tileable value noise over the cell, for the trail's uneven edges (periods divide the cell).
    let lumps = 0.55 * cell_noise(cell, u, v, 4, 16) + 0.45 * cell_noise(cell, u, v, 8, 32);
    let band = |from: f32, to: f32| smoothstep01((u - from) / 0.06) * smoothstep01((to - u) / 0.06);
    let streaks = 0.75 + 0.25 * (v * std::f32::consts::TAU * 6.0 + lumps * 4.0).sin();
    match cell % 8 {
        0 => 0.85 * (band(0.16, 0.40) + band(0.60, 0.84)).min(1.0) * (0.7 + 0.3 * lumps) * streaks,
        4 => 0.8 * band(0.32, 0.68) * (0.7 + 0.3 * lumps) * streaks,
        1 | 5 => {
            let centre = 1.0 - (u - 0.5).abs() * 2.0;
            let broken = smoothstep01((centre * (0.45 + 0.55 * lumps) - 0.35) / 0.25);
            if cell % 8 == 1 {
                0.7 * broken
            } else {
                0.85 * smoothstep01((centre * (0.5 + 0.5 * lumps) - 0.25) / 0.25)
            }
        }
        2 | 6 => 0.32 * band(0.05, 0.95) * (0.6 + 0.4 * lumps),
        _ => 0.5 * band(0.08, 0.92) * (0.8 + 0.2 * lumps) * streaks,
    }
}

fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn cell_hash(cell: u32, x: i32, y: i32) -> f32 {
    let mut h = (cell.wrapping_mul(0x8da6b343) ^ (x as u32).wrapping_mul(0xd8163841))
        .wrapping_add((y as u32).wrapping_mul(0x5bd1e995));
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

/// Tileable value noise over the cell: `px` by `py` periods (both divide the cell's texels).
fn cell_noise(cell: u32, u: f32, v: f32, px: i32, py: i32) -> f32 {
    let (x, y) = (u * px as f32, v * py as f32);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (fu, fv) = (x - i as f32, y - j as f32);
    let (su, sv) = (fu * fu * (3.0 - 2.0 * fu), fv * fv * (3.0 - 2.0 * fv));
    let at = |a: i32, b: i32| cell_hash(cell, a.rem_euclid(px), b.rem_euclid(py));
    let top = at(i, j) + (at(i + 1, j) - at(i, j)) * su;
    let bottom = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * su;
    top + (bottom - top) * sv
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_recording::particles::TyreParticles;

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

    #[test]
    fn every_loose_and_hard_surface_lays_a_mark_and_props_lay_none() {
        let table = skidmarks();
        assert!(!table.records.is_empty());
        for id in 0..256 {
            let lays = table.record(id).is_some();
            assert_eq!(
                lays,
                !matches!(ground::material(id).kind, Kind::Water | Kind::None),
                "surface {id} ({:?})",
                ground::material(id).kind
            );
        }
    }

    #[test]
    fn a_sliding_wheel_lays_a_mark_but_a_rolling_one_lays_none() {
        let tarmac = (0..256).find(|&id| ground::material(id).kind == Kind::Tarmac).unwrap();
        let payload = |rubber: f32| TyreParticles {
            wheel: 0,
            contact: true,
            edges: [[0.0, -0.1, 0.0], [0.0, 0.1, 0.0]],
            rubber,
            surfaces: [tarmac, tarmac],
            ..TyreParticles::default()
        };
        let mut marks = crate::skidmarks::SkidMarks::new(skidmarks());
        marks.step(&[payload(0.0)], 0.5);
        assert!(marks.marks(0).is_empty(), "rolling straight lays nothing on tarmac");
        marks.step(&[payload(6.0)], 0.5);
        assert!(!marks.marks(0).is_empty(), "a slide lays rubber");
    }

    #[test]
    fn the_skid_texture_is_eight_clear_edged_strips() {
        let rgba = skid_texture();
        assert_eq!(rgba.len(), (SKID_WIDTH * SKID_HEIGHT * 4) as usize);
        for cell in 0..8 {
            let edge = |col: usize| rgba[(10 * SKID_WIDTH as usize + cell * 32 + col) * 4 + 3];
            assert_eq!(edge(0), 0, "cell {cell}'s edges are clear");
            assert_eq!(edge(31), 0, "cell {cell}'s edges are clear");
            let middle: u32 = (4..28).map(|col| edge(col) as u32).sum();
            assert!(middle > 0, "cell {cell} lays a trail");
        }
    }

    #[test]
    fn the_rain_and_snow_looks_use_our_sprites() {
        assert_eq!(rain_look(false).sprite, sprites::RAIN);
        assert!(rain_look(false).additive, "streaks add");
        assert!(rain_look(false).trail > 0.0, "drawn along the fall");
        assert_eq!(rain_look(true).sprite, sprites::PUFF);
        assert!(!rain_look(true).additive, "flakes cover");
    }
}

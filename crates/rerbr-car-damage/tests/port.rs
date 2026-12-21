//! The crate's state and rules against the port's, on the same inputs (the port is the oracle).

mod common;

use common::{built, carried, BASE};
use rbr_physics::car_body::damage::DamageTuning;
use rbr_physics::car_body::layout::{self as port, apply_impact, DamageHitCalls, Impact};
use rbr_physics::car_body::store::CarStore;
use rbr_physics::math::vec::Vec4;
use rbr_physics::mem::Mem;
use rerbr_car_damage::{collision, impact, DamageState, Hit, Level, Tuning};

const LEVELS: [Level; 4] = [Level::Off, Level::Safe, Level::Reduced, Level::Realistic];

/// The words differing between two carried states, by handler offset (the engine block's pointer word is an address in
/// the game's heap: not a state).
fn diff(a: &DamageState, b: &rbr_gameplay::car_damage::CarriedDamage) -> Vec<(u32, u32, u32)> {
    a.as_carried()
        .words()
        .zip(b.words())
        .filter(|((at, x), (_, y))| x != y && *at != 0x3AAC)
        .map(|((at, x), (_, y))| (at, x, y))
        .collect()
}

#[test]
fn a_new_state_is_the_ports_built_handler_at_every_level() {
    for (k, level) in LEVELS.into_iter().enumerate() {
        for seed in [0, 12345, 0xDEAD_BEEF] {
            let port = carried(&built(k as u32, seed));
            let ours = DamageState::new(level, seed);
            let d = diff(&ours, &port);
            assert!(d.is_empty(), "level {k} seed {seed}: {:x?}", d);
        }
    }
}

/// The port's functors by address.
struct Calls {
    emitted: bool,
    fire: bool,
    speech: bool,
}

impl DamageHitCalls for Calls {
    fn functor<S: CarStore>(&mut self, mem: &mut S, function: u32, this: u32, args: [u32; 4]) -> u32 {
        match function {
            0x4ec660 => port::damage_radiator(mem, this, args),
            0x4ec720 => port::grow_cooling_wear(mem, this, args),
            0x4eca00 => port::bend_top_mount(mem, this, args),
            0x4ecf20 => port::fail_driveshaft(mem, this, args),
            0x4ecfa0 => port::crack_windshield(mem, this, args),
            0x4ecfe0 => port::chip_windshield(mem, this, args),
            0x4ec9a0 => port::fail_brake_circuit(mem, this, args),
            0x4ec7b0 => port::fail_differential(mem, this, args),
            0x4ecaa0 => port::break_hinged_body(mem, this, args),
            0x4ecb20 => port::break_hinged_lock(mem, this, args),
            0x4ec890 => port::drain_oil_pressure(mem, this, args),
            0x4ec930 => port::fail_water_pump(mem, this, args),
            0x4ec820 => port::fail_starter(mem, this, args),
            0x4eceb0 => port::cap_clutch(mem, this, args),
            0x4ecbb0 => port::break_lamps_kind_2(mem, this, args),
            0x4ecc30 => port::break_lamps_kind_1(mem, this, args),
            0x4eccb0 => port::break_lamps_kind_4(mem, this, args),
            0x4ecd30 => port::break_lamps_kind_3(mem, this, args),
            0x4ecdb0 => port::break_lamps_kind_5(mem, this, args),
            0x4ece30 => port::break_lamps_kind_6(mem, this, args),
            0x4ed020 => port::wear_gearbox(mem, this, args),
            0x4ed0f0 => port::fail_hydraulics(mem, this, args),
            0x4ed160 => port::leak_oil_cooler(mem, this, args),
            0x4ed200 => port::set_body_state(mem, this, args),
            0x4ed2f0 => port::second_zero(mem, this, args),
            0x4ed300 => port::always_zero(mem, this, args),
            0x4ef5f0 => port::ring_store(self, mem, this, args),
            _ => unreachable!("{function:#x}"),
        }
    }

    fn copy_vec4<S: CarStore>(&mut self, mem: &mut S, dst: u32, value: Vec4) {
        for (k, lane) in [value.x, value.y, value.z, value.w].into_iter().enumerate() {
            mem.set_f32(dst + 4 * k as u32, lane);
        }
    }

    fn emit_damage(&mut self, _: [u32; port::DAMAGE_PAYLOAD_WORDS]) {
        self.emitted = true;
    }

    fn emit_engine_fire(&mut self) {
        self.fire = true;
    }

    fn emit_speech(&mut self, _: u32) {
        self.speech = true;
    }
}

/// NGP's per-car scaling (`ngp::layout::car_init::scale_damage`, private): every table's four thresholds times the
/// factor, every zone's scale divided by it.
fn scale_damage(mem: &mut Mem, r: f32) {
    for i in 0..64 {
        for at in [0x18, 0x38, 0x58, 0x78] {
            let at = BASE + at + 0x88 * i;
            mem.set_f32(at, r * mem.f32(at));
        }
        let at = BASE + 0x2210 + 0x58 * i;
        mem.set_f32(at, mem.f32(at) / r);
    }
}

/// A small deterministic generator for the cases.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / (1u64 << 24) as f32
    }
}

fn run(level: Level, inverse_mass: f32, seed: u32, cases: usize) {
    let tuning = Tuning::from_inverse_mass(inverse_mass);
    let mut mem = built(level as u32, seed);
    scale_damage(&mut mem, tuning.factor);
    let mut ours = DamageState::new(level, seed);
    // The collision solver's events take the same value unscaled: the same words.
    let mut direct = DamageState::new(level, seed);
    let mut g = Lcg(u64::from(seed) + 7);
    let mut ring = [(0x1du32, 0u32); 10];
    let mut index = 0usize;
    let mut raised_any = 0;
    let mut parts_any = 0;
    for n in 0..cases {
        let table = (g.next() * 64.0) as u8;
        let zone = (g.next() * 64.0) as u8;
        // Forces from a tap to far above the thresholds, log-uniform.
        let force = (10.0f32).powf(1.0 + 5.0 * g.next());
        let mut calls = Calls { emitted: false, fire: false, speech: false };
        let damage = DamageTuning { engine_gate_limit: tuning.engine_gate_limit(), emit_impact: tuning.emit_impact() };
        let hit = Impact {
            first: table.into(),
            second: zone.into(),
            id: 0,
            length: (force * 0.08).to_bits(),
            word: 0,
            at: Vec4::default(),
            point: Vec4::default(),
        };
        apply_impact(&mut calls, &mut mem, BASE, hit, damage);
        let out = impact(&mut ours, tuning, Hit { table, zone, force });
        let again = collision(&mut direct, tuning, Hit { table, zone, force: force * 0.08 });
        assert_eq!(out, again, "case {n}: the unscaled hook");
        assert_eq!(ours, direct, "case {n}: the unscaled hook's words");
        for &(kind, value) in &out.events {
            index = (index + 1) % 10;
            ring[index] = (kind, value);
        }
        let port_state = carried(&mem);
        let d = diff(&ours, &port_state);
        assert!(d.is_empty(), "level {level:?} case {n} (table {table} zone {zone} force {force}): {d:x?}");
        assert_eq!(ours.drivable(), rbr_physics::car_body::damage::drivable(&mem, BASE), "case {n} drivable");
        assert_eq!(out.emit, calls.emitted, "case {n} emit");
        assert_eq!(out.engine_fire, calls.fire, "case {n} fire");
        assert_eq!(out.speech, calls.speech, "case {n} speech");
        let part = mem.u32(BASE + 0x3e60);
        assert_eq!(out.part, part, "case {n} part");
        if part != 0 {
            assert_eq!(out.tag, mem.u32(BASE + 0x3e68), "case {n} tag");
        }
        assert_eq!(index as u32, mem.u32(BASE + 0x3e58), "case {n} ring index");
        for (k, &(kind, value)) in ring.iter().enumerate() {
            assert_eq!(
                (kind, value),
                (mem.u32(BASE + 0x3e08 + 8 * k as u32), mem.u32(BASE + 0x3e0c + 8 * k as u32)),
                "case {n} ring {k}"
            );
        }
        raised_any += usize::from(out.raised);
        parts_any += usize::from(out.part != 0);
    }
    if level == Level::Off {
        // The port raises the zones at the level Off and runs no functor: dents, no part.
        assert!(raised_any > 0 && parts_any == 0, "level Off: zones raised, no part ({raised_any}, {parts_any})");
    } else {
        assert!(raised_any > 0 && parts_any > 0, "the cases reach zones and parts ({raised_any}, {parts_any})");
    }
}

#[test]
fn impacts_leave_the_ports_words_at_every_level_and_car_factor() {
    // 1.02's cars (factor 1) and a 1300 kg NGP car.
    for level in LEVELS {
        run(level, 0.000_714, 99, 3000);
        run(level, 1.0 / 1300.0, 4242, 3000);
    }
}

#[test]
fn the_cars_factor_is_the_ports() {
    use rbr_physics::ngp::layout::car_init::ratio;
    let mut mem = Mem::new();
    mem.map(0x4000_0000, &[0; 0x400]);
    for mass in [900.0f32, 1150.0, 1300.0, 1400.0, 1650.0] {
        mem.set_f32(0x4000_0000 + 0x16c, 1.0 / mass);
        assert_eq!(Tuning::for_mass(mass).factor, ratio(&mem, 0x4000_0000), "{mass}");
    }
}

mod zones {
    use super::Lcg;
    use rbr_physics::collision::face_sweep::{sweep_faces, Bounds, Face, FaceGrid};
    use rbr_physics::math::vec::{Vec3, Vec4};
    use rerbr_car_damage::ZoneMap;

    struct Grid<'a>(&'a ZoneMap);

    impl FaceGrid for Grid<'_> {
        fn bounds(&mut self) -> Bounds {
            // Every vertex lies within 3 m of the origin: the bounds hold the whole mesh.
            Bounds { centre: Vec3 { x: 0.0, y: 0.0, z: 0.0 }, half: Vec3 { x: 4.0, y: 4.0, z: 4.0 } }
        }
        fn face_count(&mut self) -> u32 {
            self.0.faces.len() as u32
        }
        fn face_is_valid(&mut self, index: u32) -> bool {
            self.0.faces[index as usize][3] != 0xff
        }
        fn face(&mut self, index: u32) -> Face {
            let f = self.0.faces[index as usize];
            Face { vertices: [f[0], f[1], f[2]] }
        }
        fn sample_indices(&mut self, index: u32) -> [u8; 3] {
            let f = self.0.faces[index as usize];
            [f[4], f[5], f[6]]
        }
        fn vertices(&mut self, indices: [u8; 3]) -> [Vec3; 3] {
            indices.map(|i| {
                let v = self.0.vertices[usize::from(i)];
                Vec3 { x: v[0], y: v[1], z: v[2] }
            })
        }
        fn material(&mut self) -> u32 {
            0
        }
        fn sample_dimensions(&mut self) -> Option<(u16, u16)> {
            Some((self.0.map_a.0, self.0.map_b.0))
        }
        fn vertex_samples(&mut self, indices: [u8; 3]) -> [[u8; 2]; 3] {
            indices.map(|i| self.0.samples[usize::from(i)])
        }
        fn sample_bytes(&mut self, first: i32, second: i32) -> [u8; 2] {
            [self.0.map_a.1[first as usize], self.0.map_b.1[second as usize]]
        }
    }

    /// A closed mesh (a subdivided octahedron stretched to a car's size) with outward faces and random samples and maps.
    fn mesh(g: &mut Lcg, n: usize) -> ZoneMap {
        let mut vertices: Vec<[f32; 3]> = vec![
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
        ];
        let mut faces: Vec<[usize; 3]> =
            vec![[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]];
        for _ in 0..n {
            let mut next = Vec::new();
            for [a, b, c] in faces.clone() {
                let mid = |vs: &mut Vec<[f32; 3]>, i: usize, j: usize| {
                    let (p, q) = (vs[i], vs[j]);
                    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
                    let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
                    vs.push([m[0] / l, m[1] / l, m[2] / l]);
                    vs.len() - 1
                };
                let (ab, bc, ca) = (mid(&mut vertices, a, b), mid(&mut vertices, b, c), mid(&mut vertices, c, a));
                next.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
            }
            faces = next;
        }
        let vertices: Vec<[f32; 3]> = vertices.iter().map(|v| [v[0] * 2.2, v[1] * 0.9, v[2] * 0.7 + 0.35]).collect();
        assert!(vertices.len() < 256);
        let samples: Vec<[u8; 2]> =
            vertices.iter().map(|_| [(g.next() * 255.0) as u8, (g.next() * 255.0) as u8]).collect();
        let map = |g: &mut Lcg, size: u16| {
            (size, (0..usize::from(size) * usize::from(size)).map(|_| (g.next() * 64.0) as u8).collect())
        };
        let (map_a, map_b) = (map(g, 16), map(g, 32));
        ZoneMap {
            vertices,
            faces: faces
                .iter()
                .map(|f| [f[0] as u8, f[1] as u8, f[2] as u8, 0, f[0] as u8, f[1] as u8, f[2] as u8])
                .collect(),
            samples,
            map_a,
            map_b,
        }
    }

    #[test]
    fn the_probe_gives_the_ports_face_sweep_bytes() {
        let mut g = Lcg(5);
        let zones = mesh(&mut g, 2);
        assert!(zones.vertices.len() < 256 && zones.has_maps());
        let (mut hits, mut misses) = (0, 0);
        for _ in 0..5000 {
            let p = [g.next() * 6.0 - 3.0, g.next() * 6.0 - 3.0, g.next() * 6.0 - 3.0];
            let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let scaled = if len <= 0.001 { [0.0; 3] } else { p.map(|x| x * (10.0 / len)) };
            let expected = sweep_faces(
                &mut Grid(&zones),
                Vec4 { x: scaled[0], y: scaled[1], z: scaled[2], w: 0.0 },
                Vec3 { x: 0.0, y: 0.0, z: 0.35 },
            )
            .and_then(|h| h.samples)
            .map_or((0, 0), |[a, b]| (a, b));
            assert_eq!(zones.probe(p), expected, "{p:?}");
            if expected == (0, 0) {
                misses += 1;
            } else {
                hits += 1;
            }
        }
        assert!(hits > 1000, "{hits} hits, {misses} misses");
    }
}

/// The wheel-load rules (`wheel`) against the port's step functions (`rbr_physics::wheel::axes`): the same words for the
/// same loads, bit for bit, over many steps at every level's share and at two car factors.
mod wheel_loads {
    use super::*;
    use rbr_physics::wheel::axes::{
        apply_hub_torque, steering_damage, top_mount_up_damage, HubDamageIn, Inclination, Trig,
    };
    use rerbr_car_damage::state::at;
    use rerbr_car_damage::wheel::WheelLoad;

    /// The hub rule never reads the angles' sine or cosine for its damage word.
    struct NoTrig;
    impl Trig for NoTrig {
        fn sin(&mut self, _: f32) -> f64 {
            0.0
        }
        fn cos(&mut self, _: f32) -> f64 {
            1.0
        }
    }

    /// The port's three rules as the step runs them on one wheel's `(up, steering, hub)` words, with the share `factor`.
    #[allow(clippy::too_many_arguments)]
    fn port_step(
        words: &mut (f32, f32, f32),
        factor: f32,
        limits: &rerbr_car_damage::wheel::Limits,
        load: WheelLoad,
    ) -> bool {
        let mut changed = false;
        if let Some(up) = top_mount_up_damage(factor * load.strut, limits.top_mount.0, limits.top_mount.1, words.0) {
            words.0 = up;
            changed = true;
        }
        let input = HubDamageIn {
            torque: factor * load.hub_torque,
            threshold: limits.hub.0,
            max_torque: limits.hub.1,
            hub_damage: words.2,
            inclination: Inclination { hub_damage: words.2, damage_angle: 0.0, axis_inclination: 0.0 },
        };
        if let Some(update) = apply_hub_torque(&mut NoTrig, &input) {
            words.2 = update.hub_damage;
            changed = true;
        }
        let (low, high, slope) = limits.steering;
        if let Some(rod) = steering_damage(factor * load.axle_pull, low, high, slope, words.1) {
            words.1 = rod;
            changed = true;
        }
        changed
    }

    #[test]
    fn the_rules_are_the_steps_at_every_level_and_two_cars() {
        for (k, level) in LEVELS.into_iter().enumerate() {
            for inverse_mass in [0.000_699_f32, 0.001_1] {
                let tuning = Tuning::from_inverse_mass(inverse_mass);
                let limits = tuning.wheel_limits();
                let mut state = DamageState::new(level, 1);
                let factor = state.f32(at::WHEEL_SHARES[0]);
                let mut port = [(0.0f32, 0.0f32, 0.0f32); 4];
                let mut g = Lcg(11 + k as u64);
                let mut worn = 0;
                for _ in 0..4000 {
                    let w = (g.next() * 4.0) as usize;
                    let mut scale = |max: f32| (g.next() * 1.4 * max) * if g.next() < 0.1 { -1.0 } else { 1.0 };
                    let load = WheelLoad {
                        strut: scale(80_000.0 * tuning.factor),
                        hub_torque: scale(70_000.0 * tuning.factor),
                        axle_pull: scale(70_000.0 * tuning.factor),
                    };
                    let want = port_step(&mut port[w], factor, &limits, load);
                    let got = rerbr_car_damage::wheel::wheel_load(&mut state, &limits, w, load, 1.0);
                    let at_w = |k| state.f32(at::WHEEL_RECORD + 0x38 * w as u32 + k).to_bits();
                    assert_eq!(
                        (at_w(0), at_w(8), at_w(0x10)),
                        (port[w].0.to_bits(), port[w].1.to_bits(), port[w].2.to_bits()),
                        "level {k}, car {inverse_mass}, wheel {w}, {load:?}"
                    );
                    // The port marks a change on any rule above its threshold; ours counts a changed word.
                    assert!(!got || want);
                    worn += usize::from(got);
                }
                assert_eq!(worn > 5, level != Level::Off, "level {k}: {worn} steps wore a word");
            }
        }
    }
}

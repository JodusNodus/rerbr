//! The damage handler's functors, impacts and ops (`crate::car_body::damage`, `layout::dmg_*`).

use crate::car_body::damage;
use crate::car_body::layout;
use crate::car_body::store::CarStore;
use crate::math::vec::Vec4;
use crate::mem::Mem;

use crate::step::events::Event;
use crate::step::Host;

/// `CCarDamageHandler::ImpactScale` (0x4ec140, slot 2): calls slot 1 with the length scaled by 0.08.
pub(crate) fn damage_impact_scale_at(host: &dyn Host, mem: &mut Mem, handler: u32, impact: layout::Impact) -> u32 {
    host.ran_direct();
    let mut calls = ImpactHost { host, mem: mem.clone() };
    super::on_car_in(host, mem, |m| layout::impact_scale(&mut calls, m, handler, impact))
}

struct ImpactHost<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl layout::ImpactCalls for ImpactHost<'_> {
    fn call(&mut self, target: u32, this: u32, impact: layout::Impact) -> u32 {
        assert_eq!(target, 0x4f12a0, "the damage handler's slot 1 is not E36DamageOps::Slot1");
        damage_slot1_at(self.host, &mut self.mem, this, impact)
    }
}

/// The impact path's calls (`layout::DamageHitCalls`): the handler's functors and the vector copy run here on the
/// image, each counted as a run; the emits go through the host as typed events with their payloads as values.
struct DamageHit<'a> {
    host: &'a dyn Host,
}

/// A damage functor of the handler: `this` and the four words of its call (`(a, b, c, tag)` or `(a, b, tag)`),
/// returning the impact's running value. The tables hold the functors' addresses; the dispatch is this match.
#[derive(Clone, Copy)]
enum Functor {
    Radiator,
    GrowCoolingWear,
    BendTopMount,
    FailDriveshaft,
    CrackWindshield,
    ChipWindshield,
    FailBrakeCircuit,
    FailDifferential,
    BreakHingedBody,
    BreakHingedLock,
    DrainOilPressure,
    FailWaterPump,
    FailStarter,
    CapClutch,
    BreakLamp1,
    BreakLamp2,
    BreakLamp3,
    BreakLamp4,
    BreakLamp5,
    BreakLamp6,
    WearGearbox,
    FailHydraulics,
    LeakOilCooler,
    SetBodyState,
    SecondZero,
    AlwaysZero,
    /// `E36DamageOps::RingStore` (0x4ef5f0): the speech functor.
    Speech,
}

impl Functor {
    fn run<S: CarStore>(self, mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
        match self {
            Functor::Radiator => layout::damage_radiator(mem, this, args),
            Functor::GrowCoolingWear => layout::grow_cooling_wear(mem, this, args),
            Functor::BendTopMount => layout::bend_top_mount(mem, this, args),
            Functor::FailDriveshaft => layout::fail_driveshaft(mem, this, args),
            Functor::CrackWindshield => layout::crack_windshield(mem, this, args),
            Functor::ChipWindshield => layout::chip_windshield(mem, this, args),
            Functor::FailBrakeCircuit => layout::fail_brake_circuit(mem, this, args),
            Functor::FailDifferential => layout::fail_differential(mem, this, args),
            Functor::BreakHingedBody => layout::break_hinged_body(mem, this, args),
            Functor::BreakHingedLock => layout::break_hinged_lock(mem, this, args),
            Functor::DrainOilPressure => layout::drain_oil_pressure(mem, this, args),
            Functor::FailWaterPump => layout::fail_water_pump(mem, this, args),
            Functor::FailStarter => layout::fail_starter(mem, this, args),
            Functor::CapClutch => layout::cap_clutch(mem, this, args),
            Functor::BreakLamp1 => layout::break_lamps_kind_1(mem, this, args),
            Functor::BreakLamp2 => layout::break_lamps_kind_2(mem, this, args),
            Functor::BreakLamp3 => layout::break_lamps_kind_3(mem, this, args),
            Functor::BreakLamp4 => layout::break_lamps_kind_4(mem, this, args),
            Functor::BreakLamp5 => layout::break_lamps_kind_5(mem, this, args),
            Functor::BreakLamp6 => layout::break_lamps_kind_6(mem, this, args),
            Functor::WearGearbox => layout::wear_gearbox(mem, this, args),
            Functor::FailHydraulics => layout::fail_hydraulics(mem, this, args),
            Functor::LeakOilCooler => layout::leak_oil_cooler(mem, this, args),
            Functor::SetBodyState => layout::set_body_state(mem, this, args),
            Functor::SecondZero => layout::second_zero(mem, this, args),
            Functor::AlwaysZero => layout::always_zero(mem, this, args),
            Functor::Speech => unreachable!("the speech functor runs through ring_store_at"),
        }
    }
}

/// The functor at the address `function` (the tables hold addresses).
fn functor_at(function: u32) -> Option<Functor> {
    Some(match function {
        0x4ec660 => Functor::Radiator,
        0x4ec720 => Functor::GrowCoolingWear,
        0x4eca00 => Functor::BendTopMount,
        0x4ecf20 => Functor::FailDriveshaft,
        0x4ecfa0 => Functor::CrackWindshield,
        0x4ecfe0 => Functor::ChipWindshield,
        0x4ec9a0 => Functor::FailBrakeCircuit,
        0x4ec7b0 => Functor::FailDifferential,
        0x4ecaa0 => Functor::BreakHingedBody,
        0x4ecb20 => Functor::BreakHingedLock,
        0x4ec890 => Functor::DrainOilPressure,
        0x4ec930 => Functor::FailWaterPump,
        0x4ec820 => Functor::FailStarter,
        0x4eceb0 => Functor::CapClutch,
        0x4ecbb0 => Functor::BreakLamp2,
        0x4ecc30 => Functor::BreakLamp1,
        0x4eccb0 => Functor::BreakLamp4,
        0x4ecd30 => Functor::BreakLamp3,
        0x4ecdb0 => Functor::BreakLamp5,
        0x4ece30 => Functor::BreakLamp6,
        0x4ed020 => Functor::WearGearbox,
        0x4ed0f0 => Functor::FailHydraulics,
        0x4ed160 => Functor::LeakOilCooler,
        0x4ed200 => Functor::SetBodyState,
        0x4ed2f0 => Functor::SecondZero,
        0x4ed300 => Functor::AlwaysZero,
        0x4ef5f0 => Functor::Speech,
        _ => return None,
    })
}

/// `E36DamageOps::RingStore` (0x4ef5f0): the speech functor.
fn ring_store_at<S: CarStore>(host: &dyn Host, mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    host.ran_direct();
    let mut hit = DamageHit { host };
    layout::ring_store(&mut hit, mem, this, args)
}

impl layout::DamageHitCalls for DamageHit<'_> {
    fn functor<S: CarStore>(&mut self, mem: &mut S, function: u32, this: u32, args: [u32; 4]) -> u32 {
        match functor_at(function) {
            Some(Functor::Speech) => ring_store_at(self.host, mem, this, args),
            Some(kind) => {
                self.host.ran_direct();
                kind.run(mem, this, args)
            }
            None => unreachable!("{function:#x}: the damage handler's functor table holds no such function"),
        }
    }

    fn copy_vec4<S: CarStore>(&mut self, mem: &mut S, dst: u32, value: Vec4) {
        // `E01Vec4::CopyFrom`, counted as its run: the value is the source's row. Word by word through the
        // store, so the handler's typed home takes them (`Vec4::store` writes the raw image).
        self.host.ran_direct();
        for (k, lane) in [value.x, value.y, value.z, value.w].into_iter().enumerate() {
            mem.set_f32(dst + 4 * k as u32, lane);
        }
    }

    fn emit_damage(&mut self, words: [u32; layout::DAMAGE_PAYLOAD_WORDS]) {
        // An empty emit leaves nothing a later read sees (the guard goes 1 then 0): counted, then the typed event.
        self.host.ran_direct();
        let mut payload = [0u8; crate::step::runner::PARTICLE_EVENT_BYTES];
        for (k, word) in words.iter().enumerate() {
            payload[4 * k..4 * k + 4].copy_from_slice(&word.to_le_bytes());
        }
        self.host.event(Event::CarDamage(payload));
    }

    fn emit_engine_fire(&mut self) {
        self.host.ran_direct();
        self.host.event(Event::EngineFire);
    }

    fn emit_speech(&mut self, code: u32) {
        self.host.ran_direct();
        self.host.event(Event::Speech { code });
    }
}

/// `E36DamageOps::Slot1` (0x4f12a0): the impact on a zone.
pub(crate) fn damage_slot1_at(host: &dyn Host, mem: &mut Mem, handler: u32, impact: layout::Impact) -> u32 {
    host.ran_direct();
    let tuning = damage_tuning(host, mem);
    let mut hit = DamageHit { host };
    super::on_car_in(host, mem, |m| layout::apply_impact(&mut hit, m, handler, impact, tuning))
}

/// The calls `E36DamageOps::InitTables` and `Slot4` make to the original signal and vector helpers.
struct DamageOps<'a>(&'a dyn Host);

impl layout::DamageOpsCalls for DamageOps<'_> {
    fn call<S: CarStore>(&mut self, mem: &mut S, callee: u32, this: u32, args: &[u32]) {
        // The boot-only init emit has no host consumer; the damage emit goes as a typed event.
        match callee {
            0x4ef350 => self.0.ran_direct(),
            0x4ef1d0 => {
                self.0.ran_direct();
                self.0.event(Event::CarDamage(std::array::from_fn(|k| mem.u8(args[0] + k as u32))));
            }
            0x4ef720 => {
                self.0.ran_direct();
                damage::add_functor(mem, this, args[0] as i32, args[1], args[2], args[3]);
            }
            0x4ef910 => {
                self.0.ran_direct();
                layout::init_damage_ops_tables(self, mem, this);
            }
            0x465d80 => {
                self.0.ran_direct();
                let v = crate::math::vec::clear_vec4();
                for (k, lane) in [v.x, v.y, v.z, v.w].into_iter().enumerate() {
                    mem.set_f32(this + 4 * k as u32, lane);
                }
            }
            0x43c5b0 => {
                // `E01Vec4::CopyFrom`, word by word through the store (the handler's vectors are its typed object's).
                self.0.ran_direct();
                for k in 0..4 {
                    let word = mem.u32(args[0] + 4 * k);
                    mem.set_u32(this + 4 * k, word);
                }
            }
            _ => unreachable!("Slot4 calls no other helper ({callee:#x})"),
        }
    }
}

/// `E36DamageOps::Slot4` (0x4f1000) on `damage`: `CCar::UpdateMrr`'s damage slot 4.
pub(super) fn damage_level_fractions_at(host: &dyn Host, mem: &mut Mem, damage: u32) {
    host.ran_direct();
    let esp = host.call_esp(0);
    let mut calls = DamageOps(host);
    super::on_car_in(host, mem, |m| layout::damage_level_fractions(&mut calls, m, damage, esp - 0x40));
}

/// Per-car damage thresholds. The boot's runtime holds the gate (NGP patches it into the immediate at 0x4f13a7). The
/// impact threshold is NGP's data word 0x1017130c.
pub(crate) fn damage_tuning(host: &dyn Host, mem: &Mem) -> crate::car_body::damage::DamageTuning {
    crate::car_body::damage::DamageTuning {
        engine_gate_limit: mem.ngp_runtime().expect("an NGP image has the boot's runtime").damage_gate_limit(),
        emit_impact: host.typed().defs.ngp().emit_impact,
    }
}

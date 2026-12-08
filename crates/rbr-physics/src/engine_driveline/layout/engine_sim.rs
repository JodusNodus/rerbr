//! The engine sim steps (`E43EngineSim`, `CEngine::Sim80D0`, the dampers and the turbo energy step).

use super::drive_objects::Lane;
use super::engine_calls::{
    abs_rpm_term, clamp_keep_nan, compliance, exhaust_blend_at, merge_into, pedal_cosine, rev_gate, slot_roll,
    torque_curve,
};
use super::engine_definition::{
    cylinder_count, cylinder_phase, oil_capacity, turbo, HeatDef, InletDef, TurboDef, BACK_PRESSURE_CURVE, BAND_TABLE,
    BOOST_TABLE, COOLANT_HEAT, CURVE_KNOTS, ENGINE_HEAT_CAPACITY, FLOW_TABLE, FLOW_TABLE_LEN, VE_CURVE,
};
use super::engine_objects::{EngineObjects, EngineOptions, EngineOwn, EngineState, EngineTuning, LoadDef};

use crate::engine_driveline::store::EngineStore;
use crate::engine_driveline::{engine, sim};
use crate::fpu;
use crate::math::le_or_unordered;
use crate::ntweak::DIRTY;
use crate::physics_core::layout::{PHYSICS_GLOBAL, SIGNAL_MANAGER};
use crate::spring_damper::store::DamperBlocks;
use crate::spring_damper::{self, BlendTerms, UpdateTerms, WeightedValue};
use crate::store::Raw;

/// `Sim8E20`'s cycle factor (0x73b6f4): 20.371832.
const CYCLE_FACTOR: f32 = 20.371_832;

/// `E43EngineSim::Sim8D90` (0x518d90, thiscall `(x, y)`, x87 return): the intake entry update. The table entry `x` (`state+0x88+0x38 x`: the
/// key, then the value) takes the key `y` plus the definition's lane word for `x` (`+0x108+0x40 x`). When that key
/// is below the entry's old key, the entry is reset by the host first, and the change is taken from the reset value.
/// The host writes the entry, so the old value is read again after the call.
pub fn intake_entry_update<S: EngineStore>(
    host: &mut impl engine::IntakeResetHost,
    mem: &mut S,
    this: u32,
    x: u32,
    y: u32,
) -> f64 {
    let objects = EngineObjects::at(mem, this);
    let at = objects.state + 0x88 + 0x38 * x;
    let key = engine::entry_key(cylinder_phase(mem, objects.def, x), y);
    let mut extra = 0.0;
    if key < mem.u32(at) {
        let reset = exhaust_blend_at(mem, this, 0xff, at);
        extra = fpu::round_x87(reset - f64::from(mem.f32(at + 4))) as f32;
        host.intake_state_reset(this, x);
    }
    let blend = exhaust_blend_at(mem, this, key, at);
    let old = mem.f32(at + 4);
    mem.set_u32(at, key);
    mem.set_f32(at + 4, blend as f32);
    engine::entry_change(blend, old, extra)
}

/// `E43EngineSim::Sim8E20` (0x518e20, thiscall `(a, b)`, st0): one engine step. The throttle `b` is clamped to
/// ±1151.9 (a NaN stays) and moves the state's `+0x184` and `+0x188`. The crank step (`crank_tick`) gives the cycle count
/// and the delta. With no cycle, `b` is the sum of the per-entry terms; with a cycle, `b` is the `Sim8D90` resets over
/// the entries divided by the delta. Then the misfire roll, the sound (`Emit`), the torque sum, the two averages at
/// `+0x210` and `+0x220`, the graphs (when the options' bit 0x200 is set), and `Sim8890` and `Sim8B20` on every tenth and
/// twentieth cycle. Returns the sum `g9 + b` the asm leaves in st0 (the reference C++ says `b`).
pub fn engine_step<S: EngineStore>(
    host: &mut impl engine::EngineStepHost,
    mem: &mut S,
    this: u32,
    a: f32,
    b_in: f32,
    tuning: &EngineTuning,
) -> f32 {
    let mut b = if -1_151.917_36 > b_in {
        -1_151.917_36
    } else if b_in > 1_151.917_36 {
        1_151.917_36
    } else {
        b_in
    };
    let objects = EngineObjects::at(mem, this);
    let (d, s) = (objects.def, objects.state);
    set_dirty(mem, s + 0x228);
    mem.set_u32(s + 0x234, mem.u32(s + 0x234).wrapping_add(1));
    mem.set_f32(s + 0x184, b);
    mem.set_f32(s + 0x188, mem.f32(s + 0x184) * 0.3 + mem.f32(s + 0x188) * 0.7);
    mem.set_u32(s + 0x30, mem.u32(this + 0x20));
    mem.set_u32(s + 0x2c, mem.u32(s + 0x188));
    if turbo(mem, d) {
        turbo_energy_step(mem, this, a, tuning);
    }
    let (cycles, delta) = crank_tick(mem, this, a * b);
    mem.set_f32(this + 0x10, delta);
    let count = cylinder_count(mem, d);
    b = 0.0;
    if cycles < 1 {
        // The cylinders' entries in the state (stride 0x38), each the blend of the exhaust rows below and at its key.
        let mut entry_sum = 0.0;
        let mut at = 0;
        for k in 0..count {
            let mut row_index = cylinder_phase(mem, d, k).wrapping_add(mem.u32(s + 0x17c)) & 0xff;
            mem.set_u32(s + 0x88 + at, row_index);
            if row_index == 0 {
                row_index = 1;
            }
            let (lower, upper) = (mem.exhaust_row(d, row_index - 1), mem.exhaust_row(d, row_index));
            let zero = mem.f32(s + at + 0x90) == 0.0;
            let upper_base = if zero {
                upper[2] * mem.f32(s + at + 0x9c)
                    + upper[1] * mem.f32(s + at + 0x98)
                    + mem.f32(s + at + 0x94) * upper[0]
            } else {
                upper[3]
            };
            let lower_base = if zero {
                lower[2] * mem.f32(s + at + 0x9c)
                    + lower[1] * mem.f32(s + at + 0x98)
                    + mem.f32(s + at + 0x94) * lower[0]
            } else {
                lower[3]
            };
            let (input7, input9) = (mem.f32(s + at + 0xa4), mem.f32(s + at + 0xac));
            let (input10, input11, input8) = (mem.f32(s + at + 0xb0), mem.f32(s + at + 0xb4), mem.f32(s + at + 0xa8));
            entry_sum += (((upper[7] * input7 + upper_base) * input9
                + upper[5] * input10
                + upper[4] * input11
                + upper[6] * input8)
                - ((lower[7] * input7 + lower_base) * input9
                    + lower[5] * input10
                    + lower[4] * input11
                    + lower[6] * input8))
                * CYCLE_FACTOR;
            b = entry_sum;
            at += 0x38;
        }
    } else {
        let mut reset_sum = 0.0;
        for k in 0..count {
            let y = mem.u32(s + 0x17c);
            let g = intake_entry_update(host, mem, this, k, y);
            reset_sum = fpu::round_x87(g + f64::from(reset_sum)) as f32;
        }
        b = reset_sum / delta;
    }
    misfire_roll(mem, this, a);
    host.emit(s + 0x2c);
    let torque = engine_torque(mem, this, a);
    let sum = torque + b;
    let signed_sum = mem.f32(s + 0x184) * sum;
    let average = mem.f32(s + 0x210) * 0.95 + sum * 0.050_000_012;
    set_dirty(mem, s + 0x204);
    mem.set_f32(s + 0x210, average);
    let scaled_sum = signed_sum * 0.050_000_012;
    let average = mem.f32(s + 0x220) * 0.95 + scaled_sum;
    set_dirty(mem, s + 0x214);
    mem.set_f32(s + 0x220, average);

    let g = mem.u32(PHYSICS_GLOBAL);
    if mem.u32(mem.u32(g + 0x24) + 0x160e0) & 0x200 != 0 {
        if mem.u32(g + 0x58) == 0 {
            let values = [mem.f32(s + 0x220) * 0.001_36, mem.f32(s + 0x210) * 0.737_463_2, mem.f32(s + 0x210)];
            for v in values {
                // The asm's three compares log an unordered value too, unlike the C++'s `(v < 0 || 2^31 <= v)` test.
                if v.is_nan() || v < -2_147_483_648.0 {
                    host.floor_log(v);
                }
            }
        }
        host.graph_push(mem.u32(s + 0x274), sum * 0.001_869_158_9);
        host.graph_push(mem.u32(s + 0x278), mem.f32(s + 0x220) * 4.484_305e-6);
    }
    let cycle = mem.u32(s + 0x234);
    if cycle.is_multiple_of(10) {
        heat_step(host, mem, this, a * 10.0, tuning);
    }
    if cycle.is_multiple_of(20) {
        fuel_air_terms(mem, this, a * 20.0);
    }
    sum
}

/// `NTweak::CBase::SetDirty` (0x52f450) on the tweak at `at`, through the store's words (the engine's typed state holds
/// its dirty words).
fn set_dirty<S: Raw>(mem: &mut S, at: u32) {
    mem.set_u32(at + DIRTY, 1);
}

/// The magnitude as `Sim80D0` takes it (`if (f <= 0) f = 0 - f`).
fn magnitude(v: f32) -> f32 {
    if v <= 0.0 {
        0.0 - v
    } else {
        v
    }
}

/// `CEngine::Sim80D0` (0x5180d0, thiscall `(i)`): the table entry `i` (`state+0x88+0x38 i`) is recomputed from the
/// damper, the torque curve and the rev gate, then slot `i` rolls (`slot_roll`). Returns that roll's eax. The asm takes
/// an unordered compare as true (`le_or_unordered`), which only matters for NaN.
pub fn intake_state_reset<S: EngineStore>(mem: &mut S, this: u32, i: u32, tuning: &EngineTuning) -> u32 {
    let objects = EngineObjects::at(mem, this);
    let (d, s, o) = (objects.def, objects.state, objects.options);
    let inlet = InletDef::load(mem, d);
    let air = tuning.air;
    let p = s + 0x88 + 0x38 * i;
    mem.set_u32(p, 0);
    mem.set_f32(p + 4, 0.0);
    pedal_cosine(mem, this);
    if !inlet.turbo {
        Lane { dirty: 1, value: air.pressure }.store(mem, s + 0x1ac);
        Lane { dirty: 1, value: air.temperature }.store(mem, s + 0x19c);
        mem.set_f32(p + 0x28, air.pressure_115);
    } else {
        if mem.f32(p + 0x18) != 0.0 {
            let mut block = UpdateTerms {
                scale: mem.f32(p + 0x18),
                numerator: 0.0,
                denominator: mem.f32(p + 0x24) * 4.75,
                response: inlet.cylinder_volume,
            };
            spring_damper::solve_numerator(&mut block, 287.0);
            // The original's four-word block is the same four words read as the blend terms.
            let source = BlendTerms {
                weight: block.scale,
                value: block.numerator,
                response: block.denominator,
                scale: block.response,
            };
            let mut target = DamperBlocks::load_blend_terms(mem, s + 0x70);
            spring_damper::combine(&mut target, source, 287.0);
            DamperBlocks::store_blend_terms(mem, s + 0x70, target);
            mem.set_f32(s + 0x1dc, block.numerator);
        }
        mem.set_f32(p + 0x28, mem.f32(s + 0x78) * 1.15);
        Lane { dirty: 1, value: mem.f32(s + 0x68) }.store(mem, s + 0x1ac);
        Lane { dirty: 1, value: mem.f32(s + 0x64) }.store(mem, s + 0x19c);
    }
    mem.set_f32(p + 0x20, 0.0);
    mem.set_f32(p + 0x2c, air.pressure_0987);
    mem.set_f32(p + 0x1c, 0.0);

    let rate = mem.f32(s + 0x184);
    let eta = sim::curve_eta(&mem.curve_knots(d + VE_CURVE, CURVE_KNOTS), rate) as f32;
    let mut flow_lerp = 1.0;
    if 0.01 < magnitude(rate) && 0.001 < eta {
        let speed = magnitude(mem.f32(s + 0x188));
        // x87: the product and its root, stored.
        let root = fpu::round_x87(fpu::round_x87(f64::from(mem.f32(s + 0x1a8)) * 287.0).sqrt()) as f32;
        let x = ((inlet.inlet_flow_coefficient / speed) * inlet.inlet_area * mem.f32(this + 0x30) * root)
            / (inlet.cylinder_volume * eta);
        flow_lerp = sim::table_lerp(&mem.f32_table(d + FLOW_TABLE, FLOW_TABLE_LEN), x, 0.0, 2.0) as f32;
    }
    let entry_flow = mem.f32(s + 0x1b8) * (flow_lerp * eta);
    mem.set_f32(p + 0x24, entry_flow);
    Lane { dirty: 1, value: mem.f32(s + 0x1b8) * flow_lerp }.store(mem, s + 0x1cc);

    let x87 = fpu::round_x87;
    let damped = x87(spring_damper::curve(flow_lerp * eta) * f64::from(inlet.cylinder_volume)) as f32;
    let damped = if !inlet.turbo {
        damped * air.density
    } else {
        let pf = s + 0x60;
        let damped = x87(x87(f64::from(damped) / f64::from(mem.f32(s + 0x6c))) * f64::from(mem.f32(pf))) as f32;
        spring_damper::layout::relax(mem, pf, damped, 287.0);
        damped
    };
    mem.set_f32(p + 0x18, damped);
    let torque = if damped == 0.0 {
        0.0
    } else {
        let q = (inlet.cylinder_volume * entry_flow) / (damped * 287.0);
        if q < 0.0 {
            0.0
        } else if 800.0 < q {
            800.0
        } else {
            q
        }
    };
    torque_curve(mem, this, torque, p);
    mem.set_f32(p + 0x1c, 0.0);
    mem.set_f32(s + 0x1e0, torque);

    let gate = rev_gate(mem, this, tuning) as f32;
    let tenth = mem.f32(p + 0x18) * 0.1;
    let mut rise = tenth * gate;
    if 2.0 <= gate {
        rise += 0.0005;
    }
    let rng_at = mem.u32(objects.options);
    let seed = mem.u32(rng_at);
    let random = engine::next_random(seed);
    mem.set_u32(rng_at, random);

    let fraction = (entry_flow - 500.0) * 0.000_232_558_14;
    let flow_share = if fraction < 0.0 {
        0.0
    } else if 1.0 < fraction {
        1.0
    } else {
        fraction
    };
    let stall_term = mem.f32(o + 0x10 * i + 8) * 1.428_571_5;
    // The asm compares the draw here: it reads the slot the draw went to (`[esp+0x14]`), since the `pop ebp` before the
    // compare moves the frame by 4 bytes. It takes the `set` branch when a compare is unordered (NaN), as
    // `le_or_unordered` does.
    let draw = (random % 100_001) as f32 * 0.000_01;
    let set = mem.u32(s + 0x168 + 4 * i) == 0
        || le_or_unordered(draw, (1.0 - flow_share * 0.995) + stall_term * stall_term)
        || le_or_unordered(mem.f32(s + 0x188), tuning.misfire_speed)
        || mem.f32(o + 0x10 * i + 0x10) == 0.0
        || le_or_unordered(gate, 0.5)
        || mem.u32(o + 0x74) == 0;
    if set {
        mem.set_f32(p + 0x8, 1.0);
        mem.set_f32(p + 0xc, 0.0);
        mem.set_f32(p + 0x10, 0.0);
        mem.set_f32(p + 0x14, 0.0);
        if i < 4 {
            mem.set_u32(s + 0x4c + 4 * i, 0);
        }
    } else {
        sim::split_unit_fraction(0.95).store(mem, p);
        if i < 4 {
            mem.set_u32(s + 0x4c + 4 * i, 1);
        }
        mem.set_f32(s + 0x238, tenth * tuning.misfire_heat + mem.f32(s + 0x238));
        if le_or_unordered(gate, 1.0) {
            return slot_roll(mem, this, i);
        }
        rise -= tenth;
    }
    mem.set_f32(s + 0x10, rise + mem.f32(s + 0x10));
    slot_roll(mem, this, i)
}

/// `CEngine::SimE060` (0x50e060, thiscall): the smoothed damper step (`engine::smooth_damper`) on the blend table at
/// `table` and the block at `block_at` (name ours). `abc` is the key, the ratio and the scale; `dt` is the step. Returns the `g`.
pub fn smooth_damper<S: EngineStore>(mem: &mut S, this: u32, abc: [f32; 3], table: u32, dt: f32, block_at: u32) -> f32 {
    let objects = EngineObjects::at(mem, this);
    let table = mem.blend_table(table);
    let mut block = DamperBlocks::load_blend_terms(mem, block_at);
    let mut state = EngineState::load(mem, objects.state);
    let g = engine::smooth_damper(&table, abc[0], abc[1], abc[2], dt, &mut block, &mut state.smoothed);
    DamperBlocks::store_blend_terms(mem, block_at, block);
    state.store(mem, objects.state);
    g
}

/// `CEngine::SimE1F0` (0x50e1f0, thiscall): the solved damper step (`engine::solve_damper`) on the table at `table`
/// and the relaxation block at `block_at` (name ours). `ab` is the key and the ratio; `dt` is the step. Returns the output. NGP
/// retargets its `DamperSolve` (0x50e2f8) to the wrapper that solves against the air pressure.
pub fn solve_damper<S: EngineStore>(
    mem: &mut S,
    this: u32,
    ab: [f32; 2],
    table: u32,
    dt: f32,
    block_at: u32,
    tuning: &EngineTuning,
) -> f32 {
    let objects = EngineObjects::at(mem, this);
    let table = mem.blend_table(table);
    let mut block = DamperBlocks::load_relaxation(mem, block_at);
    let mut state = EngineState::load(mem, objects.state);
    let v = engine::solve_damper(&table, ab[0], ab[1], dt, &mut block, &mut state.solved, tuning.air.pressure);
    DamperBlocks::store_relaxation(mem, block_at, block);
    state.store(mem, objects.state);
    v
}

/// `E43EngineSim::Sim7D30` (0x517d30, thiscall `(x)`): the damper and load stage. Two `DamperSolve`s, the `SimE060`
/// and `SimE1F0` steps (their `g` outputs feed the energy term), then the rate `+0x5c` is the square root of the
/// energy over the definition's inertia (x87), clamped to 0..20943.951, or 0 when the energy is not positive. Returns eax:
/// the definition's pointer when the energy is positive, the state's otherwise. The C++ and asm agree; NaN inputs
/// take the other branch here where the original's unordered compares do (not reproduced).
pub fn turbo_energy_step<S: EngineStore>(mem: &mut S, this: u32, x: f32, tuning: &EngineTuning) -> u32 {
    let air = tuning.air;
    let pressure = air.pressure;
    let objects = EngineObjects::at(mem, this);
    let (d, s, o) = (objects.def, objects.state, objects.options);
    let turbo = TurboDef::load(mem, d);
    let mut energy = turbo.inertia * mem.f32(s + 0x5c) * mem.f32(s + 0x5c) * 0.5;
    let onset = turbo.min_blow_off_pressure;
    let excess = mem.f32(s + 0x68) - mem.f32(s + 0x1d8);
    let (excess_ratio, excess_flow) = if excess <= onset || mem.f32(s + 0x68) <= pressure {
        (0.0, 0.0)
    } else {
        let excess_ratio = if excess <= turbo.max_blow_off_pressure {
            ((excess - onset) * turbo.blow_off_coefficient) / (turbo.max_blow_off_pressure - onset)
        } else {
            turbo.blow_off_coefficient
        };
        (excess_ratio, (mem.f32(s + 0x68) - pressure) * excess_ratio * 0.05)
    };
    let gate = mem.f32(o + 0x64);
    let gate_flow = if gate == 0.0 || mem.f32(s + 0x68) <= pressure {
        0.0
    } else {
        turbo.hosing_loss * gate * (mem.f32(s + 0x68) - pressure) * 0.05
    };
    // NGP's `DamperSolve` wrapper (0x10060230) solves against the air pressure instead of the pushed 101300.
    spring_damper::layout::solve(mem, s + 0x60, (excess_flow + gate_flow) * x, pressure, 287.0);
    mem.set_f32(s + 0x38, mem.f32(s + 0x68) * air.inv_pressure);
    mem.set_u32(s + 0x34, mem.u32(s + 0x5c));
    mem.set_f32(s + 0x44, excess_flow);
    mem.set_f32(s + 0x48, excess_ratio);

    let eta = sim::curve_eta(&mem.curve_knots(d + BACK_PRESSURE_CURVE, CURVE_KNOTS), mem.f32(s + 0x184));
    let band_bottom = eta as f32 - tuning.band[0];
    let band_top = fpu::round_x87(eta + f64::from(tuning.band[1])) as f32;
    // NGP's code patch at 0x517ec6 reads the band's level from `+0x78` (1.02: `+0x68`).
    let level = mem.f32(s + 0x78);
    let band_flow = if level <= band_bottom || mem.f32(s + 0x78) <= pressure {
        0.0
    } else {
        let ratio = if level <= band_top {
            ((level - band_bottom) * turbo.waste_gate_coefficient) / (band_top - band_bottom)
        } else {
            turbo.waste_gate_coefficient
        };
        (mem.f32(s + 0x78) - pressure) * ratio * 0.05
    };
    spring_damper::layout::solve(mem, s + 0x70, band_flow * x, pressure, 287.0);

    let rate = mem.f32(s + 0x5c);
    let boost = [rate, mem.f32(s + 0x68) * air.inv_pressure, 293.140_01];
    let smoothed = smooth_damper(mem, this, boost, d + BOOST_TABLE, x, s + 0x60);
    let band = [rate, mem.f32(s + 0x78) * air.inv_pressure];
    let solved = solve_damper(mem, this, band, d + BAND_TABLE, x, s + 0x70, tuning);
    let rate = mem.f32(s + 0x5c);
    energy += (solved + smoothed) - (turbo.square_friction * rate * rate + turbo.linear_friction * rate) * x;
    if 0.0 < energy {
        // x87: the quotient and the root round to the precision control (53 bits under NGP).
        let half = fpu::round_x87(f64::from(energy) / f64::from(turbo.inertia));
        let root = fpu::round_x87((half + half).sqrt()) as f32;
        let root = if root < 0.0 {
            0.0
        } else if 20_943.951 < root {
            20_943.951
        } else {
            root
        };
        mem.set_f32(s + 0x5c, root);
        return d;
    }
    mem.set_u32(s + 0x5c, 0);
    s
}

/// `E43EngineSim::Sim8610` (0x518610, thiscall `(x)`, ret 4): the overheat step (named by use: `heat_step` runs it
/// when the coolant temperature `+0x28` is above the definition's `+0x2774`). It moves the two slots of the state
/// (`+0x1c`, `+0x24`) by at most the rate and the limits, merges the two weighted values into them (`DamperMerge`
/// twice), and adds the step to `this+0x58`. Its lerp is `InitRealLerp` (0x50f010): `(b - a) * c + a`
/// with `a = def+0x27ac`, `b = def+0x27bc` and `c` the options' `1 - level` (`level` at `+0x54`) rounded to f32 (the x87 store). Returns the
/// `eax` the original leaves: the options block when the gate is off, else the state.
pub fn overheat_step<S: EngineStore>(mem: &mut S, this: u32, x: f32) -> u32 {
    let objects = EngineObjects::at(mem, this);
    let (s, o) = (objects.state, objects.options);
    if mem.u32(o + 0x48) == 0 {
        return o;
    }
    let cooling = HeatDef::load(mem, objects.def);
    let slot_a = mem.f32(s + 0x1c);
    let mut t = cooling.water_pump_flow * x;
    if t > slot_a {
        t = slot_a;
    }
    let max = cooling.coolant_mass_max;
    if t > max {
        t = max;
    }
    let (m1_value, m2_value) = (mem.f32(s + 0x20), mem.f32(s + 0x28));
    mem.set_f32(s + 0x1c, slot_a - t);
    let spill = t - (max - mem.f32(s + 0x24));
    // Unordered compares take the `0 <= spill` branch, so a NaN keeps `spill` (the asm's `jbe`).
    let mut moved = if spill < 0.0 {
        0.0
    } else if spill > t {
        t
    } else {
        spill
    };
    mem.set_f32(s + 0x24, mem.f32(s + 0x24) - moved);
    let level = mem.f32(o + 0x54);
    let a = cooling.radiator_mass_min;
    let q = (cooling.radiator_mass_max - a) * (1.0 - level) + a;
    if level == 0.0 || !(mem.f32(s + 0x1c) > q) {
        mem.set_f32(s + 0x40, 0.0);
    } else {
        let v = clamp_keep_nan(level, 1.0);
        mem.set_f32(s + 0x40, (v / x) * moved);
        moved *= 1.0 - v * 0.1;
    }
    merge_into(mem, WeightedValue { weight: t, value: m1_value }, s + 0x24);
    merge_into(mem, WeightedValue { weight: moved, value: m2_value }, s + 0x1c);
    mem.set_f32(s + 0x24, clamp_keep_nan(mem.f32(s + 0x24), max));
    mem.set_f32(s + 0x1c, clamp_keep_nan(mem.f32(s + 0x1c), cooling.radiator_heat_mass_max));
    let total = mem.f32(this + 0x58) + t;
    set_dirty(mem, this + 0x4c);
    mem.set_f32(this + 0x58, total);
    s
}

/// `CEngine::SimE370` (0x50e370, thiscall `(a)`): the crank step at time `a`. Returns the cycle count and the delta the
/// original stores through its two out pointers.
pub fn crank_tick<S: EngineStore>(mem: &mut S, this: u32, a: f32) -> (i32, f32) {
    let objects = EngineObjects::at(mem, this);
    let mut state = EngineState::load(mem, objects.state);
    let out = engine::crank_tick(&mut state, a);
    state.store(mem, objects.state);
    out
}

/// `CEngine::SimE520` (0x50e520, thiscall `(a)`): the misfire roll at `a` (`engine::misfire_roll`) (name ours). The LCG word is
/// the options block's, and a misfire sets the engine's level.
pub fn misfire_roll<S: EngineStore>(mem: &mut S, this: u32, a: f32) {
    let objects = EngineObjects::at(mem, this);
    let seed_at = mem.u32(objects.options);
    let mut seed = mem.u32(seed_at);
    let mut state = EngineState::load(mem, objects.state);
    let level = engine::misfire_roll(&mut state, &mut seed, a);
    mem.set_u32(seed_at, seed);
    state.store(mem, objects.state);
    if let Some(level) = level {
        let mut fields = EngineOwn::load(mem, this);
        fields.misfire_level = level;
        fields.store(mem, this);
    }
}

/// `CEngine::SimE660` (0x50e660, thiscall `(a)`, st0): the torque sum at `a`.
pub fn engine_torque<S: EngineStore>(mem: &mut S, this: u32, a: f32) -> f32 {
    let objects = EngineObjects::at(mem, this);
    let def = LoadDef::load(mem, objects.def);
    let options = EngineOptions::load(mem, objects.options);
    let mut state = EngineState::load(mem, objects.state);
    let st0 = engine::torque_sum(&def, &options, &mut state, a);
    state.store(mem, objects.state);
    st0
}

/// `E43EngineSim::Sim8890` (0x518890, thiscall `(x)`, void): the engine's heat step, between the engine (`+0x23c`),
/// the coolant (`+0x28`), the radiator (`+0x20`) and the air. The first spring-damper step moves
/// the state's `+0x24` and the definition's accumulator, and `DamperAccumA` takes the rest of `+0x238` into `+0x23c`.
/// The second step moves `+0x1c` from the car's walk: the object from slot 12 (`S30`) and the point `MB560` transforms
/// it to (the host calls). Then `Sim8610` runs when `+0x28` is above the definition's `+0x2774`, both slots are clamped,
/// and the engine's four outputs (`+0x198`, `+0x64`, `+0x68`, `+0x6c`) take the reciprocal of `x` times their terms.
/// Returns the state, the `eax` the original leaves.
pub fn heat_step<S: EngineStore>(
    host: &mut impl engine::CarWalkHost,
    mem: &mut S,
    this: u32,
    x: f32,
    tuning: &EngineTuning,
) -> u32 {
    let objects = EngineObjects::at(mem, this);
    let (d, s) = (objects.def, objects.state);
    let cooling = HeatDef::load(mem, d);
    let x87 = fpu::round_x87;
    let mut engine_heat = 0.0;
    let mut radiator_heat = 0.0;
    if 0.001 < mem.f32(s + 0x24) {
        let (transfer, area) = (cooling.heat_transfer, cooling.coolant_duct_area);
        let g = spring_damper::heat_flow(mem.f32(s + 0x23c), mem.f32(s + 0x28), transfer, area);
        engine_heat = x87(g * x as f64) as f32;
        spring_damper::layout::accumulate_heat_scaled(mem, d + COOLANT_HEAT, engine_heat, s + 0x24);
    }
    let heat = mem.f32(s + 0x238) - engine_heat;
    spring_damper::layout::accumulate_heat(mem, d + ENGINE_HEAT_CAPACITY, heat, s + 0x23c);
    if 0.001 < mem.f32(s + 0x1c) {
        let car = mem.u32(s + 0xc);
        let start = if car.wrapping_add(0x1b0) == 0 { 0 } else { car + 0x1c0 };
        let u = host.walk_object(car);
        let v = host.transform_point(start, u);
        let airflow = engine::lateral_term(cooling.airflow_axis, v);
        let travel = engine::travel_fraction(mem.f32(s + 0x1c), cooling.radiator_mass_min, cooling.radiator_mass_max);
        // NGP retargets this call (0x518a32) to its `DamperStep1` with the air temperature (0x1004d2f0).
        let cooling_rate = cooling.velocity_air_cooling * airflow + cooling.base_air_cooling;
        let (a, c, k) = (mem.f32(s + 0x20), cooling_rate, travel * cooling.radiator_area);
        let g = f64::from(crate::tyre::heat_transfer::heat_flow_to_air(a, 293.140_01, c, k, tuning.air.temperature));
        radiator_heat = x87(g * x as f64) as f32;
        spring_damper::layout::accumulate_heat_scaled(mem, d + COOLANT_HEAT, -radiator_heat, s + 0x1c);
    }
    if cooling.thermostat_opening < mem.f32(s + 0x28) {
        overheat_step(mem, this, x);
    }
    let clamped_a = spring_damper::layout::clamp_value(mem, d + COOLANT_HEAT, s + 0x1c);
    let inv = 1.0 / x;
    let clamped_b = spring_damper::layout::clamp_value(mem, d + COOLANT_HEAT, s + 0x24);
    let sum = x87(clamped_b as f64 + clamped_a as f64);
    mem.set_f32(this + 0x198, x87(sum * inv as f64) as f32);
    mem.set_f32(this + 0x68, inv * mem.f32(s + 0x238));
    mem.set_f32(this + 0x64, inv * radiator_heat);
    mem.set_f32(this + 0x6c, inv * engine_heat);
    mem.set_f32(s + 0x238, 0.0);
    s
}

/// `E43EngineSim::Sim8B20` (0x518b20, thiscall `(x)`, ret 4): the fuel and air terms from the abs-rpm term `Sim410`, and
/// the throttle at `this+0x78` (name ours). Returns the options block, the `eax` the original leaves.
pub fn fuel_air_terms<S: EngineStore>(mem: &mut S, this: u32, x: f32) -> u32 {
    let objects = EngineObjects::at(mem, this);
    let (d, s, o) = (objects.def, objects.state, objects.options);
    let abs_term = abs_rpm_term(mem, this);
    let one_minus = 1.0 - mem.f32(o + 0x60);
    let scaled_abs = mem.f32(o + 0x5c) * abs_term;
    compliance(mem, this);
    let p = mem.f32(s + 0x26c) * scaled_abs;
    set_dirty(mem, s + 0x250);
    mem.set_f32(s + 0x25c, p);
    mem.set_f32(s + 0xbc, p / mem.f32(s + 0xb8));
    let sum1 = mem.f32(s + 0xbc) * mem.f32(o + 0xc) + (abs_term - one_minus * scaled_abs);
    let share2 = p / mem.f32(s + 0xf0);
    mem.set_f32(s + 0xf4, share2);
    let sum2 = share2 * mem.f32(o + 0x1c) + sum1;
    let share3 = p / mem.f32(s + 0x128);
    mem.set_f32(s + 0x12c, share3);
    let sum3 = share3 * mem.f32(o + 0x2c) + sum2;
    let share4 = p / mem.f32(s + 0x160);
    mem.set_f32(s + 0x164, share4);
    let mut total = share4 * mem.f32(o + 0x3c) + sum3;
    if turbo(mem, d) {
        let extra_share = p / mem.f32(s + 0x80);
        mem.set_f32(s + 0x84, extra_share);
        total += extra_share * mem.f32(o + 0x70);
    }
    if 0.0 < total {
        let v = mem.f32(o + 0x58) - (total * x) / oil_capacity(mem, d);
        mem.set_f32(o + 0x58, clamp_keep_nan(v, 1.0));
    }
    mem.set_f32(this + 0x78, abs_term);
    o
}

/// `E43EngineSim::Sim8CF0` (0x518cf0, thiscall, no arguments): the engine's signal update. `+0x184` becomes 0.7 times the state's float at `+0x200`
/// plus 0.3 times itself, and `+0x190` the options block's `+8`, `+0x18`, `+0x28` and `+0x38` summed, halved and clamped
/// to [0, 1]. Then the emit (0x50ee90) runs on the global signal object (`[0x893600] + 0x3cb8`) with `+0x184` as its
/// argument, and `+0x194` is cleared. Returns the eax the emit leaves.
pub fn signal_update<S: EngineStore>(host: &mut impl engine::SignalHost, mem: &mut S, this: u32) -> u32 {
    let state = mem.u32(this + 8);
    let options = mem.u32(this + 0x48);
    let blend = mem.f32(state + 0x200) * 0.7 + mem.f32(this + 0x184) * 0.3;
    mem.set_f32(this + 0x184, blend);
    let sum = mem.f32(options + 8) + mem.f32(options + 0x18) + mem.f32(options + 0x28) + mem.f32(options + 0x38);
    mem.set_f32(this + 0x190, clamp_keep_nan(sum * 0.5, 1.0));
    let eax = host.signal(mem.u32(SIGNAL_MANAGER) + 0x3cb8, this + 0x184);
    mem.set_f32(this + 0x194, 0.0);
    eax
}

#[cfg(test)]
mod tests {
    #[test]
    fn constants_are_the_originals() {
        assert_eq!(0.001_869_158_9_f32.to_bits(), 0x3af4_fe91);
    }
}

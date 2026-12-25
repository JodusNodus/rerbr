"""An engine's definition, a folder's `engine.toml` with its `voice.json`, and the engine as an engine-sim script."""
import json, math, os, tomllib

# The definition, for a car from its homologation form where that says (F), else guessed (G):
# [loops]   their length, a whole number of engine cycles at every one of their rpm.
# [engine]  order: the cylinders as they fire, evenly spaced. pipe: each cylinder's exhaust, 0 or 1 (none: all one). primary: mm from
#           its valve to the collector; level: how much of it is heard. shared: one plenum, else a throat a cylinder. turbo: the
#           compressor's flow (kg/s) and the boost (kPa over the air's). The cylinders differ by a few hundredths: more puts the
#           orders between the firing's 10 dB over real cars' (the clips `fit.py` reads have them 14 to 24 dB down).
# [blower]  a Roots blower: ratio: its turns per crank turn; lobes: a rotor's; outside, inside: its harmonics on and off load, dB against
#           the whole, the first at the rate a rotor's lobes come round (its two rotors' pulses together: the second).
# [exhaust] from the collector or the turbine to the tail (`pipes.line`). [intake] `intake.py`.
# [cabin]   wander: how far the speed wavers, rms share; wander_hz: the slowest it does, so that two neighbouring loops stay in step.
#           The default banks have none, and what their voices take besides: boom_hz: the cabin's first mode; ext: the induction heard
#           outside against the exhaust.


def load(folder):
    """The folder's engine, and the fitted values where it has them."""
    with open(os.path.join(folder, "engine.toml"), "rb") as f:
        car = tomllib.load(f)
    voice = os.path.join(folder, "voice.json")
    car["voice"] = json.load(open(voice)) if os.path.exists(voice) else None
    return car


def count(car):
    return len(car["engine"]["order"])


def places(car):
    """Each cylinder's place in the firing order, by cylinder."""
    order = car["engine"]["order"]
    return [order.index(i + 1) for i in range(len(order))]


def flow_table(count, valve, node):
    """A port's flow, cfm at 28 inH2O, over the lift: the curtain's area, bent over to the throat's."""
    throat = count * math.pi / 4 * (0.86 * valve) ** 2
    rows = []
    for lift in range(0, 14):
        curtain = count * math.pi * valve * lift
        area = (curtain ** -3 + (throat * 0.95) ** -3) ** (-1 / 3) if lift else 0
        rows.append(f"    {node}.add_flow_sample({lift}, {146 * 0.66 * area / 645.16:.1f})")
    return "\n".join(rows)


def script(car, response, volume):
    c, n, at = car["engine"], count(car), places(car)
    pipe = c.get("pipe", (0,) * n)
    clearance = math.pi / 4 * c["bore"] ** 2 * c["stroke"] / 1000 / (c["ratio"] - 1)
    cylinders, intakes = [], []
    for i in range(1 if c["shared"] else n):
        intakes.append(f"""    intake intake{i}(plenum_volume: {c['plenum']} * units.L, plenum_cross_section_area: 25.0 * units.cm2,
        intake_flow_rate: k_carb({c['carb']}), runner_flow_rate: k_carb(220.0), runner_length: {c['runner']} * units.inch,
        idle_flow_rate: k_carb(0.0), idle_throttle_plate_position: 0.985, throttle_gamma: 1.0, velocity_decay: 0.4)""")
    for i in range(n):
        cylinders.append(f"""        .add_cylinder(piston: piston(piston_params, blowby: k_28inH2O(0.05)), connecting_rod: connecting_rod(cr_params),
            rod_journal: rj{i}, intake: intake{0 if c['shared'] else i}, exhaust_system: exhaust{pipe[i]}, ignition_wire: wires.wire{i + 1},
            primary_length: {c['primary'][i]} * units.mm, sound_attenuation: {c['level'][i]})""")
    lobes = lambda cam, sign, centre: f"    {cam}\n" + "\n".join(
        f"        .add_lobe(360 * units.deg {sign} {centre} * units.deg + {p} * {720 / n:g} * units.deg)" for p in at)
    nl = chr(10)
    # Every engine as an inline one: a crank pin per cylinder at the angle it fires at. The gas flows the same.
    pins = nl.join(f"    rod_journal rj{i}(angle: {p * 720 / n % 360:g} * units.deg)" for i, p in enumerate(at))
    exhausts = nl.join(f"""    exhaust_system exhaust{k}(es_params, length: {900 + 12 * k} * units.mm, audio_volume: 1.0,
        impulse_response: impulse_response(filename: "{response}", volume: {volume}))""" for k in sorted(set(pipe)))
    turbo = "" if "turbo" not in c else f"""    turbocharger turbo(compressor_flow: {c['turbo'][0]} * units.kg / units.sec, boost: {c['turbo'][1]} * units.kPa,
        blowoff_type: "none")
    engine.add_forced_induction(turbo)"""
    limit = c["redline"] + 500
    return f"""import "engine_sim.mr"

units units()
constants constants()
label cycle(2 * 360 * units.deg)

private node wires {{
{nl.join(f"    output wire{i + 1}: ignition_wire();" for i in range(n))}
}}

private node add_flow_sample {{
    input lift;
    input flow;
    input this;
    alias output __out: this;
    this.add_sample(lift * units.mm, k_28inH2O(flow))
}}

public node car_engine {{
    alias output __out: engine;
    wires wires()
    engine engine(name: "{car['name']}", starter_torque: 200 * units.lb_ft, starter_speed: 900 * units.rpm,
        redline: {c['redline']} * units.rpm, dyno_max_speed: {c['redline']} * units.rpm, simulation_frequency: 24000,
        hf_gain: 0.0, jitter: 0.1, noise: 0.0, engine_location: "{c['location']}",
        fuel: fuel(max_turbulence_effect: 3.5, burning_efficiency_randomness: {c['spread']}, max_burning_efficiency: 0.88))

    crankshaft c0(throw: {c['stroke'] / 2} * units.mm, flywheel_mass: {c['flywheel']} * units.kg, mass: {c['crank']} * units.kg,
        friction_torque: 8.0 * units.lb_ft, moment_of_inertia: 0.12, position_x: 0.0, position_y: 0.0, tdc: constants.pi / 2)
{pins}
    c0{''.join(f".add_rod_journal(rj{i})" for i in range(n))}

    piston_parameters piston_params(mass: 400 * units.g, blowby: 0, compression_height: 34 * units.mm,
        wrist_pin_position: 0 * units.mm, displacement: 0.0)
    connecting_rod_parameters cr_params(mass: 600 * units.g, moment_of_inertia: 0.0018, center_of_mass: 0.0,
        length: {c['rod']} * units.mm)
    cylinder_bank_parameters bank_params(bore: {c['bore']} * units.mm, deck_height: {c['rod'] + 34 + c['stroke'] / 2} * units.mm)

{nl.join(intakes)}

    exhaust_system_parameters es_params(outlet_flow_rate: k_carb(700.0), primary_tube_length: 16.0 * units.inch,
        primary_flow_rate: k_carb(230.0), velocity_decay: 0.6, volume: {c['collector']} * units.L)
{exhausts}

    cylinder_bank b0(bank_params, angle: 0)
    b0
{nl.join(cylinders)}
    engine.add_cylinder_bank(b0)
    engine.add_crankshaft(c0)

    camshaft_parameters cam_params(advance: 0 * units.deg, base_radius: 17 * units.mm)
    camshaft intake_cam(cam_params, lobe_profile: harmonic_cam_lobe(duration_at_50_thou: {c['dur_in']} * units.deg, gamma: 1.0,
        lift: {c['lift_in']} * units.mm, steps: 100))
    camshaft exhaust_cam(cam_params, lobe_profile: harmonic_cam_lobe(duration_at_50_thou: {c['dur_ex']} * units.deg, gamma: 1.0,
        lift: {c['lift_ex']} * units.mm, steps: 100))
{lobes('intake_cam', '+', c['centre_in'])}
{lobes('exhaust_cam', '-', c['centre_ex'])}

    function intake_flow(1 * units.mm)
{flow_table(c['valves'], c['inlet'], 'intake_flow')}
    function exhaust_flow(1 * units.mm)
{flow_table(c['valves'], c['exhaust'], 'exhaust_flow')}
    b0.set_cylinder_head(cylinder_head(chamber_volume: {clearance:.2f} * units.cc, intake_runner_volume: 130.0 * units.cc,
        intake_runner_cross_section_area: 12.0 * units.cm2, exhaust_runner_volume: 70.0 * units.cc,
        exhaust_runner_cross_section_area: 9.0 * units.cm2, intake_port_flow: intake_flow, exhaust_port_flow: exhaust_flow,
        intake_camshaft: intake_cam, exhaust_camshaft: exhaust_cam))

    function timing_curve(1000 * units.rpm)
    timing_curve.add_sample(0 * units.rpm, 12 * units.deg).add_sample(1000 * units.rpm, 14 * units.deg)
        .add_sample(2000 * units.rpm, 22 * units.deg).add_sample(3000 * units.rpm, 28 * units.deg)
        .add_sample(4000 * units.rpm, 31 * units.deg).add_sample(6000 * units.rpm, 33 * units.deg)
        .add_sample(9000 * units.rpm, 34 * units.deg)
    engine.add_ignition_module(ignition_module(timing_curve: timing_curve, rev_limit: {limit} * units.rpm)
{nl.join(f"        .connect_wire(wires.wire{i}, ({k}.0 / {n}.0) * cycle)" for k, i in enumerate(c["order"]))})
{turbo}
}}

public node main {{
    set_engine(car_engine())
}}
"""

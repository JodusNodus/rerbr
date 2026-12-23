"""The two cars' engines as engine-sim scripts, from their homologation forms where those say (F), else guesses (G)."""
import math

CARS = {
    # FIA A-5295: bore, stroke, valves 32/28 mm, lift 9.6/10.2 mm, throttles 35 and 52 mm, crank 12.95 kg,
    # flywheel 5.05 kg (F). Compression 11.5, rod, durations, manifold (G).
    "golf": dict(name="Golf II GTI 16V Group A", bore=81.01, stroke=86.4, rod=144, ratio=11.5, valves=2, inlet=32, exhaust=28,
                 lift_in=9.6, lift_ex=10.2, dur_in=250, dur_ex=248, centre_in=106, centre_ex=108, crank=12.95, flywheel=5.05,
                 plenum=2.6, carb=480, shared=True, runner=14, primary=(420, 455, 440, 405), level=(1.0, 0.95, 0.97, 1.03), collector=26,
                 redline=9000, location="front", spread=0.6),
    # Form 624 (and its 807 G sheet): 84 mm stroke, 1596 cc, two Weber 45 DCOE (a throat a cylinder), crank 12.5 kg,
    # flywheel 8 kg (F). Valves, lifts, durations, compression 11, manifold (G).
    "a110": dict(name="Alpine A110 1600S Group 4", bore=77.8, stroke=84.0, rod=133, ratio=11.0, valves=1, inlet=42, exhaust=36,
                 lift_in=10.5, lift_ex=10.2, dur_in=258, dur_ex=258, centre_in=106, centre_ex=108, crank=12.5, flywheel=8.0,
                 plenum=0.35, carb=165, shared=False, runner=10, primary=(560, 690, 640, 520), level=(1.05, 0.9, 0.95, 1.1), collector=22,
                 redline=9000, location="rear", spread=0.45),
}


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
    c = CARS[car]
    clearance = math.pi / 4 * c["bore"] ** 2 * c["stroke"] / 1000 / (c["ratio"] - 1)
    cylinders, intakes = [], []
    for i in range(1 if c["shared"] else 4):
        intakes.append(f"""    intake intake{i}(plenum_volume: {c['plenum']} * units.L, plenum_cross_section_area: 25.0 * units.cm2,
        intake_flow_rate: k_carb({c['carb']}), runner_flow_rate: k_carb(220.0), runner_length: {c['runner']} * units.inch,
        idle_flow_rate: k_carb(0.0), idle_throttle_plate_position: 0.985, throttle_gamma: 1.0, velocity_decay: 0.4)""")
    for i in range(4):
        cylinders.append(f"""        .add_cylinder(piston: piston(piston_params, blowby: k_28inH2O(0.05)), connecting_rod: connecting_rod(cr_params),
            rod_journal: rj{i}, intake: intake{0 if c['shared'] else i}, exhaust_system: exhaust0, ignition_wire: wires.wire{i + 1},
            primary_length: {c['primary'][i]} * units.mm, sound_attenuation: {c['level'][i]})""")
    # Fires 1-3-4-2: cylinder i's place in the order.
    place = [0, 3, 1, 2]
    lobes = lambda cam, sign, centre: f"    {cam}\n" + "\n".join(
        f"        .add_lobe(360 * units.deg {sign} {centre} * units.deg + {p} * 180 * units.deg)" for p in place)
    return f"""import "engine_sim.mr"

units units()
constants constants()
label cycle(2 * 360 * units.deg)

private node wires {{
    output wire1: ignition_wire();
    output wire2: ignition_wire();
    output wire3: ignition_wire();
    output wire4: ignition_wire();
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
    engine engine(name: "{c['name']}", starter_torque: 200 * units.lb_ft, starter_speed: 900 * units.rpm,
        redline: {c['redline']} * units.rpm, dyno_max_speed: {c['redline']} * units.rpm, simulation_frequency: 24000,
        hf_gain: 0.0, jitter: 0.1, noise: 0.0, engine_location: "{c['location']}",
        fuel: fuel(max_turbulence_effect: 3.5, burning_efficiency_randomness: {c['spread']}, max_burning_efficiency: 0.88))

    crankshaft c0(throw: {c['stroke'] / 2} * units.mm, flywheel_mass: {c['flywheel']} * units.kg, mass: {c['crank']} * units.kg,
        friction_torque: 8.0 * units.lb_ft, moment_of_inertia: 0.12, position_x: 0.0, position_y: 0.0, tdc: constants.pi / 2)
    rod_journal rj0(angle: 0 * units.deg)
    rod_journal rj1(angle: 180 * units.deg)
    rod_journal rj2(angle: 180 * units.deg)
    rod_journal rj3(angle: 0 * units.deg)
    c0.add_rod_journal(rj0).add_rod_journal(rj1).add_rod_journal(rj2).add_rod_journal(rj3)

    piston_parameters piston_params(mass: 400 * units.g, blowby: 0, compression_height: 34 * units.mm,
        wrist_pin_position: 0 * units.mm, displacement: 0.0)
    connecting_rod_parameters cr_params(mass: 600 * units.g, moment_of_inertia: 0.0018, center_of_mass: 0.0,
        length: {c['rod']} * units.mm)
    cylinder_bank_parameters bank_params(bore: {c['bore']} * units.mm, deck_height: {c['rod'] + 34 + c['stroke'] / 2} * units.mm)

{chr(10).join(intakes)}

    exhaust_system_parameters es_params(outlet_flow_rate: k_carb(700.0), primary_tube_length: 16.0 * units.inch,
        primary_flow_rate: k_carb(230.0), velocity_decay: 0.6, volume: {c['collector']} * units.L)
    exhaust_system exhaust0(es_params, length: 900 * units.mm, audio_volume: 1.0,
        impulse_response: impulse_response(filename: "{response}", volume: {volume}))

    cylinder_bank b0(bank_params, angle: 0)
    b0
{chr(10).join(cylinders)}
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
    engine.add_ignition_module(ignition_module(timing_curve: timing_curve, rev_limit: 9500 * units.rpm)
        .connect_wire(wires.wire1, (0.0 / 4.0) * cycle).connect_wire(wires.wire3, (1.0 / 4.0) * cycle)
        .connect_wire(wires.wire4, (2.0 / 4.0) * cycle).connect_wire(wires.wire2, (3.0 / 4.0) * cycle))
}}

public node main {{
    set_engine(car_engine())
}}
"""

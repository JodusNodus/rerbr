"""The engines as engine-sim scripts: the built-in cars' from their homologation forms where those say (F), else guesses
(G), and the default banks' as typical rally engines of their kind (all G)."""
import math

# order: the cylinders as they fire, evenly spaced. pipe: each cylinder's exhaust, 0 or 1 (none: all one). primary: mm from its
# valve to the collector; level: how much of it is heard. shared: one plenum, else a throat a cylinder. turbo: the
# compressor's flow (kg/s) and the boost (kPa over the air's). The cylinders differ by a few hundredths: more puts the
# orders between the firing's 10 dB over real cars' (the clips `fit.py` reads have them 14 to 24 dB down).
CARS = {
    # FIA A-5295: bore, stroke, valves 32/28 mm, lift 9.6/10.2 mm, throttles 35 and 52 mm, crank 12.95 kg,
    # flywheel 5.05 kg (F). Compression 11.5, rod, durations, manifold (G).
    "golf": dict(name="Golf II GTI 16V Group A", bore=81.01, stroke=86.4, rod=144, ratio=11.5, valves=2, inlet=32, exhaust=28,
                 lift_in=9.6, lift_ex=10.2, dur_in=250, dur_ex=248, centre_in=106, centre_ex=108, crank=12.95, flywheel=5.05,
                 plenum=2.6, carb=480, shared=True, runner=14, order=(1, 3, 4, 2), primary=(420, 455, 440, 405),
                 level=(1.0, 0.95, 0.97, 1.03), collector=26, redline=9000, location="front", spread=0.6),
    # Form 624 (and its 807 G sheet): 84 mm stroke, 1596 cc, two Weber 45 DCOE (a throat a cylinder), crank 12.5 kg,
    # flywheel 8 kg (F). Valves, lifts, durations, compression 11, manifold (G).
    "a110": dict(name="Alpine A110 1600S Group 4", bore=77.8, stroke=84.0, rod=133, ratio=11.0, valves=1, inlet=42, exhaust=36,
                 lift_in=10.5, lift_ex=10.2, dur_in=258, dur_ex=258, centre_in=106, centre_ex=108, crank=12.5, flywheel=8.0,
                 plenum=0.35, carb=165, shared=False, runner=10, order=(1, 3, 4, 2), primary=(560, 690, 640, 520),
                 level=(1.05, 0.9, 0.95, 1.1), collector=22, redline=9000, location="rear", spread=0.45),
    # FIA A-5414: bore, stroke, valves 35.25/31.25 mm, lift 8.6 mm, throttle 56 mm, crank 14.585 kg, flywheel 11.04 kg, cast
    # manifold (F). Boost from CAR's works car, 1.3 to 1.8 bar. Rod, compression 7.5, durations past the road cam's, volumes (G).
    "sierra": dict(name="Ford Sierra RS Cosworth 4x4 Group A", bore=90.82, stroke=76.95, rod=128.5, ratio=7.5, valves=2, inlet=35.25,
                   exhaust=31.25, lift_in=8.6, lift_ex=8.6, dur_in=228, dur_ex=228, centre_in=112, centre_ex=112, crank=14.6,
                   flywheel=11.0, plenum=3.0, carb=385, shared=True, runner=11, order=(1, 3, 4, 2), primary=(288, 276, 272, 292),
                   level=(1.005, 0.99, 0.985, 1.015), collector=10, redline=9000, location="front", spread=0.55, turbo=(0.28, 140)),
    # A 1.2 to 1.6 turbo three (Rally3, Rally4, GR Yaris), its manifold in the head.
    "i3t": dict(name="turbo three", bore=80, stroke=86, rod=140, ratio=10.0, valves=2, inlet=31, exhaust=27, lift_in=9.5, lift_ex=9.5,
                dur_in=232, dur_ex=230, centre_in=110, centre_ex=110, crank=11, flywheel=5.5, plenum=2.2, carb=420, shared=True,
                runner=12, order=(1, 2, 3), primary=(160, 150, 162), level=(1.0, 0.97, 1.02), collector=8, redline=9500,
                location="front", spread=0.5, turbo=(0.20, 130)),
    # A two-litre race four, a throat a cylinder (Super 2000, kit cars, R3, Super 1600).
    "i4": dict(name="race four", bore=86, stroke=86, rod=145, ratio=12.5, valves=2, inlet=34, exhaust=29.5, lift_in=11.5, lift_ex=11,
               dur_in=262, dur_ex=258, centre_in=104, centre_ex=106, crank=12, flywheel=4, plenum=0.6, carb=230, shared=False, runner=9,
               order=(1, 3, 4, 2), primary=(572, 586, 580, 566), level=(1.0, 0.98, 0.99, 1.02), collector=20, redline=9500,
               location="front", spread=0.45),
    # A turbo four (World Rally Cars, R5 and Rally2, Group A).
    "i4t": dict(name="turbo four", bore=85, stroke=88, rod=144, ratio=9.5, valves=2, inlet=33, exhaust=29, lift_in=10, lift_ex=10,
                dur_in=238, dur_ex=236, centre_in=110, centre_ex=110, crank=14, flywheel=5, plenum=2.8, carb=520, shared=True, runner=11,
                order=(1, 3, 4, 2), primary=(305, 290, 288, 308), level=(1.0, 0.975, 0.985, 1.02), collector=10, redline=9500,
                location="front", spread=0.5, turbo=(0.30, 150)),
    # Subaru's turbo flat four: one side's pipes cross under the engine, longer than the other's.
    "boxer4t": dict(name="turbo flat four", bore=92, stroke=75, rod=130.5, ratio=8.8, valves=2, inlet=36, exhaust=31, lift_in=9.8,
                    lift_ex=9.6, dur_in=236, dur_ex=238, centre_in=112, centre_ex=110, crank=11, flywheel=6, plenum=2.6, carb=520,
                    shared=True, runner=11, order=(1, 3, 2, 4), primary=(610, 525, 640, 548), level=(0.975, 1.015, 0.97, 1.01),
                    collector=10, redline=9500, location="front", spread=0.6, turbo=(0.30, 150)),
    # Audi's turbo five (quattro, Sport quattro, 200).
    "i5t": dict(name="turbo five", bore=79.5, stroke=86.4, rod=144, ratio=8.2, valves=2, inlet=32, exhaust=28, lift_in=10, lift_ex=10,
                dur_in=246, dur_ex=244, centre_in=108, centre_ex=108, crank=17, flywheel=6, plenum=3.2, carb=560, shared=True, runner=11,
                order=(1, 2, 4, 5, 3), primary=(365, 350, 340, 350, 368), level=(1.02, 0.985, 0.97, 0.99, 1.02), collector=12,
                redline=9500, location="front", spread=0.55, turbo=(0.35, 140)),
    # A race six, three cylinders a pipe (Porsche's flat six, BMW's straight one).
    "i6": dict(name="race six", bore=92, stroke=74, rod=128, ratio=10.8, valves=1, inlet=47, exhaust=40, lift_in=11.5, lift_ex=10.5,
               dur_in=256, dur_ex=250, centre_in=106, centre_ex=108, crank=14, flywheel=5, plenum=0.5, carb=200, shared=False, runner=9,
               order=(1, 6, 2, 4, 3, 5), pipe=(0, 0, 0, 1, 1, 1), primary=(632, 622, 640, 636, 618, 628),
               level=(1.015, 1.0, 1.01, 0.995, 0.985, 0.995), collector=16, redline=9500, location="rear", spread=0.5),
    # A crossplane V8, its two sides' pipes joined (Rover, Ford, Aston Martin): apart, their uneven firing puts order 1 level
    # with the firing's.
    "v8": dict(name="crossplane V8", bore=91, stroke=76, rod=145, ratio=10.8, valves=1, inlet=45, exhaust=38, lift_in=11.5, lift_ex=11,
               dur_in=246, dur_ex=246, centre_in=108, centre_ex=110, crank=22, flywheel=8, plenum=4.5, carb=780, shared=True, runner=10,
               order=(1, 8, 4, 3, 6, 5, 7, 2), primary=(708, 716, 724, 704, 712, 726, 700, 718),
               level=(1.02, 0.985, 1.01, 0.975, 1.015, 0.985, 1.0, 0.98), collector=18, redline=9500, location="front", spread=0.6),
}


# The loops: their length, a whole number of engine cycles at every multiple of 500 rpm, and their rpm.
LOOPS = {car: dict(seconds=2.88, rpms=range(1000, 8501, 500)) for car in ("golf", "a110", "sierra")}
for bank in ("i3t", "i4", "i4t", "boxer4t", "i5t", "i6", "v8"):
    LOOPS[bank] = dict(seconds=1.92, rpms=[1000, 1500, 2000, 2500, 3000, 3500, *range(4000, 9001 if bank == "i4" else 8001, 1000)])


def count(car):
    return len(CARS[car]["order"])


def places(car):
    """Each cylinder's place in the firing order, by cylinder."""
    order = CARS[car]["order"]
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
    c, n, at = CARS[car], count(car), places(car)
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
    engine engine(name: "{c['name']}", starter_torque: 200 * units.lb_ft, starter_speed: 900 * units.rpm,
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

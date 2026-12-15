//! The car's engine as NGP's car init left it in the definitions, for readers outside the step (an engine model's
//! fit, the autopilot's start curve). Keys in `data/ngp-lsp-keys.md` (a key's word is at its offset + 0xc).

/// NGP's engine-mode word: bit 1 says the init converted the torque knots' speeds from rpm to rad/s.
pub const NGP_ENGINE_MODES: u32 = 0x1017_67d4;
/// The engine definition's torque curve: 16 knots of 0x20 bytes, the speed at +0 and the torque fraction at +0x10.
const DEF_TORQUE_KNOTS: u32 = 0x2250;
const DEF_CYLINDER_VOLUME: u32 = 0x2650;
const DEF_INLET_PIPE_AREA: u32 = 0x26d8;
const DEF_ENGINE_TYPE: u32 = 0x26f8;
const DEF_TORQUE_CUT: u32 = 0x283c;
const DRIVE_ENGINE_INERTIA: u32 = 0x664;
const DRIVE_GEARBOX_INERTIA_IN: u32 = 0x674;
/// The `CCompleteCarSetupOptions`' engine words.
const OPTIONS_IDLE_RPM: u32 = 0x13c0;
const OPTIONS_MAX_TORQUE: u32 = 0x13d0;
const OPTIONS_BRAKE_COEFFICIENT: u32 = 0x13e0;
/// The VCU definition's `RPMLimit`.
const VCU_RPM_LIMIT: u32 = 0x188;

/// The engine's figures in the definitions' own units.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineFigures {
    /// The torque curve's knots (engine speed, torque as a fraction of the maximum): the first knot and those with a
    /// positive torque, skipping a speed within 1e-9 of the last, as the init's idle table takes them. The speeds are
    /// rad/s when `knots_in_rad_s`, else rpm.
    pub torque_knots: Vec<(f32, f32)>,
    pub knots_in_rad_s: bool,
    /// The maximum torque, N m.
    pub max_torque: u32,
    pub idle_rpm: u32,
    /// The engine braking coefficient, percent.
    pub brake_percent: u32,
    pub rpm_limit: f32,
    pub turbo: bool,
    pub cylinder_volume: f32,
    pub inlet_area: f32,
    /// The torque cut as the definition holds it (0 or less where the car sets none).
    pub torque_cut: f32,
    /// The engine's inertia with the gearbox's input side.
    pub inertia: f32,
}

/// The figures of the boot's car's engine, from its held definitions and setup options (`typed`, as the boot's end
/// froze them). `modes` is NGP's engine modes word (held by the typed NGP engine).
pub fn engine_figures(typed: &crate::store::typed::Typed, modes: u32) -> EngineFigures {
    let car = &typed.car;
    let (def, drive_def, vcu_def) = (car.engine.image.def, car.drive.image.def, car.vcu.image.def);
    let defs = &typed.defs.blocks;
    let options = typed.setup_options.watched().next().expect("the setup options are held").0.start;
    let option = |at: u32| typed.setup_options.word(options + at);
    let mut torque_knots: Vec<(f32, f32)> = Vec::new();
    for k in 0..16 {
        let at = def + DEF_TORQUE_KNOTS + 0x20 * k;
        let (x, y) = (defs.float(at), defs.float(at + 0x10));
        let apart = |&(last, _): &(f32, f32)| (f64::from(x) - f64::from(last)).abs() >= 1e-9;
        if (k == 0 || y > 0.0) && torque_knots.last().is_none_or(apart) {
            torque_knots.push((x, y));
        }
    }
    EngineFigures {
        torque_knots,
        knots_in_rad_s: modes & 2 != 0,
        max_torque: option(OPTIONS_MAX_TORQUE),
        idle_rpm: option(OPTIONS_IDLE_RPM),
        brake_percent: option(OPTIONS_BRAKE_COEFFICIENT),
        rpm_limit: defs.float(vcu_def + VCU_RPM_LIMIT),
        turbo: defs.word(def + DEF_ENGINE_TYPE) & 1 != 0,
        cylinder_volume: defs.float(def + DEF_CYLINDER_VOLUME),
        inlet_area: defs.float(def + DEF_INLET_PIPE_AREA),
        torque_cut: defs.float(def + DEF_TORQUE_CUT),
        inertia: defs.float(drive_def + DRIVE_ENGINE_INERTIA) + defs.float(drive_def + DRIVE_GEARBOX_INERTIA_IN),
    }
}

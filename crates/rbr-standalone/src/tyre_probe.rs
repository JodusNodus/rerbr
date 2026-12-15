//! `--tyre-probe FILE` (with `--autopilot` or `--replay-trace`): read-only dumps of each wheel's tyre
//! `Frame` at intervals of the drive, as `name: values` lines. Research tooling
//! for the NGP tyre characterisation: reads physics state after the step, never writes it.

use std::io::Write;
use std::path::Path;

use rbr_physics::step::{read, runner::Runner};
use rbr_physics::tyre::layout::Table;

/// Dump every this many steps (unless `--tyre-probe-every`), plus the final step.
const EVERY: u32 = 1000;

fn table_line(out: &mut impl Write, name: &str, t: &Table) -> std::io::Result<()> {
    write!(out, "{name}: {}", t.count())?;
    for i in 0..t.count() {
        let v = t.at(i as i32).unwrap_or(f32::NAN);
        write!(out, " {v:.6}")?;
    }
    writeln!(out)
}

/// An open probe dump.
pub struct TyreProbe {
    file: std::io::BufWriter<std::fs::File>,
    path: String,
    every: u32,
}

impl TyreProbe {
    /// Open `path` for the dump, one every `every` steps ([`EVERY`] if `None`).
    pub fn create(path: &Path, every: Option<u32>) -> Result<Self, String> {
        let file =
            std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?);
        Ok(TyreProbe { file, path: path.display().to_string(), every: every.unwrap_or(EVERY) })
    }

    /// Dump after the step at `step` when it is due (every `every` steps), or always when `last`.
    pub fn step(&mut self, runner: &Runner, step: u32, last: bool) -> Result<(), String> {
        if !last && !step.is_multiple_of(self.every) {
            return Ok(());
        }
        self.dump(runner, step)
    }

    /// Dump after a frame of `substeps` steps ending at `step` when a due step fell in it (`--replay-trace`).
    pub fn frame(&mut self, runner: &Runner, step: u32, substeps: u32) -> Result<(), String> {
        if step / self.every == step.saturating_sub(substeps) / self.every {
            return Ok(());
        }
        self.dump(runner, step)
    }

    /// Dump all four wheels' frames after the step at `step`.
    pub fn dump(&mut self, runner: &Runner, step: u32) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("{}: {e}", self.path);
        let snapshot = read::tyre_probe(runner);
        let car = snapshot.car;
        writeln!(self.file, "# step {step} car {car:#010x}").map_err(failed)?;
        for (k, wheel) in snapshot.wheels.iter().enumerate() {
            let (scratch_at, def, frame) = (wheel.scratch, wheel.definition, &wheel.frame);
            let (s, st, d) = (&frame.scratch, &frame.state, &frame.setup);
            writeln!(self.file, "wheel: {k} scratch {scratch_at:#010x} def {def:#010x}").map_err(failed)?;
            let [tag1, tag2] = wheel.block_tags;
            writeln!(self.file, "block_tags: {tag1} {tag2} {:.6}", wheel.block_weight).map_err(failed)?;
            for (tag, entry) in [tag1, tag2, 0].into_iter().zip(&wheel.materials) {
                writeln!(
                    self.file,
                    "mat_entry {tag}: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:#010x} {:#010x} flag:{:#04x}",
                    entry.values[0],
                    entry.values[1],
                    entry.values[2],
                    entry.values[3],
                    entry.values[4],
                    entry.values[5],
                    entry.words[0],
                    entry.words[1],
                    entry.flags,
                )
                .map_err(failed)?;
            }
            writeln!(self.file, "type_word: {:#010x}", wheel.type_word).map_err(failed)?;
            writeln!(self.file, "reference_friction: {:.6}", d.reference_friction).map_err(failed)?;
            writeln!(
                self.file,
                "carcass: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                d.carcass_stiffness_lateral,
                d.carcass_stiffness_torsional,
                d.carcass_radius,
                d.tread_depth,
                d.carcass_thickness,
                d.tread_width,
                d.tread_coverage,
                d.carcass_width,
            )
            .map_err(failed)?;
            writeln!(
                self.file,
                "misc_setup: {:.6} {:.6} {:.6} {:.6}",
                d.sidewall_height, d.pressure_ratio, d.wet_wear_factor, d.inclination_heat_scale
            )
            .map_err(failed)?;
            table_line(&mut self.file, "pressure_axis", &d.pressure_axis).map_err(failed)?;
            table_line(&mut self.file, "stiffness_factor", &d.stiffness_factor_by_pressure).map_err(failed)?;
            table_line(&mut self.file, "temperature_axis", &d.temperature_axis).map_err(failed)?;
            table_line(&mut self.file, "rubber_friction", &d.rubber_friction_by_temperature).map_err(failed)?;
            table_line(&mut self.file, "load_axis", &d.load_axis).map_err(failed)?;
            table_line(&mut self.file, "cornering_stiffness", &d.cornering_stiffness_by_load).map_err(failed)?;
            table_line(&mut self.file, "traction_stiffness", &d.traction_stiffness_by_load).map_err(failed)?;
            table_line(&mut self.file, "cornering_friction", &d.cornering_friction_by_load).map_err(failed)?;
            table_line(&mut self.file, "traction_friction", &d.traction_friction_by_load).map_err(failed)?;
            table_line(&mut self.file, "cornering_peak_slip", &d.cornering_peak_slip_by_load).map_err(failed)?;
            table_line(&mut self.file, "traction_peak_slip", &d.traction_peak_slip_by_load).map_err(failed)?;
            write!(self.file, "tyre_classes:").map_err(failed)?;
            for [friction, wet_slope, wear_factor] in wheel.classes {
                write!(self.file, " {friction:.6} {wet_slope:.6} {wear_factor:.6}").map_err(failed)?;
            }
            writeln!(self.file).map_err(failed)?;
            writeln!(self.file, "design_wetness: {:.6}", wheel.design_wetness).map_err(failed)?;
            writeln!(
                self.file,
                "surface: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                s.static_friction,
                s.kinetic_friction,
                s.static_friction_soil,
                s.kinetic_friction_soil,
                s.sink_factor,
                s.soil_thickness,
                s.water_factor,
                s.rolling_resistance,
                s.temperature_grip,
            )
            .map_err(failed)?;
            writeln!(
                self.file,
                "material: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                wheel.blended_material[0],
                wheel.blended_material[1],
                wheel.blended_material[2],
                wheel.blended_material[3],
                wheel.blended_material[4],
                wheel.blended_material[5],
                wheel.blended_material[6],
                wheel.blended_material[7],
                wheel.blended_material[8],
            )
            .map_err(failed)?;
            writeln!(
                self.file,
                "op: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                s.normal_force,
                s.patch_length,
                st.effective_radius,
                st.air_pressure,
                s.stiffness_factor,
                s.cornering_stiffness,
                s.traction_stiffness,
                s.carcass_force,
                s.tread_force,
            )
            .map_err(failed)?;
            writeln!(
                self.file,
                "slip_op: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                s.speed,
                s.contact_velocity[0],
                s.contact_velocity[1],
                s.spin,
                s.spin_slip,
                s.sliding_weight,
                s.sticking_weight,
                s.slip_phase,
                s.inclination_sin,
                s.hub_height,
            )
            .map_err(failed)?;
            writeln!(
                self.file,
                "force_op: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                s.lateral_force,
                s.longitudinal_force,
                s.lateral_friction_force,
                s.longitudinal_friction_force,
                s.pneumatic_trail,
                s.torsion_torque,
            )
            .map_err(failed)?;
            write!(self.file, "wear:").map_err(failed)?;
            for w in s.wear {
                write!(self.file, " {w:.6}").map_err(failed)?;
            }
            writeln!(self.file).map_err(failed)?;
            writeln!(
                self.file,
                "soil_op: {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                s.indentation.penetration,
                s.indentation.sink_depth,
                s.indentation.carcass_compression,
                s.contact_pressure,
                s.total_force_ratio,
                s.soil_drag,
                s.lateral_soil_force,
            )
            .map_err(failed)?;
            write!(self.file, "surface_temp:").map_err(failed)?;
            for t in st.surface_temperature {
                write!(self.file, " {t:.3}").map_err(failed)?;
            }
            writeln!(self.file).map_err(failed)?;
            writeln!(
                self.file,
                "temps: {:.3} {:.3} {:.6} {:.6} {:.6} {:.6} {:.6}",
                st.tread_temperature,
                st.carcass_temperature,
                st.load_segment.lo,
                st.load_segment.hi,
                st.load_segment.frac,
                st.pressure_segment.frac,
                st.tread_temperature_segment.frac,
            )
            .map_err(failed)?;
        }
        self.file.flush().map_err(failed)
    }
}

/// `--tyre-image FILE` (with `--autopilot`): a memory image of the four wheels' tyre footprints at `step`,
/// for the lab (`crates/rbr-tyre-lab/examples/ngp_transient.rs`). `FILE` holds records `base size bytes`
/// (u32 LE each) for each wheel's scratch, state, setup, wear table and contact
/// record, plus NGP's `.data`; `FILE` with the extension `txt` is a text sidecar with the wheels' addresses
/// and the thermal scalars the lab's `TyreThermal` needs. Capturing it does not change simulation values.
/// The image stays out of the repository (the lab reads it from `/tmp/tyre-lab`).
pub fn write_image(runner: &Runner, step: u32, path: &Path) -> Result<(), String> {
    let image = read::tyre_probe_image(runner)?;
    let mut meta = format!("# step {step}\n");
    let car = image.car;
    meta.push_str(&format!("car: {car:#010x}\n"));
    for (k, w) in image.wheels.iter().enumerate() {
        let read::TyreProbeImageWheel {
            wheel,
            scratch: scratch_at,
            state,
            definition: def,
            record,
            wear,
            kind,
            spin,
            car_speed,
            boost,
            in_contact,
            normal_force: fz,
            speed,
        } = *w;
        meta.push_str(&format!(
            "wheel {k}: wheel {wheel:#010x} scratch {scratch_at:#010x} state {state:#010x} \
             def {def:#010x} wear {wear:#010x} record {record:#010x} kind {kind} \
             spin {spin:.6} car_speed {car_speed:.6} boost {} in_contact {in_contact} fz {fz:.3} speed {speed:.6}\n",
            boost.map_or("nan".into(), |b| format!("{b:.6}")),
        ));
    }
    meta.push_str(&format!(
        "ngp: air {:.3} relax_rate {:.6} factors {:.6} {:.6}\n",
        image.air, image.relaxation_rate, image.factors[0], image.factors[1],
    ));
    std::fs::write(path, image.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let sidecar = path.with_extension("txt");
    std::fs::write(&sidecar, meta).map_err(|e| format!("{}: {e}", sidecar.display()))?;
    Ok(())
}

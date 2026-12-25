//! The gear slots of an NGP pack for a car of any gear count NGP can hold.
//!
//! NGP's drive options (`r_<surface>.lsp`, `DriveOptions`) list gear rows `GearList00..`; `Gears` rows of the setup
//! (`setups/d_<surface>.lsp`, `GearId0..9`) each name the row they use, then `FinalDriveId` and `DropGearId` name two
//! more. The rows are reverse (slot 1), neutral (slot 2, empty) and the gears from slot 3. `Gears` and the common
//! file's `NumberOfGears` are that count, `gears + 2`. The setup holds ten rows (`GearId0..9`) and the VCU's shift
//! tables ten (`Gear0..9Upshift`/`Downshift`, `rbr_physics::vcu::layout::GEARS`), so at most eight gears. Every pack
//! has the slots 0 to 12 (the keys the game requires); the packs keep the final drive in slot 9 and the drop gear from 10
//! on, which up to six gears leaves free (rows 1 to 8). With seven or eight gears the rows reach slot 9 and 10, so the
//! final drive and the drop gear move up behind them (slots `Gears + 1` and `Gears + 2`, 10 and 11 or 11 and 12).

/// The most gears NGP's setup and shift tables hold.
pub const MAX_GEARS: usize = 8;
/// The shift tables' rows.
pub const SHIFT_ROWS: usize = 10;

/// Where the rows of a car with `gears` gears are: the slot of each setup row, then the final drive's and the drop
/// gear's.
#[derive(Debug, PartialEq, Eq)]
pub struct Layout {
    /// `Gears`: reverse, neutral and the gears.
    pub rows: usize,
    /// The slot each setup row uses (`GearId0..`).
    pub ids: Vec<u32>,
    pub final_id: u32,
    pub drop_id: u32,
}

/// The layout for `gears` gears: the final drive in slot 9 and the drop gear in 10, or right behind the gears.
pub fn layout(gears: usize) -> Result<Layout, String> {
    if !(2..=MAX_GEARS).contains(&gears) {
        return Err(format!(
            "{gears} gears: NGP's setup holds ten gear rows (reverse, neutral and 2 to {MAX_GEARS} gears)"
        ));
    }
    let rows = gears + 2;
    let final_id = (rows as u32 + 1).max(9);
    Ok(Layout { rows, ids: (1..=rows as u32).collect(), final_id, drop_id: final_id + 1 })
}

/// The automatic gearbox's shift points as shares of the limiter: up just short of it, down where the lower gear then
/// turns.
const SHIFT_UP: f64 = 0.98;
const SHIFT_DOWN_INTO: f64 = 0.85;

/// The shift tables (rpm, rows 0..) for the gears' `ratios` and the limiter. Row `g` is a gear from 2 (first); the top
/// gear does not shift up and the first does not shift down; the others are 0.
pub fn shift_rows(ratios: &[f64], limiter: f64) -> ([f64; SHIFT_ROWS], [f64; SHIFT_ROWS]) {
    let (mut up, mut down) = ([0.0; SHIFT_ROWS], [0.0; SHIFT_ROWS]);
    for (k, pair) in ratios.windows(2).enumerate() {
        up[2 + k] = (limiter * SHIFT_UP).round();
        down[3 + k] = (limiter * SHIFT_DOWN_INTO * pair[1] / pair[0]).round();
    }
    (up, down)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_final_drive_and_drop_gear_sit_behind_the_gears() {
        for gears in 2..=8 {
            let l = layout(gears).unwrap();
            let last = gears as u32 + 2;
            assert_eq!(l.ids, (1..=last).collect::<Vec<_>>());
            assert_eq!((l.rows as u32, l.final_id, l.drop_id), (last, 9.max(last + 1), 10.max(last + 2)));
        }
        assert!(layout(9).is_err() && layout(1).is_err());
    }

    #[test]
    fn shift_points_follow_the_ratios() {
        let (up, down) = shift_rows(&[3.6, 2.4, 1.8], 8000.0);
        assert_eq!(up[..6], [0.0, 0.0, 7840.0, 7840.0, 0.0, 0.0]);
        // Second drops into first at 85 % of the limiter: 6800 rpm there is 6800 x 2.4 / 3.6 in second.
        assert_eq!(down[..6], [0.0, 0.0, 0.0, 4533.0, 5100.0, 0.0]);
        assert!(up[6..].iter().chain(&down[6..]).all(|&x| x == 0.0));
    }
}

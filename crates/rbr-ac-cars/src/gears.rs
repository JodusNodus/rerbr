//! The gear slots of an NGP pack for a car of any gear count NGP can hold.
//!
//! NGP's drive options (`r_<surface>.lsp`, `DriveOptions`) list gear rows `GearList00..`; `Gears` rows of the setup
//! (`setups/d_<surface>.lsp`, `GearId0..9`) each name the row they use, then `FinalDriveId` and `DropGearId` name two
//! more. The rows are reverse (slot 1), neutral (slot 2, empty) and the gears from slot 3. `Gears` and the common
//! file's `NumberOfGears` are that count, `gears + 2`. The setup holds ten rows (`GearId0..9`) and the VCU's shift
//! tables ten (`Gear0..9Upshift`/`Downshift`, `rbr_physics::vcu::layout::GEARS`), so at most eight gears. Every pack
//! has the slots 0 to 12 (the keys the game requires); the packs keep the final drive in slot 9 and the drop gear in 10
//! to 12, which up to six gears leaves free (rows 1 to 8). With seven or eight gears the rows reach slot 9 and 10, so
//! the final drive and the drop gear move up behind them (slots `Gears + 1` and `Gears + 2`, 10 and 11 or 11 and 12).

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
    /// The final drive and the drop gear were moved from the baseline's slots to make room for the gears.
    pub moved: bool,
}

/// The layout for `gears` gears, the baseline's final drive and drop gear slots being `final_id` and `drop_id`.
pub fn layout(gears: usize, final_id: u32, drop_id: u32) -> Result<Layout, String> {
    if !(2..=MAX_GEARS).contains(&gears) {
        return Err(format!(
            "{gears} gears: NGP's setup holds ten gear rows (reverse, neutral and 2 to {MAX_GEARS} gears)"
        ));
    }
    let rows = gears + 2;
    let ids: Vec<u32> = (1..=rows as u32).collect();
    let clash = |id: u32| id <= rows as u32;
    Ok(if clash(final_id) || clash(drop_id) || final_id == drop_id {
        Layout { rows, ids, final_id: rows as u32 + 1, drop_id: rows as u32 + 2, moved: true }
    } else {
        Layout { rows, ids, final_id, drop_id, moved: false }
    })
}

/// `values` laid on `n` places by position (the ends stay the ends): the shift points of a gearbox of another count.
fn resample(values: &[f64], n: usize) -> Vec<f64> {
    match (values, n) {
        (_, 0) => Vec::new(),
        ([], _) => vec![0.0; n],
        ([v], _) => vec![*v; n],
        _ => (0..n)
            .map(|i| {
                let at = if n == 1 { 0.0 } else { i as f64 * (values.len() - 1) as f64 / (n - 1) as f64 };
                let (lo, t) = (at.floor() as usize, at.fract());
                let hi = (lo + 1).min(values.len() - 1);
                values[lo] + t * (values[hi] - values[lo])
            })
            .collect(),
    }
}

/// The shift tables for `gears` gears from the baseline's rows (`up[g]`, `down[g]` for rows 0..): the nonzero values in
/// row order laid on the new count. Row `g` is a gear from 2 (first); the top gear does not shift up and the first
/// does not shift down, so the upshifts are rows 2 to `gears`, the downshifts 3 to `gears + 1`; the others are 0.
pub fn shift_rows(up: &[f64], down: &[f64], gears: usize) -> ([f64; SHIFT_ROWS], [f64; SHIFT_ROWS]) {
    let nonzero = |v: &[f64]| v.iter().copied().filter(|&x| x != 0.0).collect::<Vec<_>>();
    let (mut u, mut d) = ([0.0; SHIFT_ROWS], [0.0; SHIFT_ROWS]);
    for (k, x) in resample(&nonzero(up), gears - 1).into_iter().enumerate() {
        u[2 + k] = x;
    }
    for (k, x) in resample(&nonzero(down), gears - 1).into_iter().enumerate() {
        d[3 + k] = x;
    }
    (u, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_to_six_gears_keep_the_final_drive_and_drop_gear_slots() {
        for gears in 2..=6 {
            let l = layout(gears, 9, 11).unwrap();
            assert_eq!((l.rows, l.final_id, l.drop_id, l.moved), (gears + 2, 9, 11, false));
            assert_eq!(l.ids, (1..=gears as u32 + 2).collect::<Vec<_>>());
        }
    }

    #[test]
    fn seven_and_eight_gears_push_them_behind_the_gears() {
        let l = layout(7, 9, 11).unwrap();
        assert_eq!((l.ids.last(), l.final_id, l.drop_id, l.moved), (Some(&9), 10, 11, true));
        let l = layout(8, 9, 10).unwrap();
        assert_eq!((l.ids.last(), l.final_id, l.drop_id, l.moved), (Some(&10), 11, 12, true));
        assert!(layout(9, 9, 11).is_err() && layout(1, 9, 11).is_err());
    }

    #[test]
    fn shift_points_follow_the_gear_count() {
        // The R2's table: five gears (rows 2 to 6), up 6980 .. 6520 on rows 2 to 5, down 4400 .. 5420 on rows 3 to 6.
        let up = [0.0, 0.0, 6980.0, 6870.0, 6670.0, 6520.0, 0.0];
        let down = [0.0, 0.0, 0.0, 4400.0, 4700.0, 5110.0, 5420.0];
        let (u, d) = shift_rows(&up, &down, 5);
        assert_eq!(u[..7], up);
        assert_eq!(d[..7], down);
        assert!(u[7..].iter().chain(&d[7..]).all(|&x| x == 0.0));
        // Seven gears: rows 2 to 8 shift up, the ends keep their values, nothing past the top.
        let (u, d) = shift_rows(&up, &down, 7);
        assert_eq!((u[2], u[7], u[8], u[9]), (6980.0, 6520.0, 0.0, 0.0));
        assert_eq!((d[2], d[3], d[8], d[9]), (0.0, 4400.0, 5420.0, 0.0));
        assert!(u[2..8].windows(2).all(|w| w[0] >= w[1]) && d[3..9].windows(2).all(|w| w[0] <= w[1]));
    }
}

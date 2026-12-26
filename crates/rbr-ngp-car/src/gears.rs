//! The gear slots of an NGP pack for a car of any gear count NGP can hold.
//!
//! NGP's drive options (`r_<surface>.lsp`, `DriveOptions`) list gear rows `GearList00..`; `Gears` rows of the setup
//! (`setups/d_<surface>.lsp`, `GearId0..9`) each name the row they use, then `FinalDriveId` and `DropGearId` name two
//! more. The rows are reverse (slot 1), neutral (slot 2, empty) and the gears from slot 3. `Gears` and the common
//! file's `NumberOfGears` are that count, `gears + 2`. The setup holds ten rows (`GearId0..9`) and the VCU's shift
//! tables ten (`Gear0..9Upshift`/`Downshift`, `rbr_physics::vcu::layout::GEARS`), so at most eight gears. Every pack
//! has the slots 0 to 12 (the keys the game requires); the packs keep the final drive in slot 9 and the drop gear from 10
//! on, which up to six gears leaves free (rows 1 to 8). With seven or eight gears the rows reach slot 9 and 10, so the
//! final drive and the drop gear move up behind them (slots `Gears + 1` and `Gears + 2`, 10 and 11 or 11 and 12). The
//! drop gear's slots up to 12 are the final drives the player chooses among.

/// The most gears NGP's setup and shift tables hold.
pub const MAX_GEARS: usize = 8;
/// The shift tables' rows.
pub const SHIFT_ROWS: usize = 10;
/// The last gear slot a pack has.
const LAST_SLOT: u32 = 12;

/// Where the rows of a car with `gears` gears are: the slot of each setup row, then the final drive's and the drop
/// gear's.
#[derive(Debug, PartialEq)]
pub struct Layout {
    /// `Gears`: reverse, neutral and the gears.
    pub rows: usize,
    /// The slot each setup row uses (`GearId0..`).
    pub ids: Vec<u32>,
    pub final_id: u32,
    /// The drop gear's slots with the final drive each makes, ascending.
    pub drops: Vec<(u32, f64)>,
    /// The slot of the car's own.
    pub drop_id: u32,
}

/// The final drives offered in `room` slots, ascending: the car's `own`, the longest and the shortest of its `choices`,
/// then those nearest its own.
fn offered(own: f64, choices: &[f64], room: usize) -> Vec<f64> {
    let away = |c: &f64| libm::log(c / own).abs();
    let mut others: Vec<f64> = choices.iter().copied().filter(|c| away(c) > 0.005).collect();
    others.sort_by(f64::total_cmp);
    let ends = [others.first().copied(), others.last().copied()];
    others.sort_by(|a, b| away(a).total_cmp(&away(b)));
    let mut out = vec![own];
    for c in ends.into_iter().flatten().chain(others) {
        if out.len() < room && !out.contains(&c) {
            out.push(c);
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

/// The layout for `gears` gears and the car's final drive, with the others it has: the final drive in slot 9 and the drop
/// gears from 10, or right behind the gears.
pub fn layout(gears: usize, final_drive: f64, choices: &[f64]) -> Result<Layout, String> {
    if !(2..=MAX_GEARS).contains(&gears) {
        return Err(format!(
            "{gears} gears: NGP's setup holds ten gear rows (reverse, neutral and 2 to {MAX_GEARS} gears)"
        ));
    }
    let rows = gears + 2;
    let final_id = (rows as u32 + 1).max(9);
    let drops: Vec<(u32, f64)> =
        (final_id + 1..).zip(offered(final_drive, choices, (LAST_SLOT - final_id) as usize)).collect();
    let drop_id = drops.iter().find(|d| d.1 == final_drive).map_or(final_id + 1, |d| d.0);
    Ok(Layout { rows, ids: (1..=rows as u32).collect(), final_id, drops, drop_id })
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
            let l = layout(gears, 4.1, &[]).unwrap();
            let last = gears as u32 + 2;
            assert_eq!(l.ids, (1..=last).collect::<Vec<_>>());
            assert_eq!((l.rows as u32, l.final_id, l.drop_id), (last, 9.max(last + 1), 10.max(last + 2)));
        }
        assert!(layout(9, 4.1, &[]).is_err() && layout(1, 4.1, &[]).is_err());
    }

    #[test]
    fn the_drop_gears_are_the_cars_own_final_drive_and_the_ends_of_its_list() {
        let list = [4.125, 4.375, 4.875, 5.25, 5.555, 5.625];
        let l = layout(5, 5.25, &list).unwrap();
        assert_eq!((l.drops, l.drop_id), (vec![(10, 4.125), (11, 5.25), (12, 5.625)], 11));
        // Its own at the end of the list: the one next to it goes along.
        let l = layout(6, 5.625, &list).unwrap();
        assert_eq!((l.drops, l.drop_id), (vec![(10, 4.125), (11, 5.555), (12, 5.625)], 12));
        // Seven gears leave two slots, eight one.
        let l = layout(7, 5.25, &list).unwrap();
        assert_eq!((l.drops, l.drop_id), (vec![(11, 4.125), (12, 5.25)], 12));
        let l = layout(8, 5.25, &list).unwrap();
        assert_eq!((l.drops, l.drop_id), (vec![(12, 5.25)], 12));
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

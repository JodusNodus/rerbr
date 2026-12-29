//! The game's data tables (`DataTable`): named rows of one struct.
use crate::package::Package;
use crate::props::{self, Props};
use rbr_formats::le::Reader;
use std::sync::Arc;

/// Calls `row` with every row of the table `package` holds, read as the struct `class`.
pub fn rows(
    package: &Package,
    class: &str,
    mut row: impl FnMut(Arc<str>, Props) -> Result<(), String>,
) -> Result<(), String> {
    let at = package.first("DataTable").ok_or_else(|| format!("{}: no table in it", package.path))?;
    let data = package.data(at)?;
    let (_, end) = package.props(at, &data)?;
    let mut r = Reader::<String>::at(&data, end)?;
    // The word every object has after its properties, then the rows.
    r.u32()?;
    for _ in 0..r.u32()? {
        let name = package.tables.name(&mut r)?;
        let props =
            props::read(&mut r, class, &package.tables).map_err(|e| format!("{}: row {name}: {e}", package.path))?;
        row(name, props)?;
    }
    Ok(())
}

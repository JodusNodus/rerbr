//! E33 CColGrid host calls and status helpers; the arithmetic of the cell grid and the samples is `cells`.

/// Start of the original's 0x6b0-byte collision-grid bank.
pub const GRID_TABLE_BANK: u32 = 0x008f_7030;

/// Calls outside CCellGrid::LookupTwin (0x4e03b0) and CCellGrid::CCellGrid (0x4e0550): `operator new` for the cell
/// block (`bytes` in, the block's address out, 0 on failure). The host owns the allocator.
pub trait AllocHost {
    fn allocate(&mut self, bytes: u32) -> u32;

    /// The header just constructed by `CCellGrid::CCellGrid`. Boot keeps it as typed state.
    fn cell_grid_built(&mut self, _grid: u32, _header: super::cell_grid::CellGrid) {}
}

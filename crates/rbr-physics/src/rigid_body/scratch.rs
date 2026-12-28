//! The gate of the scratch accumulate's flush: when the gate word has `FLUSH_BIT` the accumulate runs the body's flush,
//! which the host makes. The gate is the caller's.

use super::host::HostUnavailable;

/// The gate bit that runs the flush.
pub const FLUSH_BIT: u32 = 0x4000;

/// The body's flush, which the gate runs. Its result is not used.
pub trait FlushHost {
    fn flush(&mut self) -> Result<(), HostUnavailable>;
}

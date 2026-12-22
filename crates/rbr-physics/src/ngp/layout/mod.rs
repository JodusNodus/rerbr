//! NGP's memory side: what the subsystems' model modules read and write in the game's records and in NGP.dll's
//! `.data`. Addresses are NGP.dll's file addresses (base `0x10000000`; a running game relocates the DLL), the
//! exe's addresses and the records' offsets; the model modules know none of them.

pub mod address;
pub mod car_init;
pub use rbr_world::mem::runtime;

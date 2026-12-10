//! `E01Log` (0x43c8e0), the game's logger (`crate::game_log`), and the logging callees of the signal emits.

use crate::game_log::{self, LogHost};
use crate::mem::Mem;

use crate::step::Host;

/// The debugger sink's `operator new` and `operator delete`, routed directly through `Host::alloc` / `Host::free`.
struct Sink<'a> {
    host: &'a dyn Host,
}

impl LogHost for Sink<'_> {
    fn alloc(&mut self, _: &mut Mem, size: u32) -> u32 {
        self.host.alloc(size)
    }

    fn free(&mut self, _: &mut Mem, at: u32) -> u32 {
        self.host.free(at);
        0
    }
}

/// `E01Log` (0x43c8e0): cdecl `(channel, level, fmt, args...)`, run directly with `args` staged at `esp + 0x10`.
pub(crate) fn log_at(host: &dyn Host, mem: &mut Mem, sp: u32, channel: u32, level: u32, fmt: u32, args: &[u32]) -> u32 {
    let esp = crate::step::enter(host, sp);
    for (k, &w) in args.iter().enumerate() {
        mem.set_u32(esp + 0x10 + 4 * k as u32, w);
    }
    let mut sink = Sink { host };
    game_log::log(mem, &mut sink, channel, level, fmt, esp + 0x10).expect("unsupported E01Log format")
}

//! Who reads and writes each word of a binding's stack frame, for turning an emulated frame into locals
//! (`scripts/frame-reads.py`). Only with the `frame-reads` feature; otherwise every function is empty. The runner
//! reports each binding's run ([`enter`]) and the pages each word access (`read`, `write`) between [`start`] and the
//! end of the process.
//!
//! A stack word belongs to the innermost running binding whose entry `esp` is above it. An access is kept once per
//! owner, offset, kind, running binding, native call path and (for a read) the write that left the value, with a
//! count and the native backtrace of its first time: the path tells a callee the step runs direct from the owner's
//! own code, which no binding's run separates.

/// A binding's run, until it is dropped.
pub struct Run(());

#[cfg(feature = "frame-reads")]
mod on {
    use std::backtrace::Backtrace;
    use std::collections::HashMap;
    use std::fmt::Write as _;
    use std::ops::Range;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Mutex;

    /// No write of this run of the owner left the word: the value is an earlier run's.
    const STALE: u32 = u32::MAX;
    /// The backtraces kept; an access past them is counted without one.
    const MOST_PATHS: usize = 40_000;

    /// The stack's bounds while tracking (`LO == HI` before [`start`]).
    static LO: AtomicU32 = AtomicU32::new(0);
    static HI: AtomicU32 = AtomicU32::new(0);
    static STATE: Mutex<Option<State>> = Mutex::new(None);

    #[derive(Clone, Copy, PartialEq, Eq, Hash)]
    struct Key {
        /// The owner's address (0: the driver), the word's offset from its entry `esp` and `(esp - 4) & 0xF`, which
        /// places the offset in a frame under an aligned `ebp`.
        owner: u32,
        offset: i32,
        misalign: u8,
        write: bool,
        /// The innermost running binding, and the native stack depth of the access.
        by: u32,
        native: usize,
        /// A read's value: the row of the write that left it, or [`STALE`].
        from: u32,
    }

    struct Row {
        key: Key,
        count: u64,
        path: Option<Backtrace>,
    }

    struct State {
        stack: Range<u32>,
        /// The owners kept (`RBR_FRAME_READS_OWNERS`, hex addresses with commas); empty keeps all.
        owners: Vec<u32>,
        /// The running bindings, innermost last: address, entry `esp` and serial.
        runs: Vec<(u32, u32, u32)>,
        serial: u32,
        /// Per stack word: the serial of its owner's run at the last write, and that write's row.
        last: Vec<(u32, u32)>,
        rows: Vec<Row>,
        index: HashMap<Key, u32>,
    }

    pub fn start(stack: Range<u32>) {
        let owners = std::env::var("RBR_FRAME_READS_OWNERS").unwrap_or_default();
        let owners = owners.split(',').filter_map(|a| u32::from_str_radix(a.trim().trim_start_matches("0x"), 16).ok());
        *STATE.lock().unwrap() = Some(State {
            owners: owners.collect(),
            runs: Vec::new(),
            serial: 0,
            last: vec![(0, STALE); stack.len() / 4],
            rows: Vec::new(),
            index: HashMap::new(),
            stack: stack.clone(),
        });
        LO.store(stack.start, Ordering::Relaxed);
        HI.store(stack.end, Ordering::Relaxed);
    }

    pub fn enter(addr: u32, esp: u32) {
        if let Some(state) = STATE.lock().unwrap().as_mut() {
            state.serial += 1;
            state.runs.push((addr, esp, state.serial));
        }
    }

    pub fn leave() {
        if let Some(state) = STATE.lock().unwrap().as_mut() {
            state.runs.pop();
        }
    }

    #[inline]
    pub fn access(at: u32, write: bool) {
        if at >= LO.load(Ordering::Relaxed) && at < HI.load(Ordering::Relaxed) {
            seen(at, write);
        }
    }

    #[cold]
    #[inline(never)]
    fn seen(at: u32, write: bool) {
        let depth = 0u8;
        let native = std::ptr::addr_of!(depth) as usize >> 4;
        let mut guard = STATE.lock().unwrap();
        let Some(state) = guard.as_mut() else { return };
        let (owner, esp, serial) =
            state.runs.iter().rev().find(|run| run.1 > at).copied().unwrap_or((0, state.stack.end, 0));
        if !(state.owners.is_empty() || state.owners.contains(&owner)) {
            return;
        }
        let word = ((at - state.stack.start) / 4) as usize;
        let (written_in, by_row) = state.last[word];
        let key = Key {
            owner,
            offset: at.wrapping_sub(esp) as i32,
            misalign: (esp.wrapping_sub(4) & 0xF) as u8,
            write,
            by: state.runs.last().map_or(0, |run| run.0),
            native,
            from: if write || written_in != serial { STALE } else { by_row },
        };
        let row = match state.index.get(&key) {
            Some(&row) => row,
            None => {
                let row = state.rows.len() as u32;
                let path = (state.rows.len() < MOST_PATHS).then(Backtrace::force_capture);
                state.rows.push(Row { key, count: 0, path });
                state.index.insert(key, row);
                row
            }
        };
        state.rows[row as usize].count += 1;
        if write {
            state.last[word] = (serial, row);
        }
    }

    /// The functions of a backtrace from the access out to the binding's run, innermost first, as `name@file:line`:
    /// without the memory's own and the runner's.
    fn path(trace: &Backtrace) -> String {
        let text = trace.to_string();
        let mut frames: Vec<(String, String)> = Vec::new();
        for line in text.lines().map(str::trim) {
            if let Some(place) = line.strip_prefix("at ") {
                if let Some(frame) = frames.last_mut().filter(|f| f.1.is_empty()) {
                    let file = place.rsplit("/crates/").next().unwrap_or(place);
                    frame.1 = file.rsplit_once(':').map_or(file, |x| x.0).to_string();
                }
            } else if let Some((_, name)) = line.split_once(": ") {
                frames.push((name.split('<').next().unwrap_or(name).to_string(), String::new()));
            }
        }
        let own = frames.iter().skip_while(|f| !f.1.contains("mem/frame_reads.rs"));
        let run = own.take_while(|f| !f.1.starts_with("rbr-step/src/runner/"));
        let plain = ["rbr-physics/src/mem", "rbr-physics/src/store/mod.rs"];
        let kept = run.filter(|f| f.1.starts_with("rbr-") && !plain.iter().any(|p| f.1.starts_with(p)));
        kept.take(12).map(|(name, at)| format!("{name}@{at}")).collect::<Vec<_>>().join(" < ")
    }

    pub fn dump(path_out: &std::path::Path) -> std::io::Result<()> {
        let guard = STATE.lock().unwrap();
        let Some(state) = guard.as_ref() else { return Ok(()) };
        let mut out = String::from("row\towner\toffset\tmisalign\tkind\tby\tcount\tfrom\tpath\n");
        for (row, Row { key, count, path: trace }) in state.rows.iter().enumerate() {
            let from = if key.write {
                String::new()
            } else if key.from == STALE {
                "stale".into()
            } else {
                key.from.to_string()
            };
            let _ = writeln!(
                out,
                "{row}\t{:08x}\t{}\t{}\t{}\t{:08x}\t{count}\t{from}\t{}",
                key.owner,
                key.offset,
                key.misalign,
                if key.write { "w" } else { "r" },
                key.by,
                trace.as_ref().map(path).unwrap_or_default(),
            );
        }
        std::fs::write(path_out, out)
    }
}

/// Starts tracking the stack `stack` (after it is mapped).
pub fn start(_stack: std::ops::Range<u32>) {
    #[cfg(feature = "frame-reads")]
    on::start(_stack);
}

/// The binding at `addr` runs from the entry `esp`, until the returned [`Run`] is dropped.
#[inline(always)]
pub fn enter(_addr: u32, _esp: u32) -> Run {
    #[cfg(feature = "frame-reads")]
    on::enter(_addr, _esp);
    Run(())
}

#[cfg(feature = "frame-reads")]
impl Drop for Run {
    fn drop(&mut self) {
        on::leave();
    }
}

/// The word holding `at` is read.
#[inline(always)]
pub(super) fn read(_at: u32) {
    #[cfg(feature = "frame-reads")]
    on::access(_at, false);
}

/// The word holding `at` is written.
#[inline(always)]
pub(super) fn write(_at: u32) {
    #[cfg(feature = "frame-reads")]
    on::access(_at, true);
}

/// Writes the accesses, a row each, to `$RBR_FRAME_READS` when it is set.
pub fn dump() -> std::io::Result<()> {
    #[cfg(feature = "frame-reads")]
    if let Some(path) = std::env::var_os("RBR_FRAME_READS") {
        return on::dump(path.as_ref());
    }
    Ok(())
}

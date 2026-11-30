//! Elapsed time on the build's progress lines: `[  12.3 s +1.2 s]` is the time since the process started and since the previous line.
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static LAST: Mutex<f64> = Mutex::new(0.);

/// Starts the clock (the first call counts; later ones do nothing).
pub fn start() {
    START.get_or_init(Instant::now);
}

/// Seconds since `start`.
pub fn elapsed() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// The line with its time stamps in front.
pub fn stamped(message: &str) -> String {
    let now = elapsed();
    let step = {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let step = now - *last;
        *last = now;
        step
    };
    format!("[{now:7.1} s +{step:5.1} s] {message}")
}

/// Prints a progress line to stderr with its time stamps.
pub fn say(message: &str) {
    eprintln!("{}", stamped(message));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_carries_the_time_since_the_start_and_since_the_last_line() {
        start();
        let line = stamped("hello");
        assert!(line.starts_with('[') && line.ends_with("s] hello"), "{line}");
        assert!(line.contains(" s +"), "{line}");
    }
}

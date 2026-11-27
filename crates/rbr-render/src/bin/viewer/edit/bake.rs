//! The Bake button: the edits file's `bake` command run on a background thread, its output kept for the panel.

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// Lines of output kept.
const KEEP: usize = 200;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Running,
    Done,
    Failed(String),
}

#[derive(Debug, Default)]
struct Run {
    status: Status,
    lines: Vec<String>,
}

/// A bake that may be running.
#[derive(Debug, Clone, Default)]
pub struct Bake(Arc<Mutex<Run>>);

impl Bake {
    fn with<T>(&self, f: impl FnOnce(&mut Run) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub fn status(&self) -> Status {
        self.with(|run| run.status.clone())
    }

    pub fn running(&self) -> bool {
        self.status() == Status::Running
    }

    /// The last `n` lines of output.
    pub fn tail(&self, n: usize) -> Vec<String> {
        self.with(|run| run.lines[run.lines.len().saturating_sub(n)..].to_vec())
    }

    /// Runs `argv` (a program and its arguments) on its own thread, unless one runs already.
    pub fn start(&self, argv: &[String]) -> Result<(), String> {
        let Some((program, arguments)) = argv.split_first() else { return Err("the bake command is empty".into()) };
        if self.running() {
            return Err("a bake is running".into());
        }
        let mut child = Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        self.with(|run| *run = Run { status: Status::Running, lines: vec![format!("$ {}", argv.join(" "))] });
        let readers: Vec<_> = [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        .map(|stream| {
            let bake = self.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    bake.with(|run| {
                        run.lines.push(line);
                        if run.lines.len() > KEEP {
                            run.lines.remove(0);
                        }
                    });
                }
            })
        })
        .collect();
        let bake = self.clone();
        std::thread::spawn(move || {
            let waited = child.wait();
            readers.into_iter().for_each(|r| _ = r.join());
            bake.with(|run| {
                run.status = match waited {
                    Ok(code) if code.success() => Status::Done,
                    Ok(code) => Status::Failed(format!("{code}")),
                    Err(e) => Status::Failed(e.to_string()),
                }
            });
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn finished(bake: &Bake) -> Status {
        let start = Instant::now();
        while bake.running() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        bake.status()
    }

    fn sh(script: &str) -> Vec<String> {
        ["sh", "-c", script].map(String::from).to_vec()
    }

    #[test]
    fn a_command_runs_off_thread_and_its_output_is_kept() {
        let bake = Bake::default();
        bake.start(&sh("echo one; echo two >&2")).unwrap();
        assert_eq!(finished(&bake), Status::Done);
        let tail = bake.tail(10);
        assert!(tail[0].starts_with("$ sh") && tail.contains(&"one".to_owned()) && tail.contains(&"two".to_owned()));
        assert_eq!(bake.tail(1).len(), 1);
    }

    #[test]
    fn a_failing_or_missing_command_is_reported() {
        let bake = Bake::default();
        bake.start(&sh("echo bad; exit 3")).unwrap();
        assert!(matches!(finished(&bake), Status::Failed(_)));
        assert!(bake.start(&["/nonexistent/program".into()]).is_err());
        assert!(bake.start(&[]).is_err());
    }

    #[test]
    fn a_second_bake_waits_for_the_first() {
        let bake = Bake::default();
        bake.start(&sh("sleep 0.3")).unwrap();
        assert!(bake.start(&sh("true")).is_err());
        assert_eq!(finished(&bake), Status::Done);
    }
}

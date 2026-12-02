//! Append-only trace of game-file reads (`RBR_DATA_TRACE`): which requested file or archive member a run
//! reads, for measuring which install files a scenario still needs.
//!
//! When `RBR_DATA_TRACE` names a file, [`Data::resolve`](crate::data::Data::resolve) and
//! [`Data::read`](crate::data::Data::read) each append one line per distinct requested DOS path, and
//! [`by_name_in`](crate::rbz::by_name_in) one per distinct archive member lookup. Each line is tab-separated:
//! `resolve`, the DOS path, which layer answered (`skin`, `patch`, `install`, `install-top`, `car-root` or
//! `embedded` for the compiled-in base; `missing` when none did) and the resolved path (`-` when missing or
//! embedded); or `member`, the archive path, the member name and `found` or `missing`
//! ([`Data::member`](crate::data::Data::member) traces its embedded fallback as an `embedded` `resolve` line for
//! the member path). When the variable is unset, each hook is one environment lookup and no return value changes.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

/// Lines already written: one line per distinct request.
fn seen() -> &'static Mutex<HashSet<String>> {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Appends `line` to `$RBR_DATA_TRACE` unless `key` was already written. Nothing when the variable is unset or the
/// file cannot be appended to; a poisoned set stops tracing rather than a read.
fn emit(key: String, line: String) {
    let Some(path) = std::env::var_os("RBR_DATA_TRACE") else { return };
    let Ok(mut seen) = seen().lock() else { return };
    if !seen.insert(key) {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write;
        let _ = writeln!(file, "{line}");
    }
}

/// Logs one `Data::resolve` request: the DOS path, which layer answered (`missing` when none did) and what it
/// resolved to.
pub fn resolve(dos_path: &str, outcome: &str, resolved: Option<&Path>) {
    let path = resolved.map(|p| p.display().to_string()).unwrap_or_else(|| "-".to_owned());
    emit(format!("resolve\t{dos_path}"), format!("resolve\t{dos_path}\t{outcome}\t{path}"));
}

/// Logs one archive member lookup: the archive, the member and whether it was found.
pub fn member(archive: &Path, name: &str, found: bool) {
    let at = if found { "found" } else { "missing" };
    let archive = archive.display();
    emit(format!("member\t{archive}\t{name}"), format!("member\t{archive}\t{name}\t{at}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A fresh directory for one test, with a file at each `(path, contents)` pair.
    fn tree(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("rbr-trace-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, contents) in files {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().expect("parent")).expect("dirs");
            std::fs::write(file, contents).expect("write");
        }
        root
    }

    /// A small `.rbz` holding `name` with `contents`, at `dir/name.zip`.
    fn zip(dir: &Path, name: &str, member: &str, contents: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        let file = std::fs::File::create(&path).expect("zip");
        let mut writer = zip::ZipWriter::new(file);
        writer.start_file(member, zip::write::SimpleFileOptions::default()).expect("entry");
        writer.write_all(contents).expect("write");
        writer.finish().expect("finish");
        path
    }

    #[test]
    fn the_trace_names_the_layer_and_the_member() {
        let dir = tree(
            "out",
            &[
                ("patch/Root/probe-patch.ini", "patch"),
                ("install/probe-install.ini", "install"),
                ("install/probe-top.ini", "top"),
                ("install/Cars/Probe/textures/body.dds", "car"),
                ("skin/textures/body.dds", "skin"),
                ("root/Cars/Probe/probe.ini", "pack"),
            ],
        );
        let trace = dir.join("trace.tsv");
        std::env::set_var("RBR_DATA_TRACE", &trace);

        let data = crate::data::Data::new(dir.join("install"), Some(dir.join("patch")));
        assert_eq!(data.resolve("Root\\probe-missing.ini"), None);
        let hit = |dos: &str| data.resolve(dos).expect(dos).display().to_string();
        assert!(hit("Root\\probe-patch.ini").contains("patch"), "patch wins");
        assert!(hit("probe-install.ini").contains("install"), "install");
        assert!(hit("Root\\probe-top.ini").contains("install"), "install top");
        let skinned = data.clone().with_skin("Probe", dir.join("skin"));
        assert!(skinned.resolve("Cars\\Probe\\textures\\body.dds").is_some());
        assert!(data.resolve("Cars\\Probe\\textures\\body.dds").is_some());
        let entry = crate::car_pack::model_entry("Probe", "probe");
        let pack = crate::data::Data::new(dir.join("nowhere"), None).with_car(dir.join("root"), entry);
        assert!(pack.resolve("Cars\\Probe\\probe.ini").is_some());

        let archive = zip(&dir, "trace-probe.rbz", "Misc/trace-probe.ini", b"x");
        let mut zip = crate::rbz::open(&archive).expect("open");
        assert!(crate::rbz::by_name_in(&archive, &mut zip, "Misc/trace-probe.ini").is_ok());
        assert!(crate::rbz::by_name_in(&archive, &mut zip, "Misc/trace-absent.ini").is_err());

        std::env::remove_var("RBR_DATA_TRACE");
        let lines: Vec<String> = std::fs::read_to_string(&trace).expect("trace").lines().map(str::to_owned).collect();
        let has =
            |dos: &str, outcome: &str| lines.iter().any(|l| l.starts_with(&format!("resolve\t{dos}\t{outcome}\t")));
        assert!(has("Root\\probe-missing.ini", "missing"), "{lines:?}");
        assert!(has("Root\\probe-patch.ini", "patch"), "{lines:?}");
        assert!(has("probe-install.ini", "install"), "{lines:?}");
        assert!(has("Root\\probe-top.ini", "install-top"), "{lines:?}");
        assert!(has("Cars\\Probe\\textures\\body.dds", "skin"), "{lines:?}");
        assert!(has("Cars\\Probe\\probe.ini", "car-root"), "{lines:?}");
        let member = |wanted: &str| {
            lines
                .iter()
                .any(|l| l.starts_with("member\t") && l.contains(&archive.display().to_string()) && l.ends_with(wanted))
        };
        assert!(member("\tMisc/trace-probe.ini\tfound"), "{lines:?}");
        assert!(member("\tMisc/trace-absent.ini\tmissing"), "{lines:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

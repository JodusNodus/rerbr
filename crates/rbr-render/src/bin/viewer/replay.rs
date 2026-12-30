//! Watching a replay (`--replay FILE`): the file's header holds the viewer arguments that drove
//! (`rbr_recording::replay`), its frames the drive's last start, run again by the stepping process.

use std::path::Path;

/// Remove output or automation options together with their values.
fn without(args: &[String], flags: &[&str]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        if flags.contains(&arg.as_str()) {
            words.next();
        } else {
            out.push(arg.clone());
        }
    }
    out
}

/// The viewer arguments that watch the replay read from `path` (its header's arguments, `header`): the header's
/// viewer arguments, the current command line's extra arguments over them (so they override, for example `--view`),
/// then `--live` with the header's stepping command serving `path`. The header's viewer arguments lose
/// `--save-replay`, `--save-ghost` and `--best-ghost`, and the volumes and the sound it was driven with, and its language, which are the
/// watcher's (each with its value), and the stepping command loses
/// `--frames-out`, `--replay-out` and `--pilot` (each with its value). The current command line keeps its own
/// `--replay FILE`: the viewer's marker that it watches.
pub fn expand(header: &[String], current: &[String], path: &str) -> Vec<String> {
    let drive = rbr_recording::replay::DriveArgs::split(header);
    let sound = ["--volumes", "--volume", "--cabin-sound", "--spatial"];
    let theirs = [&sound[..], &["--language"]].concat();
    let viewer = without(&without(drive.viewer, &["--save-replay", "--save-ghost", "--best-ghost"]), &theirs);
    let command = without(drive.command.unwrap_or_default(), &["--frames-out", "--replay-out", "--pilot"]);
    viewer
        .into_iter()
        .chain(current.iter().cloned())
        .chain(["--live".to_owned()])
        .chain(command)
        .chain(["--replay".to_owned(), path.to_owned()])
        .collect()
}

/// Writes the replay `path`'s header for a drive with `argv` (the viewer's arguments as given, without
/// `--save-replay FILE`): its parent folder made first.
pub fn record(path: &Path, argv: &[String]) -> std::io::Result<()> {
    let args = without(argv, &["--save-replay"]);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, rbr_recording::replay::header(&args))?;
    match std::fs::remove_file(rbr_recording::replay::result_path(path)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn recording_over_a_path_clears_its_previous_result() {
        let dir = std::env::temp_dir().join(format!("rerbr-replay-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("drive.rrp");
        rbr_recording::replay::save_result(&path, &Default::default()).unwrap();
        record(&path, &["--save-replay".into(), path.display().to_string(), "track-54_E".into()]).unwrap();
        assert!(!rbr_recording::replay::result_path(&path).exists());
        assert_eq!(rbr_recording::replay::read_args(std::fs::File::open(&path).unwrap()).unwrap(), ["track-54_E"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn replay_runs_the_headers_command_with_the_current_viewer_arguments() {
        let header = [
            "track-54_E",
            "--car",
            "COROLLA",
            // Before the levers: four volumes beside the overall one, the rally sound and the places a choice.
            "--volume",
            "1",
            "--volumes",
            "1,1.61,1,1",
            "--cabin-sound",
            "on",
            "--spatial",
            "off",
            "--save-replay",
            "/r/old.rrp",
            "--save-ghost",
            "g.gho",
            "--best-ghost",
            "b.ghc",
            "--ghost",
            "r.gho",
            "--live",
            "/b/rbr-standalone",
            "--live",
            "--boot",
            "--pilot",
            "autopilot",
            "--frames-out",
            "f.rtf",
            "--stage",
            "track-54_E",
        ]
        .map(str::to_owned);
        let current = ["--replay", "/r/a.rrp", "--view", "cockpit"].map(str::to_owned);
        assert_eq!(
            expand(&header, &current, "/r/a.rrp"),
            [
                "track-54_E",
                "--car",
                "COROLLA",
                "--ghost",
                "r.gho",
                "--replay",
                "/r/a.rrp",
                "--view",
                "cockpit",
                "--live",
                "/b/rbr-standalone",
                "--live",
                "--boot",
                "--stage",
                "track-54_E",
                "--replay",
                "/r/a.rrp",
            ]
            .map(str::to_owned)
            .to_vec()
        );
    }

    #[test]
    fn the_expanded_watch_parses_with_replay_on_both_sides() {
        let header = ["track-54_E", "--car", "COROLLA", "--live", "/b/rbr-standalone", "--live"].map(str::to_owned);
        let current = ["--replay", "/r/a.rrp", "--view", "cockpit"].map(str::to_owned);
        let args = crate::args::parse_args(expand(&header, &current, "/r/a.rrp").into_iter()).unwrap();
        let video_args = ["--replay", "/r/a.rrp", "--video", "clip.mp4", "--size", "1280x720", "--video-fps", "30"]
            .map(str::to_owned);
        let video = crate::args::parse_args(expand(&header, &video_args, "/r/a.rrp").into_iter()).unwrap();
        assert_eq!(video.video, Some(PathBuf::from("clip.mp4")));
        assert_eq!(video.video_fps, 30.0);
        assert!(video.live.unwrap().ends_with(&["--replay-pace".into(), "free".into()]));
        assert_eq!(args.replay, Some(PathBuf::from("/r/a.rrp")));
        assert_eq!(args.view.map(|v| v.name().to_owned()).as_deref(), Some("cockpit"));
        assert_eq!(args.live.unwrap()[2..], ["--replay".to_owned(), "/r/a.rrp".to_owned()]);
        let args = crate::args::parse_args(
            ["--save-replay", "/r/a.rrp", "--live", "/b/rbr-standalone"].map(str::to_owned).into_iter(),
        )
        .unwrap();
        assert_eq!(args.save_replay, Some(PathBuf::from("/r/a.rrp")));
    }
}

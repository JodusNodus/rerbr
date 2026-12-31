//! A newer release on GitHub: checked once at the start, on its own thread. When there is one its notes open in a
//! popup, once per start, with a link to its page; the sidebar's status area keeps a link that opens the popup
//! again. On Windows and Linux its button installs the release and starts it ([`install`]), when the release is signed
//! and the launcher's folder can be written to; else it opens the page. Nothing is downloaded before the player asks; a failed
//! check shows nothing.

mod install;

pub use install::restart;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use egui::{RichText, Ui};
use rbr_lang::t;

use crate::job::{Job, Progress};
use crate::kit;
use crate::official::gallery::size_text;
use crate::theme::{semibold, TEXT, TEXT_2, WARN};

/// The published releases, newest first (drafts are not listed). `RERBR_RELEASES` names another list, for trying a
/// release before it is published: its `update.txt` needs our signature too.
const RELEASES: &str = "https://api.github.com/repos/JodusNodus/rerbr/releases?per_page=20";
/// The releases' page; a release's is `tag/` and its tag below it.
const PAGE: &str = "https://github.com/JodusNodus/rerbr/releases/";

/// A newer release: its tag, its notes (GitHub's Markdown) and its files, by name with their addresses.
#[derive(Debug, PartialEq)]
struct Release {
    tag: String,
    notes: String,
    assets: Vec<(String, String)>,
}

impl Release {
    /// The address of the file `name`.
    fn asset(&self, name: &str) -> Option<&str> {
        self.assets.iter().find(|(n, _)| n == name).map(|(_, url)| url.as_str())
    }
}

/// The newer release, once the check found one.
static NEWER: OnceLock<Release> = OnceLock::new();
/// What it replaces and its package, when it can be installed. Set before [`NEWER`].
static PACKAGE: OnceLock<(install::Place, install::Package)> = OnceLock::new();
/// Whether the check has ended, found or not.
static CHECKED: AtomicBool = AtomicBool::new(false);
/// Whether the popup shows; it opens on its own the first time the check finds a release.
static OPEN: AtomicBool = AtomicBool::new(true);

/// Ends the last run's update in the programs' folder `here`, then starts the check.
pub fn start(here: &Path) {
    install::finish(here);
    std::thread::spawn(|| {
        let url = std::env::var("RERBR_RELEASES").unwrap_or_else(|_| RELEASES.to_owned());
        let body = crate::gvrc::agent().get(&url).call().and_then(|mut r| r.body_mut().read_to_string());
        match body {
            Ok(body) => {
                if let Some(release) = newer(env!("CARGO_PKG_VERSION"), &body) {
                    if let Some(place) = install::Place::find() {
                        match install::package(&release, &place) {
                            Ok(package) => _ = PACKAGE.set((place, package)),
                            Err(e) => eprintln!("launcher: update check: {e}"),
                        }
                    }
                    let _ = NEWER.set(release);
                }
            }
            Err(e) => eprintln!("launcher: update check: {e}"),
        }
        CHECKED.store(true, Ordering::Relaxed);
    });
}

/// The link that opens the popup, when there is a newer release.
pub fn link(ui: &mut Ui) {
    if let Some(release) = NEWER.get() {
        if ui.link(t!("update.whats_new", version = release.tag)).clicked() {
            OPEN.store(true, Ordering::Relaxed);
        }
    }
}

/// Shows the newer release: its popup, or the releases' page when the check has found none.
pub fn show() {
    match NEWER.get() {
        Some(_) => OPEN.store(true, Ordering::Relaxed),
        None => crate::crash::open(PAGE.as_ref()),
    }
}

/// The popup, and the install its button starts.
#[derive(Default)]
pub struct Updater {
    job: Option<Job<PathBuf>>,
    /// Why the last try failed.
    problem: Option<String>,
    /// The new launcher, once it is in its place: the window closes and starts it.
    pub installed: Option<PathBuf>,
}

impl Updater {
    /// The popup with the newer release's notes and its button, while it is open. `idle`: nothing runs that the restart
    /// would end.
    pub fn popup(&mut self, ctx: &egui::Context, idle: bool) {
        let Some(release) = NEWER.get() else {
            // The window wakes to show the popup when the check ends.
            if !CHECKED.load(Ordering::Relaxed) {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            return;
        };
        if let Some(result) = self.job.as_mut().and_then(Job::result) {
            self.job = None;
            match result {
                Ok(launcher) => self.installed = Some(launcher),
                Err(e) => self.problem = Some(e).filter(|e| !crate::job::cancelled(e)),
            }
        }
        if OPEN.load(Ordering::Relaxed) {
            self.modal(ctx, release, PACKAGE.get(), idle);
        }
    }

    /// The popups `--screenshot` draws, by name: an update offered, on its way and failed.
    pub fn screenshots() -> [(&'static str, Updater); 3] {
        let job = Job::start(|report, cancel| {
            report(&Progress {
                step: t!("official.downloading"),
                done: 72 << 20,
                total: 158 << 20,
                ..Progress::default()
            });
            while !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(crate::job::CANCELLED.into())
        });
        let problem = t!("official.download_stopped", why = "timeout: global");
        [
            ("update", Updater::default()),
            ("update-running", Updater { job: Some(job), ..Updater::default() }),
            ("update-failed", Updater { problem: Some(problem), ..Updater::default() }),
        ]
    }

    /// The popup with a fixed release, for `--screenshot`.
    pub fn screenshot(&mut self, ctx: &egui::Context) {
        let notes =
            "The twelfth alpha.\n\n## New\n\n- **Cars and stages.** ReRBR's own are downloads now.\n- **Updates.** \
                     ReRBR installs a new version itself.\n";
        let release = Release { tag: "v0.1.0-alpha.99".into(), notes: notes.into(), assets: Vec::new() };
        self.modal(ctx, &release, Some(&install::example()), true);
    }

    fn modal(
        &mut self,
        ctx: &egui::Context,
        release: &Release,
        package: Option<&(install::Place, install::Package)>,
        idle: bool,
    ) {
        let url = format!("{PAGE}tag/{}", release.tag);
        let (mut close, mut start) = (false, None);
        let subtitle = t!("update.you_have", version = env!("CARGO_PKG_VERSION"));
        let result = kit::modal(
            ctx,
            "update",
            &t!("update.is_out", version = release.tag),
            Some(&subtitle),
            |ui| {
                if let Some(problem) = &self.problem {
                    let problem = format!("⚠ {}", t!("update.failed", why = problem));
                    ui.add(egui::Label::new(RichText::new(problem).color(WARN)).wrap());
                }
                markdown(ui, &release.notes);
            },
            |ui| {
                if let Some(job) = &self.job {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| job.progress_ui(ui));
                    return;
                }
                if let Some(package) = package {
                    let label = format!("{} · {}", t!("update.restart"), size_text(package.1.size));
                    let button = ui.add_enabled(idle, kit::primary_button(&label, None));
                    if button.on_disabled_hover_text(t!("update.busy")).clicked() {
                        start = Some(package.clone());
                    }
                }
                // Without a package, or when it failed.
                let page = |ui: &mut Ui| match package {
                    None => ui.add(kit::primary_button(t!("common.download"), None)),
                    Some(_) => ui.button(t!("common.download")),
                };
                if (package.is_none() || self.problem.is_some()) && page(ui).on_hover_text(&url).clicked() {
                    crate::crash::open(url.as_ref());
                    close = true;
                }
                close |= ui.button(t!("update.later")).clicked();
            },
        );
        if let Some((place, package)) = start {
            self.problem = None;
            self.job = Some(Job::start(move |report, cancel| install::install(&place, &package, report, cancel)));
        }
        if close || result.closed() {
            // Its download goes on from there the next time.
            if let Some(job) = &self.job {
                job.cancel.store(true, Ordering::Relaxed);
            }
            OPEN.store(false, Ordering::Relaxed);
        }
    }
}

/// The release notes: headings, paragraphs and list items, with their bold, code and links. A paragraph's or item's
/// lines are joined (GitHub wraps them); a table shows as its rows' cells, without the rule under its header.
fn markdown(ui: &mut Ui, notes: &str) {
    ui.spacing_mut().item_spacing.y = 6.0;
    for block in blocks(notes) {
        match block {
            Block::Heading(text) => {
                ui.add_space(6.0);
                ui.label(RichText::new(text).size(14.0).family(semibold()).color(TEXT));
            }
            Block::Text(text) => inline(ui, &text),
            Block::Item(text) => {
                ui.horizontal_top(|ui| {
                    // Painted: the font's bullet is a speck.
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 18.0), egui::Sense::hover());
                    ui.painter().circle_filled(egui::pos2(rect.left() + 3.0, rect.top() + 11.0), 2.0, TEXT_2);
                    ui.vertical(|ui| inline(ui, &text));
                });
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Block {
    Heading(String),
    Text(String),
    Item(String),
}

/// The notes' blocks: a line starting a heading, an item or a table row starts a block; an indented or plain line
/// continues the one before it, and a blank line ends it.
fn blocks(notes: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut open = false;
    for line in notes.lines().map(str::trim_end) {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            open = false;
        } else if let Some(heading) =
            trimmed.trim_start_matches('#').strip_prefix(' ').filter(|_| trimmed.starts_with('#'))
        {
            blocks.push(Block::Heading(heading.trim().to_owned()));
            open = false;
        } else if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            blocks.push(Block::Item(item.to_owned()));
            open = true;
        } else if let Some(row) = trimmed.strip_prefix('|') {
            let cells: Vec<_> = row.trim_end_matches('|').split('|').map(str::trim).collect();
            if !cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':'))) {
                blocks.push(Block::Text(cells.join(" · ")));
            }
            open = false;
        } else if let (true, Some(Block::Text(text) | Block::Item(text))) = (open, blocks.last_mut()) {
            text.push(' ');
            text.push_str(trimmed);
        } else {
            blocks.push(Block::Text(trimmed.to_owned()));
            open = true;
        }
    }
    blocks
}

/// One piece of a line: plain, bold or code text, or a link.
#[derive(Debug, PartialEq)]
enum Span<'a> {
    Plain(&'a str),
    Bold(&'a str),
    Code(&'a str),
    Link(&'a str, &'a str),
}

/// A line's text, wrapping, with its bold, code and links.
fn inline(ui: &mut Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans(text) {
            match span {
                Span::Plain(t) => _ = ui.label(RichText::new(t).color(TEXT_2)),
                Span::Bold(t) => _ = ui.label(RichText::new(t).family(semibold()).color(TEXT)),
                Span::Code(t) => _ = ui.label(RichText::new(t).code()),
                Span::Link(t, url) => {
                    if ui.link(t).on_hover_text(url).clicked() {
                        crate::crash::open(url.as_ref());
                    }
                }
            }
        }
    });
}

/// `text`'s spans: `**bold**`, `` `code` `` and `[text](url)`; an unclosed mark is plain text.
fn spans(mut text: &str) -> Vec<Span<'_>> {
    let mut spans = Vec::new();
    let mut plain = 0;
    while plain < text.len() {
        let rest = &text[plain..];
        let found = if let Some(r) = rest.strip_prefix("**") {
            r.split_once("**").map(|(b, after)| (Span::Bold(b), after))
        } else if let Some(r) = rest.strip_prefix('`') {
            r.split_once('`').map(|(c, after)| (Span::Code(c), after))
        } else if let Some(r) = rest.strip_prefix('[') {
            r.split_once("](").and_then(|(t, r)| r.split_once(')').map(|(url, after)| (Span::Link(t, url), after)))
        } else {
            None
        };
        match found {
            Some((span, after)) => {
                if plain > 0 {
                    spans.push(Span::Plain(&text[..plain]));
                }
                spans.push(span);
                text = after;
                plain = 0;
            }
            None => plain += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    if !text.is_empty() {
        spans.push(Span::Plain(text));
    }
    spans
}

/// The release with the highest `v` tag in `body` (the API's JSON), when it is above `current`.
fn newer(current: &str, body: &str) -> Option<Release> {
    let releases: Vec<serde_json::Value> = serde_json::from_str(body).ok()?;
    let current = key(current)?;
    let tagged = releases.iter().filter_map(|r| Some((r["tag_name"].as_str()?, r)));
    let (_, tag, release) = tagged
        .filter_map(|(tag, r)| Some((key(tag.strip_prefix('v')?)?, tag, r)))
        .filter(|(k, _, _)| *k > current)
        .max_by(|a, b| a.0.cmp(&b.0))?;
    let asset =
        |a: &serde_json::Value| Some((a["name"].as_str()?.to_owned(), a["browser_download_url"].as_str()?.to_owned()));
    Some(Release {
        tag: tag.to_owned(),
        notes: release["body"].as_str().unwrap_or_default().replace("\r\n", "\n"),
        assets: release["assets"].as_array().into_iter().flatten().filter_map(asset).collect(),
    })
}

pub(crate) type Key<'a> = (Vec<u64>, bool, Vec<(bool, u64, &'a str)>);

/// A version's order: the numbers, then a release above its pre-releases, then the pre-release's parts (a number
/// below a word, as in semver).
pub(crate) fn key(version: &str) -> Option<Key<'_>> {
    let (core, pre) = version.split_once('-').map_or((version, None), |(c, p)| (c, Some(p)));
    let numbers = core.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u64>>>()?;
    let parts =
        pre.map_or(Vec::new(), |p| p.split('.').map(|s| s.parse().map_or((true, 0, s), |n| (false, n, ""))).collect());
    Some((numbers, pre.is_none(), parts))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(tags: &[&str]) -> String {
        let asset = serde_json::json!({ "name": "a.zip", "browser_download_url": "https://x/a.zip" });
        let release = |t| serde_json::json!({ "tag_name": t, "body": format!("notes of {t}"), "assets": [asset] });
        let releases = tags.iter().map(release);
        serde_json::Value::from_iter(releases).to_string()
    }

    fn tag(release: Option<Release>) -> Option<String> {
        release.map(|r| r.tag)
    }

    #[test]
    fn the_highest_newer_v_tag_is_offered_with_its_notes() {
        let releases = body(&["test-data-v9", "v0.1.0-alpha.10", "v0.1.0-alpha.9", "v0.1.0-alpha.3"]);
        let release = newer("0.1.0-alpha.3", &releases).unwrap();
        assert_eq!((&*release.tag, &*release.notes), ("v0.1.0-alpha.10", "notes of v0.1.0-alpha.10"));
        assert_eq!((release.asset("a.zip"), release.asset("b.zip")), (Some("https://x/a.zip"), None));
        assert_eq!(tag(newer("0.1.0-alpha.10", &releases)), None);
        assert_eq!(tag(newer("0.1.0-alpha.11", &releases)), None);
    }

    #[test]
    fn versions_order_as_in_semver() {
        let order = ["0.1.0-alpha.2", "0.1.0-alpha.10", "0.1.0-beta", "0.1.0-rc.1", "0.1.0", "0.1.1", "0.10.0"];
        for pair in order.windows(2) {
            assert!(key(pair[0]) < key(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(key("0.1.x"), None);
    }

    #[test]
    fn nothing_without_releases() {
        assert_eq!(tag(newer("0.1.0", "[]")), None);
        assert_eq!(tag(newer("0.1.0", "not json")), None);
        assert_eq!(tag(newer("0.1.0", &body(&["test-data-v3", "vnext"]))), None);
    }

    #[test]
    fn notes_split_into_headings_paragraphs_items_and_rows() {
        let notes = "The ninth alpha,\nwrapped.\n\n## New\n\n- **One.** First\n  continued.\n- Two\n\n\
                     | System | File |\n| --- | --- |\n| Linux | `a.AppImage` |\n";
        assert_eq!(
            blocks(notes),
            [
                Block::Text("The ninth alpha, wrapped.".into()),
                Block::Heading("New".into()),
                Block::Item("**One.** First continued.".into()),
                Block::Item("Two".into()),
                Block::Text("System · File".into()),
                Block::Text("Linux · `a.AppImage`".into()),
            ]
        );
    }

    #[test]
    fn spans_find_bold_code_and_links() {
        assert_eq!(
            spans("**New.** See [the page](https://x/y) and `f`, a * star [and](no link"),
            [
                Span::Bold("New."),
                Span::Plain(" See "),
                Span::Link("the page", "https://x/y"),
                Span::Plain(" and "),
                Span::Code("f"),
                Span::Plain(", a * star [and](no link"),
            ]
        );
    }
}

//! A newer release on GitHub: checked once at the start, on its own thread. When there is one its notes open in a
//! popup, once per start, with a link to its page; the sidebar's status area keeps a link that opens the popup
//! again. Nothing is downloaded; a failed check shows nothing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use egui::{RichText, Ui};

use crate::kit;
use crate::theme::{semibold, TEXT, TEXT_2};

/// The published releases, newest first (drafts are not listed).
const RELEASES: &str = "https://api.github.com/repos/JodusNodus/rerbr/releases?per_page=20";
/// The releases' page; a release's is `tag/` and its tag below it.
const PAGE: &str = "https://github.com/JodusNodus/rerbr/releases/";

/// A newer release: its tag and its notes (GitHub's Markdown).
#[derive(Debug, PartialEq)]
struct Release {
    tag: String,
    notes: String,
}

/// The newer release, once the check found one.
static NEWER: OnceLock<Release> = OnceLock::new();
/// Whether the check has ended, found or not.
static CHECKED: AtomicBool = AtomicBool::new(false);
/// Whether the popup shows; it opens on its own the first time the check finds a release.
static OPEN: AtomicBool = AtomicBool::new(true);

/// Starts the check.
pub fn start() {
    std::thread::spawn(|| {
        let body = crate::gvrc::agent().get(RELEASES).call().and_then(|mut r| r.body_mut().read_to_string());
        match body {
            Ok(body) => _ = newer(env!("CARGO_PKG_VERSION"), &body).map(|release| NEWER.set(release)),
            Err(e) => eprintln!("launcher: update check: {e}"),
        }
        CHECKED.store(true, Ordering::Relaxed);
    });
}

/// The link that opens the popup, when there is a newer release.
pub fn link(ui: &mut Ui) {
    if let Some(release) = NEWER.get() {
        if ui.link(format!("ReRBR {} is out: what's new", release.tag)).clicked() {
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

/// The popup with the newer release's notes and its download link, while it is open.
pub fn popup(ctx: &egui::Context) {
    let Some(release) = NEWER.get() else {
        // The window wakes to show the popup when the check ends.
        if !CHECKED.load(Ordering::Relaxed) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        return;
    };
    if !OPEN.load(Ordering::Relaxed) {
        return;
    }
    let url = format!("{PAGE}tag/{}", release.tag);
    let mut close = false;
    let subtitle = format!("You have {}", env!("CARGO_PKG_VERSION"));
    let result = kit::modal(
        ctx,
        "update",
        &format!("ReRBR {} is out", release.tag),
        Some(&subtitle),
        |ui| markdown(ui, &release.notes),
        |ui| {
            if ui.add(kit::primary_button("Download", None)).on_hover_text(&url).clicked() {
                crate::crash::open(url.as_ref());
                close = true;
            }
            close |= ui.button("Later").clicked();
        },
    );
    if close || result.closed() {
        OPEN.store(false, Ordering::Relaxed);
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
    Some(Release { tag: tag.to_owned(), notes: release["body"].as_str().unwrap_or_default().replace("\r\n", "\n") })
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
        let releases = tags.iter().map(|t| serde_json::json!({ "tag_name": t, "body": format!("notes of {t}") }));
        serde_json::Value::from_iter(releases).to_string()
    }

    fn tag(release: Option<Release>) -> Option<String> {
        release.map(|r| r.tag)
    }

    #[test]
    fn the_highest_newer_v_tag_is_offered_with_its_notes() {
        let releases = body(&["test-data-v9", "v0.1.0-alpha.10", "v0.1.0-alpha.9", "v0.1.0-alpha.3"]);
        let release = newer("0.1.0-alpha.3", &releases).unwrap();
        assert_eq!(release, Release { tag: "v0.1.0-alpha.10".into(), notes: "notes of v0.1.0-alpha.10".into() });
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

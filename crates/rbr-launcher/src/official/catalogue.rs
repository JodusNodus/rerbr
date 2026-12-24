//! The published packs: a signed list at [`URL`], read at the start, naming each pack's archive with its size and
//! SHA-256. Get more cars and Get more stages show it above the community's ([`Form::packs_card_ui`]). A pack is
//! downloaded in parts into `<player>/official/.downloads/`, so a download cut short goes on where it stopped, and is
//! installed as a dropped one is once its hash is right.
//!
//! An installed car's newer version is downloaded in the background and installed at the next start
//! ([`install_waiting`]), unless Settings turns that off; a stage's waits for the player, as it can be 1 GB.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use egui::{Align, Layout, RichText};
use sha2::{Digest, Sha256};

use super::{Kind, Manifest};
use crate::content::kind::pack;
use crate::content::{Goto, Outcome, Refresh};
use crate::get_page::GetMore;
use crate::job::{with_path, Counter, Report};
use crate::theme::{medium, mono, TEXT, TEXT_2, TEXT_3, WARN};
use crate::{gvrc, kit, Form};

type Fail = String;

/// The list. `RERBR_CATALOGUE` names another one, for trying it before it is published: it needs our signature too.
const URL: &str = "https://jodusnodus.github.io/rerbr-content/catalogue.txt";
/// The Ed25519 keys whose signature the list may have.
const KEYS: &[[u8; 32]] = &[[
    0xde, 0xcc, 0x1d, 0x18, 0x4f, 0x51, 0x8e, 0xc4, 0x72, 0x92, 0x96, 0xed, 0xe0, 0x8f, 0xef, 0x04, 0xac, 0xc8, 0x25,
    0xe9, 0xe1, 0xb0, 0xae, 0x82, 0x47, 0x2e, 0x83, 0x41, 0x04, 0x1a, 0x6b, 0xc8,
]];
/// The part of an archive one request asks for: small enough to end within the agent's 15 minutes at 75 kB/s.
const PART: u64 = 64 << 20;
/// The downloads' folder in the packs' folder.
const DOWNLOADS: &str = ".downloads";

/// A published version of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub pack: Manifest,
    url: String,
    size: u64,
    sha256: String,
}

/// The list as last read: none before the first read ends.
static LIST: Mutex<Option<Result<Vec<Entry>, Fail>>> = Mutex::new(None);
/// Whether a read is going.
static READING: AtomicBool = AtomicBool::new(false);
/// Stops the background download ([`stop_background`]); it goes on at the next start.
static STOP: AtomicBool = AtomicBool::new(false);
/// Held by the download that runs: the background's and the player's may want the same archive.
static DOWNLOADING: Mutex<()> = Mutex::new(());

/// The newest version of each pack in the list `text` this launcher can use: its first line is the signature of the
/// rest, in hex, by one of `keys`. A pack made for a newer ReRBR is left out.
fn parse(text: &str, keys: &[[u8; 32]]) -> Result<Vec<Entry>, Fail> {
    let (signature, list) = text.split_once('\n').ok_or("the pack list is empty")?;
    let signature = unhex(signature.trim()).ok_or("the pack list has no signature")?;
    let signed = |key: &[u8; 32]| {
        let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key);
        key.verify(list.as_bytes(), &signature).is_ok()
    };
    if !keys.iter().any(signed) {
        return Err("the pack list's signature is wrong".into());
    }
    let list: serde_json::Value = serde_json::from_str(list).map_err(|e| format!("the pack list: {e}"))?;
    let entry = |value: &serde_json::Value| {
        let field = |name: &str| value[name].as_str().map(str::to_owned);
        Some(Entry {
            pack: Manifest::parse(&value.to_string()).ok()?,
            url: field("url")?,
            size: value["size"].as_u64()?,
            sha256: field("sha256").filter(|h| h.len() == 64 && unhex(h).is_some())?,
        })
    };
    let mut newest: Vec<Entry> = Vec::new();
    for entry in list["packs"].as_array().ok_or("the pack list has no packs")?.iter().filter_map(entry) {
        match newest.iter_mut().find(|e| e.pack.id == entry.pack.id) {
            Some(listed) if entry.pack.newer_than(&listed.pack) => *listed = entry,
            Some(_) => {}
            None => newest.push(entry),
        }
    }
    newest.sort_by_key(|e| e.pack.name.to_lowercase());
    Ok(newest)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    let pair = |p: &[u8]| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok();
    (!digits.is_empty() && digits.len().is_multiple_of(2)).then(|| digits.chunks(2).map(pair).collect()).flatten()
}

/// Reads the list on its own thread, unless a read is going; then `done` with it.
fn read(done: impl FnOnce(&[Entry]) + Send + 'static) {
    if READING.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let url = std::env::var("RERBR_CATALOGUE").unwrap_or_else(|_| URL.to_owned());
        let body = gvrc::agent().get(&url).call().and_then(|mut r| r.body_mut().read_to_string());
        let list = body.map_err(|e| format!("Could not read the pack list: {e}")).and_then(|text| parse(&text, KEYS));
        if let Err(e) = &list {
            eprintln!("launcher: {e}");
        }
        *LIST.lock().unwrap() = Some(list.clone());
        READING.store(false, Ordering::Relaxed);
        done(&list.unwrap_or_default());
    });
}

/// Reads the list at the start; with `updates` the newer versions of the installed cars in `home` are downloaded after it.
pub fn start(home: PathBuf, updates: bool) {
    read(move |list| {
        drop_parts(&home, list);
        let installed = super::installed(&home);
        let cars = list.iter().filter(|e| e.pack.kind == Kind::Car && updates && update(e, &installed).is_some());
        for entry in cars {
            match download(&home, entry, &|_| {}, &STOP) {
                Ok(_) => eprintln!("launcher: {} {} installs at the next start", entry.pack.name, entry.pack.version),
                Err(e) => return eprintln!("launcher: {}: {e}", entry.pack.name),
            }
        }
    });
}

/// Removes the parts of archives no longer in `list`, unless it is empty (it was not read).
fn drop_parts(home: &Path, list: &[Entry]) {
    let parts = fs::read_dir(home.join(super::DIR).join(DOWNLOADS)).into_iter().flatten().filter_map(Result::ok);
    for path in parts.map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "part")) {
        if !list.is_empty() && !list.iter().any(|e| path.file_stem().is_some_and(|s| s == e.sha256.as_str())) {
            drop(fs::remove_file(path));
        }
    }
}

/// Stops the background download: a drive has the machine to itself.
pub fn stop_background() {
    STOP.store(true, Ordering::Relaxed);
}

/// The installed version `entry` is newer than.
fn update<'a>(entry: &Entry, installed: &'a [Manifest]) -> Option<&'a Manifest> {
    installed.iter().find(|m| m.id == entry.pack.id && entry.pack.newer_than(m))
}

/// The whole archive of `entry` in `home`'s downloads, its hash checked.
fn download(home: &Path, entry: &Entry, report: Report<'_>, cancel: &AtomicBool) -> Result<PathBuf, Fail> {
    let _one = DOWNLOADING.lock().unwrap_or_else(|e| e.into_inner());
    let dir = home.join(super::DIR).join(DOWNLOADS);
    let path = dir.join(format!("{}-{}.zip", entry.pack.id, entry.pack.version));
    if path.exists() {
        return Ok(path);
    }
    fs::create_dir_all(&dir).map_err(with_path(&dir))?;
    // Named by the hash: a part of another archive is never gone on with.
    let part = dir.join(format!("{}.part", entry.sha256));
    let mut file = OpenOptions::new().create(true).append(true).open(&part).map_err(with_path(&part))?;
    let have = file.metadata().map_err(with_path(&part))?.len();
    let mut count = Counter { step: "Downloading", done: have, total: entry.size, report, cancel };
    count.add(0)?;
    let agent = gvrc::agent();
    while count.done < entry.size {
        let range = format!("bytes={}-{}", count.done, (count.done + PART).min(entry.size) - 1);
        let error = |e: &dyn std::fmt::Display| format!("the download stopped: {e}. Start it again to go on");
        let mut response = agent.get(&entry.url).header("Range", range).call().map_err(|e| error(&e))?;
        // A server that gives no parts sends the whole archive.
        if response.status() != 206 {
            file.set_len(0).map_err(with_path(&part))?;
            count.done = 0;
        }
        let before = count.done;
        let mut body = response.body_mut().as_reader().take(entry.size - count.done);
        let mut buffer = vec![0; 64 << 10];
        loop {
            let n = body.read(&mut buffer).map_err(|e| error(&e))?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n]).map_err(with_path(&part))?;
            count.add(n as u64)?;
        }
        if count.done == before {
            return Err(error(&"the server sent nothing"));
        }
    }
    drop(file);
    let mut hash = Sha256::new();
    File::open(&part).and_then(|mut f| io::copy(&mut f, &mut hash)).map_err(with_path(&part))?;
    if format!("{:x}", hash.finalize()) != entry.sha256 {
        fs::remove_file(&part).map_err(with_path(&part))?;
        return Err("the download is not the published file; it was removed".into());
    }
    fs::rename(&part, &path).map_err(with_path(&path))?;
    Ok(path)
}

/// Installs the downloaded archive `path` into `home`; it goes whether it installs or not.
fn install(home: &Path, path: &Path, report: Report<'_>, cancel: &AtomicBool) -> Result<pack::Installed, Fail> {
    let done = crate::content::source::open(path).and_then(|source| {
        let dir = pack::folders(&*source).into_iter().next().ok_or("no pack in the download")?;
        pack::install(&*source, &dir, home, report, cancel)
    });
    // A cancelled one is kept for the next try.
    if !cancel.load(Ordering::Relaxed) {
        fs::remove_file(path).map_err(with_path(path))?;
    }
    done
}

/// Installs the archives the background download left, before the lists are read; the lines to log. One that is no
/// longer an update (its pack was removed, or updated by hand) is dropped.
pub fn install_waiting(home: &Path) -> Vec<String> {
    let entries = fs::read_dir(home.join(super::DIR).join(DOWNLOADS)).into_iter().flatten().filter_map(Result::ok);
    let archives = entries.map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "zip"));
    let installed = super::installed(home);
    let one = |path: PathBuf| {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let updates = |m: &Manifest| {
            let version = name.strip_prefix(&m.id).and_then(|rest| rest.strip_prefix('-'));
            version.and_then(crate::update::key).is_some_and(|new| Some(new) > crate::update::key(&m.version))
        };
        if !installed.iter().any(updates) {
            return fs::remove_file(&path).err().map(|e| format!("{}: {e}", path.display()));
        }
        Some(match install(home, &path, &|_| {}, &AtomicBool::new(false)) {
            Ok(done) => format!("installed {} {}", done.now.name, done.now.version),
            Err(e) => format!("{name}: {e}"),
        })
    };
    archives.filter_map(one).collect()
}

/// Downloads and installs `entry` for the notice.
fn get(home: &Path, entry: &Entry, report: Report<'_>, cancel: &AtomicBool) -> Outcome {
    let name = &entry.pack.name;
    stop_background();
    let done = download(home, entry, report, cancel).and_then(|path| install(home, &path, report, cancel));
    match done {
        Ok(done) => {
            let goto = match done.now.kind {
                Kind::Car => Goto::Cars,
                Kind::Stage => Goto::Stage(done.now.folder.clone()),
            };
            Outcome::said(name, "ReRBR pack", pack::said(&done, home), goto).refreshing(Refresh::Packs)
        }
        Err(e) => Outcome::failed(name, "ReRBR pack", e),
    }
}

/// `bytes` for a button: `83 MB`, `1.1 GB`.
fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_000_000_000 => format!("{} MB", bytes.div_ceil(1_000_000)),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

/// For `--screenshot`: a fixed list.
pub fn screenshot() {
    let entry = |kind, id: &str, name: &str, about: &str, size, credits: &[&str]| Entry {
        pack: Manifest {
            id: id.into(),
            kind,
            name: name.into(),
            about: about.into(),
            version: "1.1.0".into(),
            folder: id.into(),
            driving: 1,
            min_rerbr: "0.1.0".into(),
            licence: "GPL-3.0-or-later".into(),
            credits: credits.iter().map(|c| (*c).to_owned()).collect(),
        },
        url: String::new(),
        size,
        sha256: String::new(),
    };
    let golf = "Front-wheel drive, 1987. Tarmac, gravel and snow setups";
    *LIST.lock().unwrap() = Some(Ok(vec![
        entry(Kind::Car, "vw-golf-ii-gti-16v-gra", "VW Golf II GTI 16V Group A", golf, 82_998_280, &[]),
        entry(Kind::Stage, "playground", "Playground", "Free roam on gravel and tarmac", 144_901_504, &["A", "B"]),
        entry(Kind::Stage, "long", "A long stage", "19 km of tarmac", 1_053_000_000, &["A"]),
    ]));
}

impl Form {
    /// The published packs of `kind`, a row each with what it is, its licence and Download or Update; and the list
    /// being read or why it was not.
    pub fn packs_card_ui(&mut self, ui: &mut egui::Ui, kind: Kind) {
        let list = LIST.lock().unwrap().clone();
        let entries = match list {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Reading ReRBR's own list…").color(TEXT_2));
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
                return;
            }
            Some(Err(e)) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("⚠ {e}")).color(WARN));
                    if kit::link(ui, "Try again").clicked() {
                        *LIST.lock().unwrap() = None;
                        read(|_| {});
                    }
                });
                return;
            }
            Some(Ok(entries)) => entries,
        };
        let entries: Vec<Entry> = entries.into_iter().filter(|e| e.pack.kind == kind).collect();
        if entries.is_empty() {
            return;
        }
        let idle = !self.content.busy() && self.child.is_none();
        let mut wanted = None;
        kit::panel(ui, |rows| {
            for entry in &entries {
                let here = self.packs.iter().find(|m| m.id == entry.pack.id);
                rows.full(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let size = size_text(entry.size);
                        let label = match here {
                            None => Some(format!("Download · {size}")),
                            Some(here) if entry.pack.newer_than(here) => Some(format!("Update · {size}")),
                            Some(_) => None,
                        };
                        match label {
                            Some(label) => {
                                if ui.add_enabled(idle, egui::Button::new(label)).clicked() {
                                    wanted = Some(entry.clone());
                                }
                            }
                            None => _ = ui.label(RichText::new("Installed").color(TEXT_2)),
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| about(ui, entry, here));
                    });
                });
            }
        });
        if kind == Kind::Car {
            let before = self.pack_updates;
            ui.add_space(6.0);
            kit::panel(ui, |rows| {
                let hint = "Downloaded in the background, installed at the next start";
                rows.switch_row("Update installed ReRBR cars", Some(hint), &mut self.pack_updates);
            });
            if self.pack_updates != before {
                self.save();
            }
        }
        if let Some(entry) = wanted {
            let home = self.here();
            self.start_run(move |report, cancel| vec![get(&home, &entry, report, cancel)]);
        }
    }

    /// The sidebar's line when an installed stage has a newer version: it opens Get more stages.
    pub fn pack_updates_link(&mut self, ui: &mut egui::Ui) {
        let text = {
            let list = LIST.lock().unwrap();
            let Some(Ok(entries)) = &*list else { return };
            let mut stages = entries.iter().filter(|e| e.pack.kind == Kind::Stage && update(e, &self.packs).is_some());
            match (stages.next(), stages.count()) {
                (None, _) => return,
                (Some(one), 0) => format!("{} {} is out", one.pack.name, one.pack.version),
                (Some(_), more) => format!("{} stages have updates", more + 1),
            }
        };
        if ui.link(text).clicked() {
            self.open_get_more(GetMore::Stages);
        }
    }
}

/// A row's text: the pack's name and versions, what it is, its licence and, behind it, the credits.
fn about(ui: &mut egui::Ui, entry: &Entry, here: Option<&Manifest>) {
    let pack = &entry.pack;
    let version = match here {
        Some(here) if here.version != pack.version => format!("{} · you have {}", pack.version, here.version),
        _ => pack.version.clone(),
    };
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&pack.name).family(medium()).color(TEXT));
        ui.label(RichText::new(version).font(mono(11.5)).color(TEXT_3));
    });
    ui.add(egui::Label::new(RichText::new(&pack.about).size(12.0).color(TEXT_2)).wrap());
    let licence = match pack.credits.len() {
        0 => pack.licence.clone(),
        n => format!("{} · {n} credits", pack.licence),
    };
    let licence = ui.label(RichText::new(licence).size(11.5).color(TEXT_3));
    if !pack.credits.is_empty() {
        licence.on_hover_text(pack.credits.join("\n"));
    }
    ui.add_space(10.0);
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;

    use super::*;
    use crate::content::kind::btb::tests::{synthetic_stage, write};
    use crate::official::tests::manifest;
    use crate::official::MANIFEST;

    /// A list of `packs` (manifest, url, size, sha256) signed by a key of its own, with that key.
    fn signed(packs: &[(String, &str, u64, String)]) -> (String, [u8; 32]) {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let entry = |(manifest, url, size, sha256): &(String, &str, u64, String)| {
            let mut value: serde_json::Value = serde_json::from_str(manifest).unwrap();
            value["url"] = (*url).into();
            value["size"] = (*size).into();
            value["sha256"] = sha256.as_str().into();
            value
        };
        let list = serde_json::json!({ "packs": packs.iter().map(entry).collect::<Vec<_>>() }).to_string();
        let signature: String = pair.sign(list.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect();
        (format!("{signature}\n{list}"), pair.public_key().as_ref().try_into().unwrap())
    }

    #[test]
    fn the_newest_usable_version_is_listed_from_a_list_we_signed() {
        let pack = |version: &str| (manifest(version, 1), "https://x/a.zip", 5, "ab".repeat(32));
        let mut newer = pack("3.0.0");
        newer.0 = newer.0.replace("0.1.0-alpha.1", "99.0.0");
        let mut hash = pack("4.0.0");
        hash.3 = "../../x".into();
        let (text, key) = signed(&[pack("1.9.0"), pack("1.10.0"), newer, hash, pack("1.2.0")]);
        let list = parse(&text, &[[0; 32], key]).unwrap();
        assert_eq!(list.iter().map(|e| e.pack.version.as_str()).collect::<Vec<_>>(), ["1.10.0"]);
        assert!(parse(&text, KEYS).unwrap_err().contains("signature is wrong"));
        assert!(parse(&text.replace("1.10.0", "1.11.0"), &[key]).unwrap_err().contains("signature is wrong"));
        assert!(parse("<html>\n</html>", &[key]).unwrap_err().contains("no signature"));
    }

    /// Serves `bytes` in the ranges asked, the first answer cut after `cut` bytes; the ranges asked go to `asked`.
    fn serve(bytes: Vec<u8>, cut: usize, asked: Arc<Mutex<Vec<String>>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/pack.zip", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (k, stream) in listener.incoming().enumerate() {
                let mut stream = stream.unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let head: Vec<String> = lines.take_while(|l| !l.is_empty()).collect();
                let range = head.iter().find_map(|l| l.to_lowercase().strip_prefix("range: bytes=").map(str::to_owned));
                let range = range.unwrap();
                let (from, to) = range.split_once('-').unwrap();
                let part = &bytes[from.parse().unwrap()..=to.parse().unwrap()];
                asked.lock().unwrap().push(range.clone());
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    part.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(if k == 0 { &part[..cut] } else { part }).unwrap();
            }
        });
        url
    }

    fn yard(dir: &Path, version: &str) -> Vec<u8> {
        let (stage, about) = (dir.join("Kiln"), dir.join("yard.json"));
        synthetic_stage(&stage, "The Yard");
        write(
            &stage.join("noise.bin"),
            &(0..200_000u32).flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes()).collect::<Vec<_>>(),
        );
        write(&about, manifest(version, 1).as_bytes());
        fs::read(crate::official::pack_folder(&stage, &about, &[], &dir.join("out")).unwrap()).unwrap()
    }

    #[test]
    fn a_download_cut_short_goes_on_and_installs_and_a_wrong_file_is_removed() {
        let dir = crate::test_dir("official-download");
        let home = dir.join("home");
        let bytes = yard(&dir, "1.1.0");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let url = serve(bytes.clone(), 300_000, asked.clone());
        let entry = |sha256: String| Entry {
            pack: Manifest::parse(&manifest("1.1.0", 1)).unwrap(),
            url: url.clone(),
            size: bytes.len() as u64,
            sha256,
        };
        let right = entry(format!("{:x}", Sha256::digest(&bytes)));
        let run = |entry: &Entry| get(&home, entry, &|_| {}, &AtomicBool::new(false));
        let cut = run(&right);
        assert!(cut.line().contains("Start it again to go on"), "{}", cut.line());
        let done = run(&right);
        assert_eq!(done.line(), "Added The Yard 1.1.0: it's in Stages");
        assert_eq!(done.refresh, Refresh::Packs);
        let last = bytes.len() - 1;
        assert_eq!(*asked.lock().unwrap(), [format!("0-{last}"), format!("300000-{last}")]);
        let downloads = home.join("official/.downloads");
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 0, "nothing kept once installed");
        // The packs' lists do not take the downloads' folder for a pack.
        assert_eq!(crate::official::installed(&home).len(), 1);
        let wrong = run(&entry("ab".repeat(32)));
        assert!(wrong.line().contains("not the published file"), "{}", wrong.line());
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_waiting_update_installs_only_over_an_older_version() {
        let dir = crate::test_dir("official-waiting");
        let home = dir.join("home");
        let waiting = home.join("official/.downloads/yard-1.1.0.zip");
        let bytes = yard(&dir, "1.1.0");
        // The pack is not installed (any more): dropped.
        write(&waiting, &bytes);
        assert_eq!(install_waiting(&home), Vec::<String>::new());
        assert!(!waiting.exists() && crate::official::installed(&home).is_empty());
        let version = |version: &str| {
            write(&home.join("official/tracks/Yard").join(MANIFEST), manifest(version, 1).as_bytes());
            write(&waiting, &bytes);
            let said = install_waiting(&home);
            assert!(!waiting.exists());
            (said, crate::official::installed(&home)[0].version.clone())
        };
        assert_eq!(version("1.0.0"), (vec!["installed The Yard 1.1.0".to_owned()], "1.1.0".to_owned()));
        assert_eq!(version("1.2.0"), (vec![], "1.2.0".to_owned()));
        // One that is no pack goes too, or every start would try it again.
        write(&home.join("official/tracks/Yard").join(MANIFEST), manifest("1.0.0", 1).as_bytes());
        write(&waiting, b"not a zip");
        assert!(install_waiting(&home)[0].starts_with("yard-1.1.0: "));
        assert!(!waiting.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}

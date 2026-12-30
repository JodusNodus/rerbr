//! The published packs: a signed list at [`URL`], read at the start, naming each pack's archive and pictures with their
//! SHA-256 (shown by [`super::gallery`]). A pack is downloaded in parts into `<player>/official/.downloads/`, so a
//! download cut short goes on where it stopped, and is installed as a dropped one is once its hash is right; no pack is
//! downloaded before the player asks. The pictures are kept there too. The packs the player has had the chance to see
//! are recorded ([`SEEN`]), so that one published since is new.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use rbr_lang::t;
use sha2::{Digest, Sha256};

use super::{Kind, Manifest};
use crate::content::kind::pack;
use crate::content::{Goto, Outcome, Refresh};
use crate::gvrc;
use crate::job::{with_path, Counter, Progress, Report};

type Fail = String;

/// The list, as committed: the account's GitHub Pages redirect to its owner's own domain. `RERBR_CATALOGUE` names
/// another one, for trying it before it is published: it needs our signature too.
const URL: &str = "https://raw.githubusercontent.com/JodusNodus/rerbr-content/main/catalogue.txt";
/// The Ed25519 keys whose signature the list may have, and a release's `update.txt` (`update::install`).
pub const KEYS: &[[u8; 32]] = &[[
    0xde, 0xcc, 0x1d, 0x18, 0x4f, 0x51, 0x8e, 0xc4, 0x72, 0x92, 0x96, 0xed, 0xe0, 0x8f, 0xef, 0x04, 0xac, 0xc8, 0x25,
    0xe9, 0xe1, 0xb0, 0xae, 0x82, 0x47, 0x2e, 0x83, 0x41, 0x04, 0x1a, 0x6b, 0xc8,
]];
/// The part of an archive one request asks for: small enough to end within the agent's 15 minutes at 75 kB/s.
const PART: u64 = 64 << 20;
/// The downloads' folder in the packs' folder.
const DOWNLOADS: &str = ".downloads";
/// The ids of the packs the player has had the chance to see, a line each, in the packs' folder.
const SEEN: &str = ".seen.txt";
/// The largest picture read.
const PICTURE_MAX: u64 = 4 << 20;

/// A picture of a pack, 16:9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub url: String,
    pub sha256: String,
}

/// A published version of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub pack: Manifest,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// The first one is its card's.
    pub pictures: Vec<Picture>,
}

/// The list as last read: none before the first read ends.
pub static LIST: Mutex<Option<Result<Vec<Entry>, Fail>>> = Mutex::new(None);
/// The ids of the packs published since the player last looked. Locked after [`LIST`].
pub static NEW: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Whether a read is going.
pub static READING: AtomicBool = AtomicBool::new(false);

/// The newest version of each pack in the list `text` that this ReRBR plays, or the newest of all when it plays none
/// ([`Manifest::needs`]). Its first line is the signature of the rest, in hex, by one of `keys`.
fn parse(text: &str, keys: &[[u8; 32]]) -> Result<Vec<Entry>, Fail> {
    let list = signed_json(t!("official.list"), text, keys)?;
    let url = |value: &serde_json::Value| value["url"].as_str().map(str::to_owned);
    let picture = |value: &serde_json::Value| Some(Picture { url: url(value)?, sha256: hash(value)? });
    let entry = |value: &serde_json::Value| {
        Some(Entry {
            pack: Manifest::parse(&value.to_string()).ok()?,
            url: url(value)?,
            size: value["size"].as_u64()?,
            sha256: hash(value)?,
            pictures: value["pictures"].as_array().into_iter().flatten().filter_map(picture).collect(),
        })
    };
    let mut newest: Vec<Entry> = Vec::new();
    for entry in list["packs"].as_array().ok_or(t!("official.no_packs"))?.iter().filter_map(entry) {
        match newest.iter_mut().find(|e| e.pack.id == entry.pack.id) {
            Some(listed) => {
                let better = match (listed.pack.needs(), entry.pack.needs()) {
                    (Some(_), None) => true,
                    (None, Some(_)) => false,
                    _ => entry.pack.newer_than(&listed.pack),
                };
                if better {
                    *listed = entry;
                }
            }
            None => newest.push(entry),
        }
    }
    newest.sort_by_key(|e| e.pack.name.to_lowercase());
    Ok(newest)
}

/// The JSON of `text`, whose first line is the signature of the rest, in hex, by one of `keys`.
pub fn signed_json(list: &str, text: &str, keys: &[[u8; 32]]) -> Result<serde_json::Value, Fail> {
    let (signature, json) = text.split_once('\n').ok_or_else(|| t!("official.list_empty", list = list))?;
    let signature = unhex(signature.trim()).ok_or_else(|| t!("official.list_unsigned", list = list))?;
    let signed = |key: &[u8; 32]| {
        let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key);
        key.verify(json.as_bytes(), &signature).is_ok()
    };
    if !keys.iter().any(signed) {
        return Err(t!("official.list_wrong_signature", list = list));
    }
    serde_json::from_str(json).map_err(|e| t!("official.list_no_json", list = list, why = e))
}

/// The SHA-256 in `value`.
pub fn hash(value: &serde_json::Value) -> Option<String> {
    value["sha256"].as_str().filter(|h| h.len() == 64 && unhex(h).is_some()).map(str::to_owned)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    let pair = |p: &[u8]| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok();
    (!digits.is_empty() && digits.len().is_multiple_of(2)).then(|| digits.chunks(2).map(pair).collect()).flatten()
}

/// Reads the list on its own thread, unless a read is going; then drops what is left in `home`'s downloads of files no
/// longer in it, and finds the new packs.
pub fn read(home: PathBuf) {
    if READING.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let url = std::env::var("RERBR_CATALOGUE").unwrap_or_else(|_| URL.to_owned());
        let body = gvrc::agent().get(&url).call().and_then(|mut r| r.body_mut().read_to_string());
        let list = body.map_err(|e| t!("official.list_unread", why = e)).and_then(|text| parse(&text, KEYS));
        let new = match &list {
            Ok(list) => {
                drop_parts(&home, list);
                fresh(&home, list)
            }
            Err(e) => {
                eprintln!("launcher: {e}");
                Vec::new()
            }
        };
        *LIST.lock().unwrap() = Some(list);
        *NEW.lock().unwrap() = new;
        READING.store(false, Ordering::Relaxed);
    });
}

/// The ids in `list` that are not in `home`'s record. A pack that needs a newer ReRBR is not among them: it is new to the
/// player once theirs plays it.
fn fresh(home: &Path, list: &[Entry]) -> Vec<String> {
    let seen = fs::read_to_string(home.join(super::DIR).join(SEEN)).unwrap_or_default();
    let ids = list.iter().filter(|e| e.pack.needs().is_none()).map(|e| &e.pack.id);
    ids.filter(|id| !seen.lines().any(|s| s == id.as_str())).cloned().collect()
}

/// Whether the player of `home` was never shown the packs: there is no record.
pub fn unseen(home: &Path) -> bool {
    !home.join(super::DIR).join(SEEN).exists()
}

/// The player was shown the packs and put them off: there is a record, and the new ones stay new.
pub fn put_off(home: &Path) {
    if let Some(Ok(list)) = &*LIST.lock().unwrap() {
        record(home, list, &NEW.lock().unwrap());
    }
}

/// Records the packs in `list` as seen, but for the `new` ones.
fn record(home: &Path, list: &[Entry], new: &[String]) {
    let dir = home.join(super::DIR);
    let usable = list.iter().filter(|e| e.pack.needs().is_none());
    let seen = usable.map(|e| &e.pack.id).filter(|id| !new.contains(id));
    let text: String = seen.map(|id| format!("{id}\n")).collect();
    let path = dir.join(SEEN);
    if let Err(e) = fs::create_dir_all(&dir).and_then(|()| fs::write(&path, text)) {
        eprintln!("launcher: {}: {e}", path.display());
    }
}

/// The new packs of `kind` (every new one without) are new no more: the player looked at them or closed the notice.
pub fn seen(home: &Path, kind: Option<Kind>) {
    let (list, mut new) = (LIST.lock().unwrap(), NEW.lock().unwrap());
    let Some(Ok(list)) = &*list else { return };
    let before = new.len();
    new.retain(|id| kind.is_some_and(|kind| list.iter().any(|e| e.pack.id == *id && e.pack.kind != kind)));
    if new.len() < before || unseen(home) {
        record(home, list, &new);
    }
}

/// Removes the downloads of archives and pictures no longer in `list`, unless it is empty.
fn drop_parts(home: &Path, list: &[Entry]) {
    let parts = fs::read_dir(home.join(super::DIR).join(DOWNLOADS)).into_iter().flatten().filter_map(Result::ok);
    let listed: Vec<&str> =
        list.iter().flat_map(|e| e.pictures.iter().map(|p| &p.sha256).chain([&e.sha256])).map(String::as_str).collect();
    for path in parts.map(|e| e.path()) {
        if !list.is_empty() && !listed.iter().any(|hash| path.file_stem().is_some_and(|s| s == *hash)) {
            drop(fs::remove_file(path));
        }
    }
}

/// The versions in `list` that are newer than the `installed` ones and that this ReRBR plays.
pub fn updates(list: &[Entry], installed: &[Manifest]) -> Vec<Entry> {
    let newer = |e: &&Entry| installed.iter().any(|m| m.id == e.pack.id && e.pack.newer_than(m));
    list.iter().filter(newer).filter(|e| e.pack.needs().is_none()).cloned().collect()
}

/// The stage the first start picks for the player.
const FIRST_STAGE: &str = "playground";

/// Whether the first start picks `pack` for the player: every car this ReRBR plays, and a stage to drive them on.
pub fn starter(pack: &Manifest) -> bool {
    pack.needs().is_none() && (pack.kind == Kind::Car || pack.id == FIRST_STAGE)
}

/// The file of `picture`: the copy in `home`'s downloads, else the published one, kept once its hash is right.
pub fn picture(home: &Path, picture: &Picture) -> Result<Vec<u8>, Fail> {
    let dir = home.join(super::DIR).join(DOWNLOADS);
    let path = dir.join(format!("{}.jpg", picture.sha256));
    let right = |bytes: &Vec<u8>| format!("{:x}", Sha256::digest(bytes)) == picture.sha256;
    if let Some(bytes) = fs::read(&path).ok().filter(right) {
        return Ok(bytes);
    }
    let response = gvrc::agent().get(&picture.url).call();
    let bytes = response.and_then(|mut r| r.body_mut().with_config().limit(PICTURE_MAX).read_to_vec());
    let bytes = bytes.map_err(|e| format!("{}: {e}", picture.url))?;
    if !right(&bytes) {
        return Err(format!("{}: not the published picture", picture.url));
    }
    fs::create_dir_all(&dir).and_then(|()| fs::write(&path, &bytes)).map_err(with_path(&path))?;
    Ok(bytes)
}

/// The whole archive at `url`, of `size` bytes, in the folder `dir`, its hash checked. One cut short goes on where it
/// stopped.
pub fn download(
    dir: &Path,
    url: &str,
    size: u64,
    sha256: &str,
    report: Report<'_>,
    cancel: &AtomicBool,
) -> Result<PathBuf, Fail> {
    // Named by the hash: a part of another archive is never gone on with.
    let path = dir.join(format!("{sha256}.zip"));
    if path.exists() {
        return Ok(path);
    }
    fs::create_dir_all(dir).map_err(with_path(dir))?;
    let part = path.with_extension("part");
    let mut file = OpenOptions::new().create(true).append(true).open(&part).map_err(with_path(&part))?;
    let have = file.metadata().map_err(with_path(&part))?.len();
    let mut count = Counter { step: t!("official.downloading"), done: have, total: size, report, cancel };
    count.add(0)?;
    let agent = gvrc::agent();
    while count.done < size {
        let range = format!("bytes={}-{}", count.done, (count.done + PART).min(size) - 1);
        let error = |e: &dyn std::fmt::Display| t!("official.download_stopped", why = e);
        let mut response = agent.get(url).header("Range", range).call().map_err(|e| error(&e))?;
        // A server that gives no parts sends the whole archive.
        if response.status() != 206 {
            file.set_len(0).map_err(with_path(&part))?;
            count.done = 0;
        }
        let before = count.done;
        let mut body = response.body_mut().as_reader().take(size - count.done);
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
            return Err(error(&t!("official.nothing_sent")));
        }
    }
    drop(file);
    let mut hash = Sha256::new();
    File::open(&part).and_then(|mut f| io::copy(&mut f, &mut hash)).map_err(with_path(&part))?;
    if format!("{:x}", hash.finalize()) != sha256 {
        fs::remove_file(&part).map_err(with_path(&part))?;
        return Err(t!("official.wrong_file").into());
    }
    fs::rename(&part, &path).map_err(with_path(&path))?;
    Ok(path)
}

/// Installs the downloaded archive `path` into `home`; it goes whether it installs or not.
fn install(home: &Path, path: &Path, report: Report<'_>, cancel: &AtomicBool) -> Result<pack::Installed, Fail> {
    let done = crate::content::source::open(path).and_then(|source| {
        let dir = pack::folders(&*source).into_iter().next().ok_or(t!("official.no_pack"))?;
        pack::install(&*source, &dir, home, report, cancel)
    });
    // A cancelled one is kept for the next try.
    if !cancel.load(Ordering::Relaxed) {
        fs::remove_file(path).map_err(with_path(path))?;
    }
    done
}

/// Downloads and installs `entry` for the notice.
pub fn get(home: &Path, entry: &Entry, report: Report<'_>, cancel: &AtomicBool) -> Outcome {
    let name = &entry.pack.name;
    let report: Report<'_> = &|p| report(&Progress { subject: name.clone(), ..p.clone() });
    let dir = home.join(super::DIR).join(DOWNLOADS);
    let path = download(&dir, &entry.url, entry.size, &entry.sha256, report, cancel);
    let done = path.and_then(|path| install(home, &path, report, cancel));
    match done {
        Ok(done) => {
            let goto = match done.now.kind {
                Kind::Car => Goto::Cars,
                Kind::Stage => Goto::Stage(done.now.folder.clone()),
            };
            Outcome::said(name, t!("content.kind.pack"), pack::said(&done, home), goto).refreshing(Refresh::Packs)
        }
        Err(e) => Outcome::failed(name, t!("content.kind.pack"), e),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;

    use super::*;
    use crate::content::kind::btb::tests::{synthetic_stage, write};
    use crate::official::tests::manifest;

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
        let newer = |version: &str| {
            let mut pack = pack(version);
            pack.0 = pack.0.replace("0.1.0-alpha.1", "99.0.0");
            pack
        };
        let other = |pack: (String, _, _, _)| (pack.0.replace("\"yard\"", "\"other\""), pack.1, pack.2, pack.3);
        let mut hash = pack("4.0.0");
        hash.3 = "../../x".into();
        let (first, second) = (other(newer("1.0.0")), other(newer("2.0.0")));
        let (text, key) = signed(&[
            newer("2.0.0"),
            pack("1.9.0"),
            pack("1.10.0"),
            newer("3.0.0"),
            hash,
            first,
            pack("1.2.0"),
            second,
        ]);
        let list = parse(&text, &[[0; 32], key]).unwrap();
        let listed: Vec<_> = list.iter().map(|e| (&*e.pack.id, &*e.pack.version, e.pack.needs())).collect();
        assert_eq!(listed, [("yard", "1.10.0", None), ("other", "2.0.0", Some("99.0.0"))]);
        // One this ReRBR does not play is no update, no news and not picked for the player.
        let blocked = &list[1..];
        assert!(updates(blocked, &[Manifest { version: "1.0.0".into(), ..blocked[0].pack.clone() }]).is_empty());
        assert!(!starter(&Manifest { kind: Kind::Car, ..blocked[0].pack.clone() }));
        let home = std::path::PathBuf::from("none");
        assert!(fresh(&home, blocked).is_empty());
        assert!(parse(&text, KEYS).unwrap_err().contains("has a wrong signature"));
        assert!(parse(&text.replace("1.10.0", "1.11.0"), &[key]).unwrap_err().contains("has a wrong signature"));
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
                let range = range.unwrap_or(format!("0-{}", bytes.len() - 1));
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
            pictures: Vec::new(),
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
        // One that is no pack goes too, or every try would find it again.
        let other = b"not a zip".to_vec();
        let none = Entry { size: 9, sha256: format!("{:x}", Sha256::digest(&other)), ..right.clone() };
        write(&downloads.join(format!("{}.zip", none.sha256)), &other);
        assert!(!run(&none).ok());
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 0);
        // What is left of an archive no longer listed goes at the start; an empty list drops nothing.
        write(&downloads.join("old.part"), &other);
        write(&downloads.join(format!("{}.part", right.sha256)), &other);
        drop_parts(&home, &[]);
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 2);
        drop_parts(&home, std::slice::from_ref(&right));
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 1);
        drop_parts(&home, std::slice::from_ref(&none));
        let wrong = run(&entry("ab".repeat(32)));
        assert!(wrong.line().contains("not the published file"), "{}", wrong.line());
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_updates_are_the_installed_packs_with_a_newer_version() {
        let pack = |id: &str, version: &str| {
            Manifest::parse(&manifest(version, 1).replace("\"yard\"", &format!("\"{id}\""))).unwrap()
        };
        let entry = |pack| Entry { pack, url: String::new(), size: 1, sha256: String::new(), pictures: Vec::new() };
        let list = [("a", "1.1.0"), ("b", "1.0.0"), ("c", "2.0.0"), ("d", "1.10.0")].map(|(id, v)| entry(pack(id, v)));
        let installed = [("a", "1.0.0"), ("b", "1.0.0"), ("d", "1.9.0")].map(|(id, v)| pack(id, v));
        let found: Vec<_> = updates(&list, &installed).into_iter().map(|e| e.pack.id).collect();
        assert_eq!(found, ["a", "d"]);
    }

    /// `ids` as listed stages.
    fn stages(ids: &[&str]) -> Vec<Entry> {
        let pack =
            |id: &&str| Manifest::parse(&manifest("1.0.0", 1).replace("\"yard\"", &format!("\"{id}\""))).unwrap();
        let entry = |pack| Entry { pack, url: String::new(), size: 1, sha256: "ab".repeat(32), pictures: Vec::new() };
        ids.iter().map(pack).map(entry).collect()
    }

    #[test]
    fn the_first_start_picks_every_car_and_one_stage() {
        let mut list = stages(&["other", FIRST_STAGE, "car"]);
        list[2].pack.kind = Kind::Car;
        let picked: Vec<bool> = list.iter().map(|e| starter(&e.pack)).collect();
        assert_eq!(picked, [false, true, true]);
    }

    #[test]
    fn a_pack_published_since_the_last_look_is_new_until_it_is_seen() {
        let home = crate::test_dir("official-new");
        let list = stages(&["a", "b", "c", "d"]);
        assert!(unseen(&home));
        assert_eq!(fresh(&home, &list), ["a", "b", "c", "d"], "all of them to a player who never saw any");
        record(&home, &list, &["c".to_owned(), "d".to_owned()]);
        assert!(!unseen(&home));
        assert_eq!(fresh(&home, &list), ["c", "d"]);
        assert_eq!(fresh(&home, &list), ["c", "d"], "new until it is seen");
        record(&home, &list, &["d".to_owned()]);
        assert_eq!(fresh(&home, &list), ["d"]);
        record(&home, &list, &[]);
        assert!(fresh(&home, &list).is_empty());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_picture_is_kept_once_its_hash_is_right_and_goes_with_its_pack() {
        let home = crate::test_dir("official-picture");
        let bytes = b"a picture".to_vec();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let url = serve(bytes.clone(), bytes.len(), asked.clone());
        let hash = format!("{:x}", Sha256::digest(&bytes));
        // A picture without a right hash is left out, and the pack stays.
        let mut pack = manifest("1.0.0", 1);
        let pictures = format!(r#", "pictures": [{{"url": "{url}", "sha256": "{hash}"}}, {{"url": "x"}}]}}"#);
        pack.replace_range(pack.rfind('}').unwrap().., &pictures);
        let (text, key) = signed(&[(pack, "https://x/a.zip", 5, "ab".repeat(32))]);
        let list = parse(&text, &[key]).unwrap();
        let [listed] = &list[0].pictures[..] else { panic!("{:?}", list[0].pictures) };
        assert_eq!(picture(&home, listed).unwrap(), bytes);
        assert_eq!(picture(&home, listed).unwrap(), bytes);
        assert_eq!(asked.lock().unwrap().len(), 1, "the second time from the copy");
        let wrong = Picture { sha256: "cd".repeat(32), ..listed.clone() };
        assert!(picture(&home, &wrong).unwrap_err().contains("not the published picture"));
        let kept = || fs::read_dir(home.join("official/.downloads")).unwrap().count();
        drop_parts(&home, &list);
        assert_eq!(kept(), 1);
        drop_parts(&home, &stages(&["a"]));
        assert_eq!(kept(), 0);
        fs::remove_dir_all(&home).unwrap();
    }
}

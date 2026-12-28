//! Upscaled textures at load (ours, not the game's): each car texture and [`stage_textures`] texture is upscaled 4x by
//! a Real-ESRGAN ncnn binary with [`MODEL`], halved where 4x would pass [`MAX`] ([`INTERIOR_MAX`] for the in-car
//! view's textures in a 4K frame, [`interior_max`]; [`BACKDROP_MAX`] for the backdrop's), and re-encoded in its block
//! format with a full mip chain. A texture the dials draw on (`Image::Dial`, the cockpit of a car with a gauge pack)
//! has its base upscaled from its art's size: RBRHUD's bases larger than the car's own texture are smooth resizes of
//! it. The results are kept in a cache folder per largest side by the source file's SHA-256, so a texture is upscaled
//! once, whichever car or stage shows it, and again only when its file changes. A cache file is the DDS file in gzip
//! (`.dds.gz`): the block data packs to about 0.41 of its size. The plain `.dds` files of builds before that are
//! packed by the launcher ([`plain_files`], [`pack`]), or by the load that reads one first.
//!
//! The upscaler's folder (the launcher's `<player folder>/Upscaler`, which its "Download upscaler…" fills) holds the
//! binary, its `models` and the `cache`. `RBR_UPSCALER`, else `upscaler/` beside the running program, names another
//! binary, with the model in `models` beside it. The binary's `-s 2` scrambles the tiles of a 4x-only model, so 2048
//! sources run at 4x and are halved. Larger tiles (`-t 1024`) break the output past one tile. The missing textures go
//! through one run of the binary over a folder (each run costs ~0.2 s to start), and each is encoded while the binary
//! makes the next.
//!
//! A stage's textures are upscaled only where that sharpens enough of what the road sees of them, those that show most
//! for their memory first while they fit [`STAGE_BUDGET`] ([`stage_plan`]): the large converted stages (Crequy 2025's
//! 4008 textures, 2.8 GB, would take 9.8 GB all upscaled, and thousands of first upscales) keep the rest.

mod need;

use crate::parallel::in_parallel;
use crate::stage::{Image, Layer, Stage, StageTexture, TextureRef, TextureSet};
use rbr_formats::dds::{self, Format};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

/// The upscaling model, 4x: Real-ESRGAN's general WDN v3 (BSD-3), a compact network. On liveries, signs and the
/// cockpit's grain as good as UltraSharp, crisper on lettering, about 3x faster (2026-10-26).
pub const MODEL: &str = "RealESRGAN_General_WDN_x4_v3";
/// The largest side an upscaled texture gets: as sharp as 8192 on the Fiesta R5's liveries, at a third of the memory.
pub const MAX: u32 = 4096;
/// The largest side the in-car view's textures get when the frame is at least [`INTERIOR_HEIGHT`] high: at 4K a
/// 4096 cockpit is magnified on the dash (the Fiat 131 Grp4's, about 0.8 texels a pixel), 8192 is sharper there
/// (user, 2026-11-01). Up to 350 MB of GPU memory for a cockpit the dials draw on (an `RGBA8` target).
pub const INTERIOR_MAX: u32 = 8192;
/// The largest side the stage's backdrop textures get, at any frame size: the panorama strips some stages stand round
/// the stage (462 Odry's 4096x512, 337 Torre Vecchia's 4096x256) span a whole turn, so a 4K view of them is magnified
/// about 6x (user, 2026-11-01).
pub const BACKDROP_MAX: u32 = 8192;
/// The frame height, after the render scale, from which the in-car view's textures get [`INTERIOR_MAX`]: 4K's 2160
/// and a little under it.
pub const INTERIOR_HEIGHT: u32 = 1800;
/// The smallest largest side upscaled: below it a texture is a light, a flat colour or a fence tile, with nothing to
/// sharpen.
pub const MIN: u32 = 32;
/// The most GPU memory upscaling may add to a stage's textures: past it those that show least for it keep their own
/// ([`stage_plan`]; user, 2026-12-11, until then a stage over 3 GB in all kept all its own); the car and cockpit are
/// upscaled either way. The retail and most BTB stages add under 1 GB all upscaled.
pub const STAGE_BUDGET: u64 = 3 << 30;
/// The share of the screen area a stage texture covers that upscaling must sharpen for it to be upscaled
/// ([`stage_plan`]): an atlas of a road and the hills behind it is, for its road.
pub const SHARPER: f64 = 0.25;
/// The share of all the road sees that upscaling a stage texture must sharpen per megapixel upscaled ([`stage_plan`]): a
/// megapixel takes about 4 s on the first load (RX 9060 XT). Under it lie the many textures of the converted stages that
/// hardly show; the retail stages' plates are over it (2026-12-28).
pub const WORTH: f64 = 0.0005;
/// The player's folder's subfolder the launcher keeps the upscaler in.
pub const DIR: &str = "Upscaler";
/// The upscaler's folder's subfolder with the upscaled textures.
pub const CACHE: &str = "cache";
/// The binary's file name.
pub const BINARY: &str = if cfg!(windows) { "realesrgan-ncnn-vulkan.exe" } else { "realesrgan-ncnn-vulkan" };

/// The upscaler binary and its models folder.
pub struct Upscaler {
    binary: PathBuf,
    models: PathBuf,
}

impl Upscaler {
    /// `RBR_UPSCALER`, else the binary in the folder `dir`, else in `upscaler/` beside the running program: the first
    /// with [`MODEL`] in `models` beside it.
    pub fn find(dir: &Path) -> Option<Upscaler> {
        let beside = || Some(std::env::current_exe().ok()?.parent()?.join("upscaler").join(BINARY));
        let candidates = match std::env::var_os("RBR_UPSCALER") {
            Some(binary) => vec![PathBuf::from(binary)],
            None => [Some(dir.join(BINARY)), beside()].into_iter().flatten().collect(),
        };
        candidates.into_iter().find_map(|binary| {
            let models = binary.parent()?.join("models");
            (binary.is_file() && models.join(format!("{MODEL}.param")).is_file()).then_some(Upscaler { binary, models })
        })
    }

    /// Starts upscaling each PNG in the folder `input` 4x into a PNG of the same name in `output`, naming each saved
    /// file on its standard error (`-v`: `IN -> OUT done`).
    fn spawn(&self, input: &Path, output: &Path) -> Result<Child, String> {
        Command::new(&self.binary)
            .arg("-i")
            .arg(input)
            .arg("-o")
            .arg(output)
            .arg("-m")
            .arg(&self.models)
            .args(["-n", MODEL, "-s", "4", "-f", "png", "-v"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", self.binary.display()))
    }
}

/// The largest side the in-car view's textures get in a frame `height` high (after the render scale).
pub fn interior_max(height: u32) -> u32 {
    if height >= INTERIOR_HEIGHT {
        INTERIOR_MAX
    } else {
        MAX
    }
}

/// Replaces each texture `pick` gives a largest side (at most [`MAX`] or [`INTERIOR_MAX`]) in `textures` (a `.dds`
/// file's or a dial's base, its larger side, or its art's, at most half that side) by its upscaled copy from `cache`
/// (a folder per largest side), upscaling with `upscaler` the ones not there yet; `progress` is told (done, total)
/// before each. A texture that fails keeps its own. Returns how many were replaced.
pub fn apply(
    textures: &mut BTreeMap<TextureRef, StageTexture>,
    pick: impl Fn(TextureRef) -> Option<u32>,
    upscaler: &Upscaler,
    cache: &Path,
    progress: &mut dyn FnMut(usize, usize),
) -> usize {
    let mut planned: Vec<(TextureRef, PathBuf)> = Vec::new();
    let mut missing: BTreeMap<PathBuf, Source> = BTreeMap::new();
    // Each with the larger side it is upscaled from (a dial's base its art's) and the largest side it gets.
    let wanted: Vec<_> = textures
        .iter()
        .filter_map(|(&key, texture)| {
            let max = pick(key)?;
            let (bytes, side) = match texture.image.as_ref()? {
                Image::Dds(bytes) => (bytes, larger_side(bytes)?),
                Image::Dial { base, art, .. } => (base, art.0.max(art.1)),
                _ => return None,
            };
            (is_dds(texture) && scale(side, max).is_some()).then_some((key, bytes.as_slice(), side, max))
        })
        .collect();
    let digests = in_parallel(&wanted, |&(_, bytes, _, _)| Sha256::digest(bytes));
    for ((key, bytes, side, max), digest) in wanted.into_iter().zip(digests) {
        let path = cache.join(format!("{MODEL}-{max}")).join(format!("{digest:x}.dds.gz"));
        if !path.is_file() && !path.with_extension("").is_file() {
            missing.insert(path.clone(), (bytes, side, max));
        }
        planned.push((key, path));
    }
    if !missing.is_empty() {
        tidy(cache);
        let work = cache.join(format!("work-{}", std::process::id()));
        if let Err(e) = make(upscaler, missing.into_iter().collect(), &work, progress) {
            eprintln!("upscale: {e}");
        }
        let _ = std::fs::remove_dir_all(&work);
    }
    let mut replaced = 0;
    let read = in_parallel(&planned, |(_, path)| read_cached(path).filter(|bytes| dds::parse(bytes).is_ok()));
    for ((key, _), bytes) in planned.into_iter().zip(read) {
        let Some(bytes) = bytes else { continue };
        if let Some(texture) = textures.get_mut(&key) {
            match &mut texture.image {
                Some(Image::Dial { base, .. }) => *base = bytes,
                image => *image = Some(Image::Dds(bytes)),
            }
            replaced += 1;
        }
    }
    replaced
}

/// Whether `texture` was asked for as a `.dds` file: the only ones upscaled.
fn is_dds(texture: &StageTexture) -> bool {
    texture.request.to_ascii_lowercase().ends_with(".dds")
}

/// The stage's textures, each with the largest side it gets: the ground's atlases, signs, banners, barriers, vehicles,
/// buildings and plants [`MAX`], and those only the backdrop draws [`BACKDROP_MAX`]. Not the clouds, nor the start
/// board's clock face, which [`crate::start_board`] draws digits into, nor what only multilayer materials draw: a colour
/// map their details sharpen, weights, and the details, which repeat every few metres and may hold heights. Nor the
/// grass's pieces.
pub fn stage_textures(stage: &Stage) -> BTreeMap<TextureRef, u32> {
    let drawn = |sky: bool| -> BTreeSet<TextureRef> {
        let meshes = stage.meshes.iter().filter(|mesh| (mesh.layer == Layer::Sky) == sky);
        let groups = stage.placed.groups.iter().filter(|group| (group.layer == Layer::Sky) == sky);
        let states =
            meshes.flat_map(|mesh| &mesh.draws).map(|draw| &draw.state).chain(groups.map(|group| &group.state));
        states.filter(|state| !state.layered()).flat_map(|state| state.textures.into_iter().flatten()).collect()
    };
    let (sky, rest) = (drawn(true), drawn(false));
    // A BTB stage's normal maps and highlight maps are data, not pictures: kept as they are.
    let surfaces = stage.states().filter_map(|state| state.surface);
    let maps = surfaces.flat_map(|s| [s.normal.map(|n| n.texture), s.highlight.and_then(|h| h.map)]).flatten();
    let layered = stage.states().filter(|state| state.layered()).flat_map(|state| {
        let layers = state.surface.and_then(|s| s.layers);
        let own = layers.into_iter().flat_map(|l| [l.diffuse, l.mask].into_iter().chain(l.details));
        state.textures.into_iter().flatten().chain(own)
    });
    let grass = stage.grass_fx.as_ref().and_then(|fx| fx.texture);
    let kept: BTreeSet<TextureRef> =
        maps.chain(layered).chain(grass).filter(|texture| !sky.contains(texture) && !rest.contains(texture)).collect();
    let start_board = stage.start_board();
    stage
        .textures
        .keys()
        .copied()
        .filter(|&key| key.set == TextureSet::Stage && Some(key) != start_board && !kept.contains(&key))
        .filter(|key| stage.texture_names.get(key).is_none_or(|name| name.file_name != crate::grass::TEXTURE))
        .map(|key| (key, if sky.contains(&key) && !rest.contains(&key) { BACKDROP_MAX } else { MAX }))
        .collect()
}

/// The GPU memory a texture of `width` x `height` in `format` takes with a full mip chain once upscaled to a larger side
/// of at most `max` (BC7 stays as it is).
pub fn upscaled_size(width: u32, height: u32, format: Format, max: u32) -> u64 {
    let side = width.max(height);
    let s = if format == Format::Bc7 { 1 } else { scale(side, max).unwrap_or(1) } as u64;
    let eighths = match format {
        Format::Dxt1 => 4,
        Format::Rgba8 => 32,
        Format::Dxt3 | Format::Dxt5 | Format::Bc7 => 8,
    };
    (width as u64 * s) * (height as u64 * s) * eighths / 8 * 4 / 3
}

/// The stage's textures [`stage_plan`] upscales, and what it left.
#[derive(Debug, Default, PartialEq)]
pub struct StagePlan {
    /// Each texture upscaled with the largest side it gets ([`apply`]'s `pick`).
    pub picks: BTreeMap<TextureRef, u32>,
    /// Textures upscaling would sharpen too little of ([`SHARPER`]) or too little with ([`WORTH`]), kept as they are.
    pub not_worth: usize,
    /// Textures it would sharpen, but past [`STAGE_BUDGET`] once those that show more are upscaled.
    pub over_budget: usize,
    /// The GPU memory upscaling `picks` adds.
    pub added: u64,
}

/// Which of [`stage_textures`] to upscale in a frame `height` high, and how far: those of whose screen area seen from
/// the road ([`need::view`]) it sharpens at least [`SHARPER`], and [`WORTH`] of the whole view for the time it takes; 2x
/// where 4x would sharpen less than [`SHARPER`] further (and fits), else as [`apply`] would. All of them without a
/// driveline, and the backdrop's and those no measured triangle draws. Those go first, then those it sharpens the most
/// with for their size, while what they add fits [`STAGE_BUDGET`].
pub fn stage_plan(stage: &Stage, height: u32) -> StagePlan {
    let view = need::view(stage, height).unwrap_or_default();
    let mut plan = StagePlan::default();
    let mut wanted = Vec::new();
    for (key, max) in stage_textures(stage) {
        let Some(texture) = stage.textures.get(&key).filter(|texture| is_dds(texture)) else { continue };
        let Some(Image::Dds(bytes)) = texture.image.as_ref() else { continue };
        let Ok(dds) = dds::header(bytes) else { continue };
        let side = dds.width.max(dds.height);
        if dds.format == Format::Bc7 || scale(side, max).is_none() {
            continue;
        }
        let seen = view.textures.get(&key).filter(|_| max != BACKDROP_MAX);
        let megapixels = f64::from(dds.width) * f64::from(dds.height) / f64::from(1 << 20);
        let worth = seen.map_or(f64::INFINITY, |seen| seen.sharper() / view.area / megapixels);
        if worth < WORTH || seen.is_some_and(|seen| seen.sharper_share() < SHARPER) {
            plan.not_worth += 1;
            continue;
        }
        let double = seen.is_some_and(|seen| seen.past_double_share() < SHARPER) && side * 4 <= max;
        let max = if double { side * 2 } else { max };
        let more =
            upscaled_size(dds.width, dds.height, dds.format, max) - upscaled_size(dds.width, dds.height, dds.format, 0);
        wanted.push((key, max, worth, more));
    }
    wanted.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.3.cmp(&b.3)));
    for (key, max, _, more) in wanted {
        if plan.added + more > STAGE_BUDGET {
            plan.over_budget += 1;
        } else {
            plan.added += more;
            plan.picks.insert(key, max);
        }
    }
    plan
}

/// What upscaling all of a BTB stage's `Textures.zip` in `folder` would add, from its `.dds` files' headers: the
/// launcher's guess of whether [`stage_plan`] leaves some for the budget (it counts files no material uses, the
/// backdrop's at [`MAX`], and the textures it would not sharpen).
pub fn folder_added(folder: &Path) -> Option<u64> {
    let path = rbr_formats::stage_files::in_dir(folder, "Textures.zip")?;
    let mut zip = rbr_formats::rbz::open(&path).ok()?;
    let mut total = 0;
    for i in 0..zip.len() {
        let Ok(file) = zip.by_index(i) else { continue };
        if !file.name().is_ok_and(|n| n.to_ascii_lowercase().ends_with(".dds")) {
            continue;
        }
        let mut head = Vec::with_capacity(148);
        if file.take(148).read_to_end(&mut head).is_err() {
            continue;
        }
        if let Ok(dds) = dds::header(&head) {
            total += upscaled_size(dds.width, dds.height, dds.format, MAX)
                - upscaled_size(dds.width, dds.height, dds.format, 0);
        }
    }
    Some(total)
}

/// A `.dds` file's larger side, `None` where it does not read or is BC7 (left as it is).
fn larger_side(bytes: &[u8]) -> Option<u32> {
    dds::parse(bytes).ok().filter(|dds| dds.format != Format::Bc7).map(|dds| dds.width.max(dds.height))
}

/// A texture to upscale: its `.dds` file, the larger side it is upscaled from and the largest side it gets.
type Source<'a> = (&'a [u8], u32, u32);

/// The scale a texture of larger side `side` is upscaled by to at most `max`: 4, else 2 where 4 would pass it; none
/// where 2 would or under [`MIN`].
fn scale(side: u32, max: u32) -> Option<u32> {
    [4, 2].into_iter().find(|s| side >= MIN && side * s <= max)
}

/// Upscales each `.dds` file of `missing` into its cache file: their top levels, halved down to the side each is
/// upscaled from, as PNGs into `work`, one run of the binary over them, and each file it saves halved where 4x passes
/// its largest side and encoded while it makes the next. The largest go first, so the last encodes are short.
/// `progress` is told (done, total) before each.
fn make(
    upscaler: &Upscaler,
    mut missing: Vec<(PathBuf, Source)>,
    work: &Path,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    missing.sort_by_key(|&(_, (_, side, max))| std::cmp::Reverse(side * scale(side, max).unwrap_or(1)));
    let (input, output) = (work.join("in"), work.join("out"));
    for dir in [&input, &output] {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let name = |index: usize| format!("{index:04}.png");
    for (index, (path, (bytes, side, _))) in missing.iter().enumerate() {
        let written = dds::parse(bytes).map_err(|e| e.to_string()).and_then(|dds| {
            let level = &dds.levels()[0];
            let (mut width, mut height) = (level.width, level.height);
            let mut rgba = rbr_image::dds_level_rgba(dds.format, level.data, width, height);
            while width.max(height) > *side {
                (width, height, rgba) = rbr_image::half(width, height, &rgba);
            }
            write_png(&input.join(name(index)), width, height, &rgba).map_err(|e| e.to_string())
        });
        if let Err(e) = written {
            eprintln!("upscale: {}: {e}", path.display());
        }
    }
    let total = missing.len();
    progress(0, total);
    let mut child = upscaler.spawn(&input, &output)?;
    let stderr = child.stderr.take().ok_or("no standard error")?;
    let (send, saved) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let file = line.strip_suffix(" done").and_then(|line| line.rsplit(['/', '\\']).next());
            if let Some(index) = file.and_then(|file| file.strip_suffix(".png")?.parse::<usize>().ok()) {
                let _ = send.send(index);
            }
        }
    });
    let mut done = vec![false; total];
    let mut take = |index: usize, done: &mut [bool]| {
        let (path, (bytes, side, max)) = &missing[index];
        if let Err(e) = finish(bytes, *side, *max, &output.join(name(index)), path) {
            eprintln!("upscale: {}: {e}", path.display());
        }
        done[index] = true;
        let count = done.iter().filter(|&&done| done).count();
        if count < total {
            progress(count, total);
        }
    };
    for index in saved.iter().filter(|&index| index < total) {
        take(index, &mut done);
    }
    let _ = reader.join();
    let status = child.wait().map_err(|e| e.to_string())?;
    // A file the binary saved without naming it (another build's messages).
    for index in 0..total {
        if !done[index] && output.join(name(index)).is_file() {
            take(index, &mut done);
        }
    }
    status.success().then_some(()).ok_or_else(|| format!("{} failed: {status}", upscaler.binary.display()))
}

/// Encodes the upscaled PNG `upscaled` of the `.dds` file `bytes`, upscaled from larger side `side`, into `out`, halved
/// where 4x passes `max`. Written whole, then renamed, so a stopped load leaves no part file in its place.
fn finish(bytes: &[u8], side: u32, max: u32, upscaled: &Path, out: &Path) -> Result<(), String> {
    let dds = dds::parse(bytes).map_err(|e| e.to_string())?;
    let (mut width, mut height, mut rgba) = read_png(upscaled).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(upscaled);
    if scale(side, max) == Some(2) {
        (width, height, rgba) = rbr_image::half(width, height, &rgba);
    }
    if let Some(folder) = out.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    write_cached(out, &encode(dds.format, width, height, rgba)).map_err(|e| e.to_string())
}

/// Writes the DDS file `bytes` as the cache file `path`, in gzip. Written whole, then renamed, so a stopped load
/// leaves no part file in its place; the part file is this write's own, since two textures of one load, or two loads,
/// can write the same cache file at once.
fn write_cached(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let part = path.with_extension(format!("part-{}-{write}", std::process::id()));
    let mut gz = flate2::write::GzEncoder::new(File::create(&part)?, flate2::Compression::default());
    gz.write_all(bytes)?;
    gz.finish()?;
    std::fs::rename(&part, path)
}

/// The DDS file of the cache file `path`. A plain `.dds` beside it (the cache up to 2026-11-13) is read in its place
/// and packed into it.
fn read_cached(path: &Path) -> Option<Vec<u8>> {
    let plain = path.with_extension("");
    if let Ok(bytes) = std::fs::read(&plain) {
        if dds::parse(&bytes).is_ok() {
            let _ = pack_bytes(&plain, &bytes);
        }
        return Some(bytes);
    }
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(std::fs::read(path).ok()?.as_slice()).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Writes the plain cache file `plain`'s `bytes` as the cache file beside it and removes it.
fn pack_bytes(plain: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_cached(&plain.with_extension("dds.gz"), bytes)?;
    std::fs::remove_file(plain)
}

/// Packs the plain cache file `plain` into the cache file beside it. One that does not read as a DDS file is only
/// removed, so its texture is made again.
pub fn pack(plain: &Path) -> std::io::Result<()> {
    let bytes = std::fs::read(plain)?;
    match dds::parse(&bytes) {
        Ok(_) => pack_bytes(plain, &bytes),
        Err(_) => std::fs::remove_file(plain),
    }
}

/// The files in `cache`'s folders (one per model and largest side), each with its size.
fn cache_files(cache: &Path) -> impl Iterator<Item = (PathBuf, u64)> {
    let entries = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries(cache)
        .flat_map(move |folder| entries(&folder.path()))
        .filter_map(|file| Some((file.path(), file.metadata().ok().filter(|m| m.is_file())?.len())))
}

/// `cache`'s plain `.dds` files (the cache up to 2026-11-13), each with its size.
pub fn plain_files(cache: &Path) -> Vec<(PathBuf, u64)> {
    cache_files(cache).filter(|(path, _)| path.extension().is_some_and(|e| e == "dds")).collect()
}

/// The size of `cache`'s files in bytes.
pub fn cache_size(cache: &Path) -> u64 {
    cache_files(cache).map(|(_, size)| size).sum()
}

/// Removes what stopped loads and stopped packing left in `cache` over a day ago: `work-*` folders and part files.
pub fn tidy(cache: &Path) {
    let old = |path: &Path| {
        let modified = std::fs::metadata(path).and_then(|m| m.modified());
        modified.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > std::time::Duration::from_secs(24 * 60 * 60)))
    };
    for folder in std::fs::read_dir(cache).into_iter().flatten().flatten() {
        if folder.file_name().to_string_lossy().starts_with("work-") && old(&folder.path()) {
            let _ = std::fs::remove_dir_all(folder.path());
        }
    }
    let part = |path: &Path| path.extension().is_some_and(|e| e.to_string_lossy().starts_with("part"));
    for (path, _) in cache_files(cache).filter(|(path, _)| part(path) && old(path)) {
        let _ = std::fs::remove_file(path);
    }
}

/// The block format a `.dds` file's `format` is encoded in.
fn bc(format: Format) -> texpresso::Format {
    match format {
        Format::Dxt1 => texpresso::Format::Bc1,
        Format::Dxt3 => texpresso::Format::Bc2,
        // Plain RGBA (community stages' and cars') is packed as DXT5, which keeps its alpha. BC7 is never encoded here
        // ([`larger_side`], [`with_block_mips`] leave it as it is); `rbr_image::dds_level_rgba` decodes it with bcdec.
        Format::Dxt5 | Format::Rgba8 | Format::Bc7 => texpresso::Format::Bc3,
    }
}

/// A DDS file in `format` (DXT1, DXT3, else DXT5) with the full mip chain of `rgba`.
pub fn encode(format: Format, mut width: u32, mut height: u32, mut rgba: Vec<u8>) -> Vec<u8> {
    let mut levels = Vec::new();
    loop {
        let mut block = vec![0; bc(format).compressed_size(width as usize, height as usize)];
        let params = texpresso::Params::default();
        bc(format).compress(&rgba, width as usize, height as usize, params, &mut block);
        levels.push((width, height, block));
        if width == 1 && height == 1 {
            break;
        }
        (width, height, rgba) = rbr_image::half(width, height, &rgba);
    }
    let (width, height, _) = levels[0];
    let fourcc = match format {
        Format::Dxt1 => b"DXT1",
        Format::Dxt3 => b"DXT3",
        Format::Dxt5 | Format::Rgba8 | Format::Bc7 => b"DXT5",
    };
    let mut header = [0u32; 32];
    header[0] = u32::from_le_bytes(*b"DDS ");
    header[1] = 124;
    // Caps, height, width, pixel format, mip count and linear size are set.
    header[2] = 0x1 | 0x2 | 0x4 | 0x1000 | 0x2_0000 | 0x8_0000;
    header[3] = height;
    header[4] = width;
    header[5] = levels[0].2.len() as u32;
    header[7] = levels.len() as u32;
    header[19] = 32;
    header[20] = 0x4;
    header[21] = u32::from_le_bytes(*fourcc);
    // Texture, complex, mipmap.
    header[27] = 0x1000 | 0x8 | 0x40_0000;
    let mut file: Vec<u8> = header.iter().flat_map(|word| word.to_le_bytes()).collect();
    for (_, _, block) in &levels {
        file.extend_from_slice(block);
    }
    file
}

/// A block-compressed file with its mip chain completed down to 1x1, each new level the box-filtered one above
/// re-encoded in the file's format (the stored levels stay as they are): `None` when it is plain RGBA or BC7, already has
/// every level or is under 8 texels. Some RSF cars' 4096x4096 liveries have no levels and alias in the distance; the
/// stage textures keep 4 (a 512x512 one stops at 64x64), so far ground shimmers.
pub fn with_block_mips(bytes: &[u8]) -> Option<Vec<u8>> {
    let file = dds::parse(bytes).ok()?;
    let levels = file.levels();
    let last = levels.last()?;
    if matches!(file.format, Format::Rgba8 | Format::Bc7)
        || (last.width == 1 && last.height == 1)
        || file.width.max(file.height) < 8
    {
        return None;
    }
    let stored: usize = levels.iter().map(|l| l.data.len()).sum();
    let (mut width, mut height) = (last.width, last.height);
    let mut rgba = rbr_image::dds_level_rgba(file.format, last.data, width, height);
    // The header, with a DX10 file's 20-byte extension.
    let header = if bytes[84..88] == *b"DX10" { 148 } else { 128 };
    let mut out = bytes[..header + stored].to_vec();
    let mut count = levels.len() as u32;
    while width > 1 || height > 1 {
        (width, height, rgba) = rbr_image::half(width, height, &rgba);
        let format = bc(file.format);
        let mut block = vec![0; format.compressed_size(width as usize, height as usize)];
        let params = texpresso::Params { algorithm: texpresso::Algorithm::RangeFit, ..Default::default() };
        format.compress(&rgba, width as usize, height as usize, params, &mut block);
        out.extend_from_slice(&block);
        count += 1;
    }
    out[28..32].copy_from_slice(&count.to_le_bytes());
    Some(out)
}

/// A block-compressed file whose tail of small levels went dark rebuilt from the level above: each of the last
/// three levels the alpha-weighted box filter of the one above, re-encoded in the file's format over the level's own
/// bytes (their sizes do not change, the header is untouched). `None` when it is plain RGBA or BC7, does not end at
/// 1x1, holds under four levels or its tail matches its levels. Applied in `Stage::load_textures` to the textures
/// the sky layer draws as texture 0. Halenkovice's backdrop (`FARsat.dds`, a transparent black 1x1 under sound 8x8
/// and 4x4 levels) read white through `backdrop_detail`'s division by the last mip.
pub fn repair_mip_tail(bytes: &[u8]) -> Option<Vec<u8>> {
    let file = dds::parse(bytes).ok()?;
    if !matches!(file.format, Format::Dxt1 | Format::Dxt3 | Format::Dxt5) {
        return None;
    }
    let levels = file.levels();
    if levels.len() < 4 {
        return None;
    }
    let last = levels.last()?;
    if last.width != 1 || last.height != 1 {
        return None;
    }
    // The level three above the last (8x8 on a square texture): its plain mean is the trust. A sparse cutout's
    // tail is dark at every level, so it matches and is left alone; only a tail that breaks from its chain fires.
    let trusted = &levels[levels.len() - 4];
    let rgba = rbr_image::dds_level_rgba(file.format, trusted.data, trusted.width, trusted.height);
    let sum: u32 = rgba.chunks_exact(4).map(|t| u32::from(t[0]) + u32::from(t[1]) + u32::from(t[2])).sum();
    let reference = sum as f32 / (rgba.len() as f32 * 3.0 / 4.0) / 255.0;
    let texel = rbr_image::dds_level_rgba(file.format, last.data, 1, 1);
    let luminance = (u32::from(texel[0]) + u32::from(texel[1]) + u32::from(texel[2])) as f32 / (3.0 * 255.0);
    let off = luminance < 0.5 * reference || luminance > 2.0 * reference;
    if !off || (luminance - reference).abs() <= 8.0 / 255.0 {
        return None;
    }
    let start = dds::header(bytes).ok()?.start;
    let mut out = bytes.to_vec();
    let mut at = start + levels[..levels.len() - 3].iter().map(|level| level.data.len()).sum::<usize>();
    let (mut width, mut height, mut rgba) = (trusted.width, trusted.height, rgba);
    for level in &levels[levels.len() - 3..] {
        (width, height, rgba) = half_alpha(width, height, &rgba);
        let format = bc(file.format);
        let mut block = vec![0; format.compressed_size(width as usize, height as usize)];
        let params = texpresso::Params { algorithm: texpresso::Algorithm::RangeFit, ..Default::default() };
        format.compress(&rgba, width as usize, height as usize, params, &mut block);
        if block.len() != level.data.len() {
            return None;
        }
        out[at..at + block.len()].copy_from_slice(&block);
        at += block.len();
    }
    Some(out)
}

/// The 2x2 box filter of `rgba`, the next mip level, weighted by alpha: a clear texel's black does not darken its
/// neighbours. Each colour is the alpha-weighted mean, alpha the plain mean; a block with no alpha keeps zero rgb.
fn half_alpha(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let texel = |x: u32, y: u32| {
        let i = ((y.min(height - 1) * width + x.min(width - 1)) * 4) as usize;
        (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3])
    };
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (pr, pg, pb, pa) = texel(2 * x + dx, 2 * y + dy);
                r += u32::from(pr) * u32::from(pa);
                g += u32::from(pg) * u32::from(pa);
                b += u32::from(pb) * u32::from(pa);
                a += u32::from(pa);
            }
            // A block with no alpha keeps zero rgb.
            let rgb = [r, g, b].map(|c| (c + a / 2).checked_div(a).unwrap_or(0));
            out.extend([rgb[0], rgb[1], rgb[2], (a + 2) / 4].map(|v| v as u8));
        }
    }
    (w, h, out)
}

/// Writes `rgba` as an RGBA8 PNG.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgba)?;
    Ok(())
}

/// A PNG as RGBA8. An image without alpha reads as opaque.
pub fn read_png(path: &Path) -> Result<(u32, u32, Vec<u8>), Box<dyn std::error::Error>> {
    rbr_image::decode_png(&std::fs::read(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey DXT1 file `side` texels square, as `encode` writes it.
    fn file(side: u32) -> Vec<u8> {
        encode(Format::Dxt1, side, side, vec![128; (side * side * 4) as usize])
    }

    #[test]
    fn a_stage_is_measured_as_its_textures_would_be_upscaled() {
        let chain = |bytes: u64| bytes * 4 / 3;
        assert_eq!(upscaled_size(1024, 1024, Format::Dxt1, MAX), chain(4096 * 4096 / 2), "4x");
        assert_eq!(upscaled_size(2048, 1024, Format::Dxt5, MAX), chain(4096 * 2048), "2x");
        assert_eq!(upscaled_size(4096, 512, Format::Dxt5, BACKDROP_MAX), chain(8192 * 1024), "the backdrop's");
        assert_eq!(upscaled_size(4096, 4096, Format::Dxt5, MAX), chain(4096 * 4096), "as it is");
        assert_eq!(upscaled_size(16, 16, Format::Rgba8, MAX), chain(16 * 16 * 4), "under MIN");
        assert_eq!(upscaled_size(1024, 1024, Format::Bc7, MAX), chain(1024 * 1024), "BC7 is left");
        // Its header alone, as the launcher reads it from a zip.
        let header = dds::header(&file(256)[..128]).unwrap();
        assert_eq!((header.width, header.height, header.format), (256, 256, Format::Dxt1));
    }

    /// A stage with one 1 m square per texture, each `side` texels and `distance` metres beside a straight
    /// driveline.
    fn squares(squares: &[(u32, f32)], driveline: bool) -> Stage {
        use crate::stage::{Address, Draw, DrawState, Layer, Lod, Mesh, Selection, Vertex};
        let mut textures = BTreeMap::new();
        let mut meshes = Vec::new();
        for (index, &(side, distance)) in squares.iter().enumerate() {
            let key = TextureRef { set: TextureSet::Stage, index: index as u32 };
            textures
                .insert(key, StageTexture { request: "a.dds".into(), image: Some(Image::Dds(file(side))), glow: None });
            let corner = |x: f32, y: f32| Vertex {
                position: [50.0 + x, 1.0 + y, distance],
                uv0: [x, y],
                ..bytemuck::Zeroable::zeroed()
            };
            let state = DrawState {
                textures: [Some(key), None],
                address: [Address::Wrap; 2],
                second_texture: false,
                alpha_ref: None,
                mip_bias: false,
                ground: false,
                grass: None,
                cull_back: false,
                blend: false,
                depth_test: true,
                depth_write: true,
                shade: None,
                specular: None,
                surface: None,
            };
            meshes.push(Mesh {
                layer: Layer::Solid,
                bounds: None,
                cell: None,
                vertices: vec![corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)],
                indices: vec![0, 1, 2, 0, 2, 3],
                draws: vec![Draw { indices: 0..6, state, lod: Lod::Always }],
                sun_cascades: true,
            });
        }
        Stage {
            name: String::new(),
            selection: Selection::default(),
            meshes,
            placed: Default::default(),
            interactive: Vec::new(),
            texture_names: BTreeMap::new(),
            textures,
            backlight: None,
            start_digits: None,
            snow_ground: false,
            relief_grains: Default::default(),
            grass_fx: None,
            collision: None,
            start: None,
            atmosphere: Default::default(),
            driveline: if driveline { vec![glam::Vec3::ZERO, glam::Vec3::X * 100.0] } else { Vec::new() },
            roads: None,
            people: Vec::new(),
            water: None,
            report: Default::default(),
        }
    }

    #[test]
    fn a_stage_upscales_what_that_sharpens_from_the_road() {
        // A 64 texture a metre wide beside the road, a 1024 one 200 m off it.
        let stage = squares(&[(64, 3.0), (1024, 200.0)], true);
        let key = |index| TextureRef { set: TextureSet::Stage, index };
        let plan = stage_plan(&stage, 720);
        assert_eq!(plan.picks, [(key(0), MAX)].into());
        assert_eq!((plan.not_worth, plan.over_budget), (1, 0));
        assert_eq!(plan.added, upscaled_size(64, 64, Format::Dxt1, MAX) - upscaled_size(64, 64, Format::Dxt1, 0));
        // Without a driveline, all of them.
        let plan = stage_plan(&squares(&[(64, 3.0), (1024, 200.0)], false), 720);
        assert_eq!(plan.picks, [(key(0), MAX), (key(1), MAX)].into());
        // A 32 one beside the road stays a blur, in any frame.
        for height in [720, 2160] {
            assert_eq!(stage_plan(&squares(&[(32, 3.0)], true), height).picks, BTreeMap::new());
        }
        // Only a `.dds` file is upscaled, so another takes none of the budget.
        let mut stage = squares(&[(64, 3.0)], true);
        stage.textures.get_mut(&key(0)).unwrap().request = "a.png".into();
        assert_eq!(stage_plan(&stage, 720), StagePlan::default());
    }

    #[test]
    fn a_stage_upscales_what_shows_enough_for_its_size() {
        let key = |index| TextureRef { set: TextureSet::Stage, index };
        let mut stage = squares(&[(64, 3.0), (1024, 3.0)], true);
        assert_eq!(stage_plan(&stage, 2160).picks.len(), 2);
        // Beside a surface 600 m wide the megapixel for one square metre is not worth it.
        for vertex in &mut stage.meshes[0].vertices {
            let [x, y] = vertex.uv0;
            vertex.position = [50.0 + x * 600.0, 1.0 + y * 600.0, 3.0];
            vertex.uv0 = [x * 100.0, y * 100.0];
        }
        let plan = stage_plan(&stage, 2160);
        assert_eq!((plan.picks.into_keys().collect(), plan.not_worth), (vec![key(0)], 1));
    }

    #[test]
    fn a_multilayer_materials_textures_are_kept() {
        use crate::stage::{Layers, Light, Surface};
        let key = |index| TextureRef { set: TextureSet::Stage, index };
        let mut stage = squares(&[(64, 3.0), (64, 3.0), (64, 3.0)], true);
        let layers = Layers {
            diffuse: key(0),
            mask: key(2),
            details: [key(1); 4],
            world: false,
            uv: true,
            blend: None,
            height: None,
            magic: 1.0,
            scale: [[1.0; 2]; 4],
            offset: [[0.0; 2]; 4],
        };
        let surface = Surface { normal: None, highlight: None, sheen: None, light: Light::NONE, layers: Some(layers) };
        stage.meshes[0].draws[0].state.surface = Some(surface);
        // The second and third are drawn on their own too.
        assert_eq!(stage_textures(&stage), [(key(1), MAX), (key(2), MAX)].into());
        stage.meshes.truncate(1);
        assert_eq!(stage_textures(&stage), BTreeMap::new());
    }

    #[test]
    fn scale_fits_max() {
        assert_eq!(larger_side(&file(1024)), Some(1024));
        assert_eq!(scale(1024, MAX), Some(4));
        assert_eq!(scale(2048, MAX), Some(2));
        assert_eq!(scale(4096, MAX), None);
        assert_eq!(scale(16, MAX), None);
        assert_eq!(scale(2048, INTERIOR_MAX), Some(4));
        assert_eq!(scale(4096, INTERIOR_MAX), Some(2));
        assert_eq!((interior_max(1080), interior_max(2160)), (MAX, INTERIOR_MAX));
    }

    #[test]
    fn a_one_level_block_file_gains_its_chain() {
        let full = file(16);
        let top = dds::parse(&full).unwrap().levels()[0].data.to_vec();
        let mut one = full[..128].to_vec();
        one[28..32].copy_from_slice(&1u32.to_le_bytes());
        one.extend_from_slice(&top);
        let bytes = with_block_mips(&one).unwrap();
        let dds = dds::parse(&bytes).unwrap();
        assert_eq!((dds.width, dds.mip_count, dds.levels()[0].data), (16, 5, top.as_slice()));
        // Already mipped: left as it is.
        assert_eq!(with_block_mips(&bytes), None);
    }

    #[test]
    fn a_dx10_block_file_keeps_its_header() {
        let full = file(16);
        let top = dds::parse(&full).unwrap().levels()[0].data.to_vec();
        let mut one = full[..128].to_vec();
        one[28..32].copy_from_slice(&1u32.to_le_bytes());
        one[84..88].copy_from_slice(b"DX10");
        one.extend_from_slice(&72u32.to_le_bytes()); // DXGI_FORMAT_BC1_UNORM_SRGB
        one.extend_from_slice(&[0; 16]);
        one.extend_from_slice(&top);
        let bytes = with_block_mips(&one).unwrap();
        let dds = dds::parse(&bytes).unwrap();
        assert_eq!((dds.format, dds.mip_count, dds.levels()[0].data), (Format::Dxt1, 5, top.as_slice()));
        // BC7 is left as it is.
        one[128..132].copy_from_slice(&98u32.to_le_bytes());
        one.extend_from_slice(&top);
        assert_eq!(with_block_mips(&one), None);
    }

    #[test]
    fn a_short_chain_is_completed_below_its_stored_levels() {
        let full = file(64);
        let stored = dds::parse(&full).unwrap().levels()[..4].iter().map(|l| l.data.to_vec()).collect::<Vec<_>>();
        let mut four = full[..128].to_vec();
        four[28..32].copy_from_slice(&4u32.to_le_bytes());
        stored.iter().for_each(|level| four.extend_from_slice(level));
        let bytes = with_block_mips(&four).unwrap();
        let dds = dds::parse(&bytes).unwrap();
        let levels = dds.levels();
        assert_eq!((dds.mip_count, levels.last().map(|l| (l.width, l.height))), (7, Some((1, 1))));
        assert!(levels[..4].iter().zip(&stored).all(|(level, old)| level.data == old.as_slice()));
    }

    #[test]
    fn a_cache_file_reads_back_and_a_plain_one_is_packed() {
        let cache = std::env::temp_dir().join(format!("rerbr-upscale-cache-{}", std::process::id()));
        let dir = cache.join("model-4096");
        std::fs::create_dir_all(&dir).unwrap();
        let (path, bytes) = (dir.join("a.dds.gz"), file(64));
        write_cached(&path, &bytes).unwrap();
        assert_eq!(read_cached(&path), Some(bytes.clone()));
        assert!(std::fs::metadata(&path).unwrap().len() < bytes.len() as u64);
        // A plain file is packed by the load that reads it.
        let (plain, packed) = (dir.join("b.dds"), dir.join("b.dds.gz"));
        std::fs::write(&plain, &bytes).unwrap();
        assert_eq!(read_cached(&packed), Some(bytes.clone()));
        assert!(!plain.exists());
        assert_eq!(read_cached(&packed), Some(bytes.clone()));
        // Or by `pack`, which removes one that is no DDS file.
        let (plain, broken) = (dir.join("c.dds"), dir.join("d.dds"));
        std::fs::write(&plain, &bytes).unwrap();
        std::fs::write(&broken, b"no texture").unwrap();
        let mut found = plain_files(&cache);
        found.sort();
        assert_eq!(found, [(plain.clone(), bytes.len() as u64), (broken.clone(), 10)]);
        plain_files(&cache).iter().for_each(|(path, _)| pack(path).unwrap());
        assert_eq!(read_cached(&dir.join("c.dds.gz")), Some(bytes));
        assert!(plain_files(&cache).is_empty() && !dir.join("d.dds.gz").exists());
        let packed = std::fs::metadata(&path).unwrap().len();
        assert_eq!(cache_size(&cache), 3 * packed);
        std::fs::remove_dir_all(&cache).unwrap();
    }

    /// Half opaque mid-grey, half transparent: its alpha-weighted mean is the grey.
    fn half_grey() -> Vec<u8> {
        (0..16 * 16).flat_map(|i| if i % 16 < 8 { [128, 128, 128, 255] } else { [0, 0, 0, 0] }).collect()
    }

    /// The byte ranges of the last three levels of `file` in it.
    fn tail_ranges(file: &[u8]) -> Vec<(usize, usize)> {
        let dds = dds::parse(file).unwrap();
        let levels = dds.levels();
        let mut at =
            dds::header(file).unwrap().start + levels[..levels.len() - 3].iter().map(|l| l.data.len()).sum::<usize>();
        levels[levels.len() - 3..]
            .iter()
            .map(|level| {
                let range = (at, at + level.data.len());
                at = range.1;
                range
            })
            .collect()
    }

    #[test]
    fn a_defective_mip_tail_is_rebuilt_from_the_level_above() {
        let file = encode(Format::Dxt5, 16, 16, half_grey());
        // The last three levels overwritten with transparent black, as Halenkovice's `FARsat.dds` holds them.
        let mut bad = file.clone();
        for (start, end) in tail_ranges(&file) {
            bad[start..end].fill(0);
        }
        let fixed = repair_mip_tail(&bad).expect("the defective tail is repaired");
        assert_eq!((fixed.len(), fixed[..128].to_vec()), (bad.len(), bad[..128].to_vec()), "header untouched");
        let levels = dds::parse(&fixed).unwrap().levels();
        assert_eq!(levels.len(), 5);
        let texel = rbr_image::dds_level_rgba(Format::Dxt5, levels.last().unwrap().data, 1, 1);
        assert!(texel.iter().all(|&v| (v as i16 - 128).abs() <= 16), "the 1x1 is the grey again: {texel:?}");
    }

    #[test]
    fn a_sound_mip_tail_is_left_as_it_is() {
        assert_eq!(repair_mip_tail(&encode(Format::Dxt5, 16, 16, half_grey())), None);
        assert_eq!(repair_mip_tail(&file(64)), None);
    }

    #[test]
    fn a_sound_sparse_cutout_is_left_as_it_is() {
        // A tenth opaque white, the rest transparent black: dark at every level, consistently.
        let rgba: Vec<u8> =
            (0..16 * 16).flat_map(|i| if i % 10 == 0 { [255, 255, 255, 255] } else { [0, 0, 0, 0] }).collect();
        assert_eq!(repair_mip_tail(&encode(Format::Dxt5, 16, 16, rgba)), None);
    }

    #[test]
    fn encode_reads_back_with_mips() {
        let bytes = file(16);
        let dds = dds::parse(&bytes).unwrap();
        assert_eq!((dds.width, dds.height, dds.format), (16, 16, Format::Dxt1));
        assert_eq!(dds.levels().len(), 5);
    }
}

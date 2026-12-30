//! Command dispatch of the `rerbr-acr-stages` executable.
use crate::content::Content;
use rbr_btb_writer::control::Control;
use std::path::PathBuf;

const HELP: &str = "rerbr-acr-stages: convert stages of a locally installed Assetto Corsa Rally to BTB stages for ReRBR

Usage:
  rerbr-acr-stages list [--install INSTALL] [--mods DIR]
  rerbr-acr-stages import STAGE [--install INSTALL] [--mods DIR] [--name NAME] [--out DIR] [--replace]
         [--draw-corridor M] [--collision-corridor M] [--lod M] [--no-preview]

The stage's preview picture is the one its mod brings for the game's menu. Without one, import renders it afterwards with
the `viewer` beside this program (and the install's Maps folder, $RBR_DATA/Maps): a failure there is reported and does not
fail the import.

INSTALL is the game folder; without it, the Steam libraries are searched. DIR is a folder with stage mods besides the ones
installed in the game. The game's and the mods' files are read in place.

Developer: ls TEXT, dump PACKAGE [CLASS], material PACKAGE.";

pub fn main_entry(args: impl IntoIterator<Item = String>) {
    if let Err(error) = run(args) {
        eprintln!("rerbr-acr-stages: {error}");
        std::process::exit(1);
    }
}

pub fn run(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut args = args.into_iter().peekable();
    match args.next().as_deref() {
        None | Some("help" | "-h" | "--help") => {
            println!("{HELP}");
            Ok(())
        }
        Some("list") => {
            let (content, _) = options(args)?;
            for v in crate::listing::variants(&content)? {
                println!("{}\t{}, {} ({:.1} km)", v.id, v.title, v.location, v.length());
            }
            Ok(())
        }
        Some("import") => {
            let id = args.next().filter(|a| !a.starts_with("--")).ok_or("import needs a stage of `list`")?;
            let (plain, args): (Vec<String>, Vec<String>) = args.partition(|a| a == "--no-preview");
            let (content, options) = options(args.into_iter())?;
            let report = crate::import::import(&content, &id, &options)?;
            println!("{}", report.folder.display());
            println!("{report:?}");
            if plain.is_empty() && !report.folder.join(rbr_btb_writer::preview::FILE).is_file() {
                let reverse = crate::import::is_reverse(&report.folder);
                if let Err(e) = rbr_btb_writer::preview::render_here(&report.folder, reverse, None, None) {
                    eprintln!("rerbr-acr-stages: no preview picture ({e}); the launcher shows the driveline");
                }
            }
            Ok(())
        }
        Some(other) => {
            let mut own = Vec::new();
            while let Some(arg) = args.next_if(|a| !a.starts_with("--")) {
                own.push(arg);
            }
            crate::dev::run(other, &own, || Ok(options(args)?.0))
        }
    }
}

fn options(mut args: impl Iterator<Item = String>) -> Result<(Content, crate::import::Options), String> {
    let log = |m: &str| eprintln!("rerbr-acr-stages: {m}");
    let mut options = crate::import::Options::new(Control::new(log, Default::default()));
    let (mut install, mut mods) = (None, Vec::new());
    while let Some(flag) = args.next() {
        if flag == "--replace" {
            options.replace = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let metres = || value.parse::<f64>().map_err(|e| format!("{flag}: {e}"));
        match flag.as_str() {
            "--install" => install = Some(PathBuf::from(value)),
            "--mods" => mods.push(value.into()),
            "--name" => options.name = Some(value),
            "--out" => options.out = Some(value.into()),
            "--draw-corridor" => options.draw_corridor = metres()?,
            "--collision-corridor" => options.collision_corridor = metres()?,
            "--lod" => options.lod = metres()?,
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    let install = install
        .or_else(crate::content::find)
        .ok_or("no Assetto Corsa Rally install found in the Steam libraries; pass its folder with --install")?;
    Ok((Content::open(&install, &mods)?, options))
}

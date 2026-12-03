# reRBR (work in progress)

![The cockpit of an Audi quattro A2 Group B sliding through the rocks of El Condor past the crowd, the dials lit by the low sun](docs/clips/condor-sideways-cockpit.webp)

Reimplementation of Richard Burns Rally 1.02 with NGP 7 physics. Not a mod, not a repackage, an actual rewrite from scratch. Everything you know and love, enhanced. It starts on its own and plays the stages and cars you give it: a RallySimFans or other RBR install, the game's disc image, or stages and cars you add one by one.

## Why

- **Native on Linux, macOS and Windows.** No Wine, no Proton.
- **NGP 7 physics.** NGP 7.4.778 from your install, or downloaded by the launcher when you have none.
- **No install needed.** Your stages and cars come from a list of sources. An RBR or RallySimFans folder is read
  in place and never written. The game's disc image is imported once. With neither, you drive what you add.
- **The original game around it.** Weather, damage, the service park, the championship and the stage records work
  as in RBR 1.02, checked against recordings of the original.
- **The community's cars and stages.** Any original file format stage and NGP car works out of the box, and community BTB stages work experimentally.
- **Assetto Corsa tracks become stages.** Drop a track folder, `.zip`, `.7z` or `.rar` on Import and ReRBR imports each
  layout as a stage, with the road, scenery, trees, surfaces, pacenotes and timing from the AC files. Gravel and tarmac
  rallies from the AC community work, so the library of stages is far bigger than RBR's own
  ([how it works](docs/assetto-tracks.md)).
- **DiRT Rally stages too.** Own DiRT Rally (2015)? Import converts its rally stages and Pikes Peak from your install,
  with their scenery, surfaces and the co-driver's pace notes.
- **A modern look.** A physically based sky and sun, HDR, sun shadows, rain and dust, a lit
  cockpit, windscreen glass and working mirrors.

## Gallery

| | |
|---|---|
| ![An Audi quattro A2 Group B on a wet Pengonpohja in the low evening sun, light through the pines and a puddle by the road, seen from a wide fly-by camera](docs/shots/golden-pengonpohja-quattro-flyby.jpg) | ![The cockpit of an Audi quattro A2 Group B passing a sunlit red barn on Pirttikulma in the afternoon, the road ahead through the windscreen](docs/shots/day-pirttikulma-quattro-cockpit.jpg) |
| Audi quattro A2 Group B (model by Shenshee), Pengonpohja (stage by Justup & BTBfin) | Audi quattro A2 Group B (model by Shenshee), Pirttikulma (stage by Justup & BTBfin) |
| ![A Toyota Celica ST185 Group A climbing the hairpins below the chalet on Joux Verte, spruces, spectators and the mountains behind](docs/shots/day-joux-verte-celica-chase.jpg) | ![A Toyota GR Yaris Rally2 in fog on Comb I](docs/shots/fog-621-yaris-chase.jpg) |
| Toyota Celica 2000GT-FOUR RC (ST185) Group A (model by gonzo_kool & kazuma_NARU), Joux Verte SS7 reversed (Assetto Corsa track by JCRR) | Toyota GR Yaris Rally2 (model by Ha3aP), Comb I (stage by Edd Hartley) |
| ![A Ford Escort Mk II RS Group 4 on a snowy Peklo Snow](docs/shots/snow-peklo-escort-flyby.jpg) | ![A Ford Fiesta Rally2 at night on Gabiria Legazpi, the headlights lighting the road and the spectators](docs/shots/night-gabiria-fiesta-chase.jpg) |
| Ford Escort Mk II RS Group 4 (model by Ha3aP, fixed by WorkerBee), Peklo Snow (stage by Miro Kurek) | Ford Fiesta Rally2 (model by G. Rodriguez & D. Antonelli), Gabiria Legazpi (stage by Jan Kaderabek & Lorenzo Clerici) |
| ![A Toyota GR Yaris Rally2 throwing up golden backlit dust in the morning sun on Comb I](docs/shots/golden-621-yaris-flyby.jpg) | ![A Toyota GR Yaris Rally2 splashing through the puddles of a Falstone II road in heavy rain under an overcast dawn sky, seen from a wide fly-by camera](docs/shots/rain-falstone-yaris-flyby.jpg) |
| Toyota GR Yaris Rally2 (model by Ha3aP), Comb I (stage by Edd Hartley) | Toyota GR Yaris Rally2 (model by Ha3aP), Falstone II, Great Britain |
| ![The cockpit of a Fiat 131 Abarth Group 4 at night in the rain on Luceram Col Saint Roch, its dials lit red](docs/shots/night-luceram-131-cockpit.jpg) | ![A Renault Clio Rally3 in the low evening sun on Komarov Snow](docs/shots/golden-komarov-clio-chase.jpg) |
| Fiat 131 Abarth Group 4 (model by DMRally74), Luceram Col Saint Roch (stage by Casgra11) | Renault Clio Rally3 (model by DMRally74), Komarov Snow (stage by Miro Kurek, Myra43 & Napa RBR Cup) |
| ![The cockpit of a Ford Fiesta Rally2 on Luceram Col Saint Roch in the morning sun, the road ahead seen through the windscreen](docs/shots/day-luceram-fiesta-cockpit.jpg) | ![A Ford Escort Mk II RS Group 4 on a village lane in the morning mist on Semetin 2009](docs/shots/fog-semetin-escort-chase.jpg) |
| Ford Fiesta Rally2 (model by G. Rodriguez & D. Antonelli), Luceram Col Saint Roch (stage by Casgra11) | Ford Escort Mk II RS Group 4 (model by Ha3aP, fixed by WorkerBee), Semetin 2009 (stage by Vasek Sourek) |
| ![An Alpine A110 Rally RGT on Akina Uphill at dusk, guardrails, road signs and the forest behind](docs/shots/golden-akina-alpine-chase.jpg) | ![A BMW M3 E30 Group A in the evening sun on the Nordschleife, pines and grandstands behind](docs/shots/golden-nordschleife-m3-flyby.jpg) |
| Alpine A110 Rally RGT (model by DMRally74), Akina Uphill (Assetto Corsa track by Project Kaido) | BMW M3 E30 Group A (model by Atiwrc), Nordschleife (Assetto Corsa track) |
| ![An Alpine A110 Rally RGT on a Sa Calobra hairpin in the low evening sun, long shadows over the rocks and the mountains hazy behind](docs/shots/golden-sa-calobra-alpine-flyby.jpg) | ![A Toyota GR Yaris Rally2 on Crequy in the morning fog, low sun through the trees](docs/shots/fog-crequy-yaris-chase.jpg) |
| Alpine A110 Rally RGT (model by DMRally74), Sa Calobra (Assetto Corsa track by SuperStage) | Toyota GR Yaris Rally2 (model by Ha3aP), Crequy (Assetto Corsa track by JCRR) |
| ![A Lancia Delta HF 4WD Group A in the golden evening light on Col de Turini 2, seen from a fly-by camera](docs/shots/golden-dr-turini2-delta-flyby.jpg) | ![A Ford Escort Mk II RS Group 4 on Hafren 2 in the golden light, seen from a fly-by camera](docs/shots/golden-dr-hafren2-escort-flyby.jpg) |
| Lancia Delta HF 4WD Group A, Col de Turini 2 (DiRT Rally stage) | Ford Escort Mk II RS Group 4, Hafren 2 (DiRT Rally stage) |
| ![A Toyota GR Yaris Rally2 on a ledge of Ghymno 2 in the golden light](docs/shots/golden-dr-ghymno2-epic-ledge.jpg) | ![A Hyundai i20 Coupe WRC 2020 at a hairpin on Col de Turini 1 in the golden light](docs/shots/golden-dr-turini-epic-hairpin.jpg) |
| Toyota GR Yaris Rally2, Ghymno 2 (DiRT Rally stage) | Hyundai i20 Coupe WRC 2020, Col de Turini 1 (DiRT Rally stage) |

The whole set of 47: [docs/shots](docs/shots/README.md).

## Status

Works today: every retail stage, the community stages (BTB stages experimentally, and Assetto Corsa tracks and DiRT Rally stages imported with ReRBR, [docs/assetto-tracks.md](docs/assetto-tracks.md)), the quick race and the championship, the rally school, NGP physics with the
community cars, the HUD and pace notes, a built-in co-driver and the community's co-driver packs, sound, wheels and force feedback, gamepads and the keyboard. Drives are saved as
ReRBR replays (`.rrp`), with playback and video export from the Replays tab.

The physics is NGP 7.4.778's; the gameplay (weather draws, race flow, damage, service, season, records) is the game's.
Settings > Physics also offers ReRBR experimental physics, opt-in and built on NGP 7: a realistic engine model in
place of NGP's torque formula, with aero drag, downforce and four-wheel-drive drivetrain loss fitted to World Rally
Car telemetry ([docs/experimental-physics.md](docs/experimental-physics.md)).
Ours, not in 1.02: the launcher in place of the game's menus, the season's car (the game drives your team's), the HUD
and end screens, the force-feedback graph of your steering load per car (pause menu), the wiper switch, the look-back key, the "Best" ghost, night, working mirrors, the crowd, marshals and rescue helicopter on every stage (imported ones too), and the renderer
additions on the Graphics & sound page, set by a quality preset or one by one. The stage always draws at the game's highest quality.
Ultrawide, curved and triple screens get the field of view of your seat ([docs/screens.md](docs/screens.md)).

### Known limitations

- **Assetto Corsa tracks** are imported as RBR stages, so they don't look or drive exactly as they do in Assetto
  Corsa ([how it works](docs/assetto-tracks.md)):
  - *Grip.* Each AC surface becomes the nearest of RBR's surface classes, so grip and bumps come close to AC's but
    don't match them.
  - *Looks.* Colour textures are kept. Normal and specular maps, Custom Shaders Patch effects (except its trees),
    track scripts and animated scenery are left out.
  - *Route.* The stage follows the track's AI line, `ai/fast_lane.ai`. A layout without one can't be imported, and
    Import lists it with the reason.
  - *Tyres.* One tyre model covers the whole stage: gravel if more than half the route is gravel or dirt, otherwise
    tarmac. On a mixed stage, the shorter part is driven on the wrong tyres.
  - *Pacenotes.* AC tracks have none, so ReRBR generates them from the route. Drive the stage once to check them.
  - The Import is experimental, so the occasional stage will need fixing by hand.
- **DiRT Rally stages** are converted the same way, so the same caveats about grip apply. Choose DiRT Rally's own folder on
  Import; nothing is searched for. Only the Linux (Feral) release has been tested so far, and the rallycross venues
  aren't offered yet.
- **RSF-encrypted stages** are not decrypted; they stay in the list, marked unavailable.

## Install

ReRBR is in alpha: expect bugs, and please [report them](https://github.com/JodusNodus/rerbr/issues/new/choose).
Development happens mostly on macOS and Linux, so Windows may have more bugs for now.

1. **Download** your system's file from the newest [release](https://github.com/JodusNodus/rerbr/releases).
   Nothing else needs installing, and none of it is signed:
   - **Windows** 10 or later, x86_64: extract the `.zip` and start `rerbr.exe`. At "Windows protected your PC",
     press **More info**, then **Run anyway**.
   - **macOS** 11 or later, Apple silicon: drag ReRBR from the `.dmg` to Applications. The first time macOS blocks
     it: press **Done**, then **Open Anyway** in System Settings → Privacy & Security.
   - **Linux** x86_64: `chmod +x` the `.AppImage` and start it. It needs FUSE 2 or 3; without it, add
     `--appimage-extract-and-run`.
2. **Start it** and add your sources ([below](#your-sources)). The launcher takes it from there.

### Your sources

ReRBR's stages and cars come from your sources (Settings › General › Sources), first to last. Where two have the
same stage or car, the first one's is used:
- **A RallySimFans or other RBR install.** This is the easiest: it has the game, NGP, and the community's cars and
  stages. It is read in place and never written.
- **The DVD image, and no Windows at all:** the retail stages, cars and rally school come from the game's disc
  image, such as the one [on the Internet Archive](https://archive.org/details/richard-burns-rally-149731fe). Drop
  the `.iso` on Import or choose it with **Import disc image…**; the launcher copies what it uses from it once
  ([docs/import-disc.md](docs/import-disc.md)). ReRBR never downloads it for you and bundles nothing from it.
- **Nothing:** the cars and stages you add (and NGP, downloaded for you), without the rally school.

## Contributing

Found a bug? [Open an issue](https://github.com/JodusNodus/rerbr/issues/new?template=bug_report.yml). When a drive
stops with an error, the launcher offers to open one filled in with the end of its log (in `logs/`).

Start with [docs/development.md](docs/development.md): set up, running it, the code map, the rules and the checks.
The open work is in [notes/status.md](notes/status.md).

The physics and the gameplay must match the original game bit for bit. We record drives in the original running NGP,
and the tests replay them against the Rust code. The recordings are published (`scripts/fetch-test-data.sh`), and CI
runs every pull request against them. The renderer, sound, HUD and launcher are new; they read the physics and never
change it.

## Credits

ReRBR stands on the work of many people. Thank you.

**Richard Burns Rally.** Made by Warthog Games and published by SCi Games in 2004. In memory of Richard Burns
(1971-2005).

**NGP.** WorkerBee, for NGP (Next Generation Physics), the physics ReRBR drives with.
[gvrc.de](https://gvrc.de/NGP.html) hosts NGP and the NGP car packs.

**RallySimFans.** The team that keeps RBR alive, and every car and stage author whose work players drive. The
captions above credit the car models and the community stages shown.

**Plugins and projects we learned from.**
- RBRHUD by Towerbrah: the cockpit dials are drawn from its gauge data.
- RBRControls (Steven Lee, mika-n, Towerbrah, Detegr, RSWats): an initial reference for the advanced H-shifter.
- [NGPCarMenu](https://github.com/mika-n/NGPCarMenu) by MIKA-N: its notes on the game's memory. Copyright (c) 2020
  by MIKA-N. All rights reserved. The full notice, which its licence asks us to keep, is in
  [`notes/references/ngpcarmenu/LicenseText.txt`](notes/references/ngpcarmenu/LicenseText.txt). NGPCarMenu in turn credits
  [Suxin](https://suxin.space/notes/rbr-play-replay/),
  [TheIronWolf](https://gitlab.com/TheIronWolfModding/rbrcrewchief) and the forum posts of WorkerBee, Kegetys,
  black f./jharron, Racer_S and Mandosukai.
- [RBRHshift](https://github.com/Menkaura81/RBRHshift3.5) (Racer_S, mod by Menkaura81).
- The [RBR track exporter for Blender](https://github.com/RichardBurnsRally/blender-track-exporter): the stage file
  formats and shader names.
- [rbr-setup-extractor](https://github.com/wbsth/rbr-setup-extractor) by wbsth.
- [openRBRVR](https://github.com/Detegr/openRBRVR) by Detegr.
- Water sounds: recordings by [EverydaySounds](https://freesound.org/people/EverydaySounds/sounds/268625/) and
  [Breviceps](https://freesound.org/people/Breviceps/sounds/462862/) on Freesound (CC0;
  [`crates/rbr-sound/sounds/CREDITS.md`](crates/rbr-sound/sounds/CREDITS.md)).
- Windscreen sounds: recordings by [domenicodr](https://freesound.org/people/domenicodr/sounds/607129/),
  [leocb](https://freesound.org/people/leocb/sounds/849916/), [Cinetony](https://freesound.org/people/Cinetony/sounds/672703/)
  and [Mirandat7](https://freesound.org/people/Mirandat7/sounds/614993/) (CC0), and
  [tosha73](https://freesound.org/people/tosha73/sounds/547356/) (CC BY 4.0) on Freesound
  ([`crates/rbr-sound/sounds/CREDITS.md`](crates/rbr-sound/sounds/CREDITS.md)).
- Verge sounds: recordings by [Nox_Sound](https://freesound.org/people/Nox_Sound/sounds/559082/),
  [kyles](https://freesound.org/people/kyles/sounds/637547/) and worthahep88
  ([1](https://freesound.org/people/worthahep88/sounds/319208/), [2](https://freesound.org/people/worthahep88/sounds/319215/))
  on Freesound (CC0; [`crates/rbr-sound/sounds/CREDITS.md`](crates/rbr-sound/sounds/CREDITS.md)).
- Built-in co-driver (the default for everyone unless a pack is chosen): the voice bm_daniel of
  [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) by hexgrad (Apache-2.0), rendered offline by
  `scripts/codriver-tts/build_pack.py` ([`crates/rbr-sound/sounds/CREDITS.md`](crates/rbr-sound/sounds/CREDITS.md)),
  installed like a downloaded pack on first run.
- Disc-less world and effects sounds: wind, birds, siren, helicopter, fire, ignition and scream recordings by
  [craigsmith](https://freesound.org/people/craigsmith/sounds/438886/),
  [robbertbecker](https://freesound.org/people/robbertbecker/sounds/850223/),
  [Kimskell](https://freesound.org/people/Kimskell/sounds/628949/), [kyles](https://freesound.org/people/kyles/sounds/451766/),
  [El_Has](https://freesound.org/people/El_Has/sounds/723542/), [qubodup](https://freesound.org/people/qubodup/sounds/854493/),
  [florianreichelt](https://freesound.org/people/florianreichelt/sounds/563764/),
  [bowlingballout](https://freesound.org/people/bowlingballout/sounds/579213/) and
  [BranndyBottle](https://freesound.org/people/BranndyBottle/sounds/464676/) on Freesound (CC0), and the beeps,
  whines, clunks, pops, bangs, ticks and creaks synthesised by `scripts/make-discless-world.py`
  ([`crates/rbr-sound/sounds/CREDITS.md`](crates/rbr-sound/sounds/CREDITS.md)).

- Rescue helicopter: "Cargas fijas y variables sobre un helicóptero" by
  [Proxecto cREAgal](https://sketchfab.com/3d-models/cargas-fijas-y-variables-sobre-un-helicoptero-6b90476bc7a94847a21c9f852affdc6b)
  on Sketchfab, [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/); our converted version is under
  the same licence ([`crates/rbr-render/assets/helicopter/CREDITS.md`](crates/rbr-render/assets/helicopter/CREDITS.md)).
  It is non-commercial: ReRBR stays non-commercial while it ships it.

- Crowd, marshals and photographers: avatars and animations from
  [Microsoft Rocketbox](https://github.com/microsoft/Microsoft-Rocketbox), Copyright (c) 2020 Microsoft, MIT; our vests,
  camera, push pose and far level of detail under the same licence
  ([`crates/rbr-render/assets/crowd/CREDITS.md`](crates/rbr-render/assets/crowd/CREDITS.md)).

## License

Copyright (C) the ReRBR authors. This program is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the
License, or (at your option) any later version. It is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See `LICENSE`.

Not covered: Richard Burns Rally itself, its binaries and its data, which are not in this repository and stay their
owners' property (bring your own copy).

# reRBR (work in progress)

![The cockpit of our Ford Sierra RS Cosworth 4x4 sliding through the rocks of El Condor past the crowd in low sun](docs/clips/condor-sideways-cockpit.webp)

Reimplementation of Richard Burns Rally for the next era of rally sims. Not a mod, not a repackage, an actual rewrite from scratch. Everything you know and love, enhanced. It starts on its own: the launcher downloads our own cars and a stage to drive them on. It also plays what you give it: a RallySimFans or other RBR install, the game's disc image, or stages and cars you add one by one.

## Why

- **Native on Linux, macOS and Windows.** No Wine, no Proton.
- **NGP 7 physics.** NGP 7.4.778 from your install, or downloaded by the launcher when you have none.
- **Experimental physics that go beyond NGP.** ReRBR's own suspension, drivetrain, tyres and damage. You choose them in
  Settings > General > Physics. [Compare the models](docs/experimental-physics.md),
  [choose tyres](docs/tyre-model.md) or [adjust a setup](docs/experimental-physics.md#setting-up-a-car).
- **Our own cars.** An Alpine A110 1600S, Lancia Rally 037, Peugeot 205 Turbo 16, Ford Sierra RS Cosworth 4x4, VW
  Golf II GTI 16V and Citroën Saxo Super 1600, modelled from scratch. The launcher downloads them, and they drive on
  the experimental physics.
- **The Playground.** Our own stage for free roam on gravel and tarmac, with an old slate quarry, a hamlet and a forest
  road in the Ardennes. It is a download too.
- **No install needed.** Our cars and the Playground run without RBR or NGP. If you have RBR, add it for its stages and
  cars: an RBR or RallySimFans folder is read in place and never written, and the game's disc image is imported once.
- **The original game around it.** Weather, damage, the service park, the championship and the stage records work
  as in RBR 1.02, checked against recordings of the original.
- **The community's cars and stages.** Any original file format stage and NGP car works out of the box, and community BTB stages work experimentally.
- **Assetto Corsa tracks become stages.** Drop a track folder, `.zip`, `.7z` or `.rar` on Import and ReRBR imports each
  layout as a stage, with the road, scenery, trees, surfaces, pacenotes and timing from the AC files. Gravel and tarmac
  rallies from the AC community work, so the library of stages is far bigger than RBR's own
  ([how it works](docs/assetto-tracks.md)).
- **DiRT Rally stages too.** Own DiRT Rally 1 or 2? Import converts their rally stages (and DiRT
  Rally's Pikes Peak) from your install, with their scenery, surfaces and the co-driver's pace notes.
- **And Assetto Corsa Rally's, mods first.** Own Assetto Corsa Rally? Import converts the stage mods made for it, and the
  game's own stages, with the trees, houses and ground of your install.
- **A modern look.** A physically based sky and sun, HDR, sun shadows, rain and dust, a lit
  cockpit, windscreen glass and working mirrors.

## Gallery

The cars are ReRBR's own, which the launcher downloads as [packs](docs/packs.md).

| | |
|---|---|
| ![A white Peugeot 205 Turbo 16 trailing dust on a wet Pengonpohja in the low evening sun, light through the pines and puddles by the road, seen from a wide fly-by camera](docs/shots/golden-pengonpohja-205-flyby.jpg) | ![A Lancia Rally 037 rounding a sunlit bend on the Nordschleife, with painted asphalt and trees behind](docs/shots/golden-nordschleife-037-flyby.jpg) |
| Peugeot 205 Turbo 16 Evolution 2 Group B, Pengonpohja (stage by Justup & BTBfin) | Lancia Rally 037 Evolution Group B, Nordschleife (Assetto Corsa track) |
| ![A VW Golf II GTI kicking up dust on a gravel bend between the trees on Comb I](docs/shots/golden-621-golf-flyby.jpg) | ![The cockpit of an Alpine A110 on Luceram Col Saint Roch in the morning sun, the road ahead seen through the windscreen](docs/shots/day-luceram-alpine-cockpit.jpg) |
| VW Golf II GTI 16V Group A, Comb I (stage by Edd Hartley) | Alpine A110 1600S Group 4, Luceram Col Saint Roch (stage by Casgra11) |
| ![An Alpine A110 with its six yellow lamps lit in the fog on a snowy Peklo Snow](docs/shots/snow-peklo-alpine-flyby.jpg) | ![A red Citroën Saxo Super 1600 on a wet stretch of Falstone II, with green and white course tape in the foreground](docs/shots/rain-falstone-saxo-flyby.jpg) |
| Alpine A110 1600S Group 4, Peklo Snow (stage by Miro Kurek) | Citroën Saxo Super 1600, Falstone II, Great Britain |
| ![A Lancia Rally 037 climbing the hairpins below the chalet on Joux Verte, spruces, spectators and the mountains behind](docs/shots/day-joux-verte-037-chase.jpg) | ![The cockpit of a Ford Sierra RS Cosworth 4x4 passing a sunlit red barn on Pirttikulma in the afternoon, the road ahead through the windscreen](docs/shots/day-pirttikulma-sierra-cockpit.jpg) |
| Lancia Rally 037 Evolution Group B, Joux Verte SS7 reversed (Assetto Corsa track by JCRR) | Ford Sierra RS Cosworth 4x4 Group A, Pirttikulma (stage by Justup & BTBfin) |
| ![A VW Golf II GTI lighting up a wooded bend on Gabiria–Legazpi 2004 at night](docs/shots/night-gabiria-golf-chase.jpg) | ![A Citroën Saxo Super 1600 on Crequy in the morning fog, low sun through the trees](docs/shots/fog-crequy-saxo-chase.jpg) |
| VW Golf II GTI 16V Group A, Gabiria–Legazpi 2004 (Assetto Corsa track by SuperStage) | Citroën Saxo Super 1600, Crequy (Assetto Corsa track by JCRR) |
| ![An Alpine A110 on a Sa Calobra hairpin in the low evening sun, long shadows over the rocks and the mountains hazy behind](docs/shots/golden-sa-calobra-alpine-flyby.jpg) | ![A Ford Sierra RS Cosworth 4x4 throwing up snow between the pines on Col de Turini 2](docs/shots/golden-dr-turini2-sierra-flyby.jpg) |
| Alpine A110 1600S Group 4, Sa Calobra (Assetto Corsa track by SuperStage) | Ford Sierra RS Cosworth 4x4 Group A, Col de Turini 2 (DiRT Rally stage) |
| ![A VW Golf II GTI on a gravel road through green hills on Hafren 2](docs/shots/golden-dr-hafren2-golf-flyby.jpg) | ![The cockpit of a Lancia Rally 037 at night in the rain on Luceram Col Saint Roch, its dials lit orange](docs/shots/night-luceram-037-cockpit.jpg) |
| VW Golf II GTI 16V Group A, Hafren 2 (DiRT Rally stage) | Lancia Rally 037 Evolution Group B, Luceram Col Saint Roch (stage by Casgra11) |
| ![A Citroën Saxo Super 1600 trailing dust round a bend of Te Awanga Forward in the morning mist, ferns and bush in front, a cut bank beside the road and the hills fading into the haze](docs/shots/fog-dr2-te-awanga-saxo-flyby.jpg) | ![A Ford Sierra RS Cosworth 4x4 trailing dust between the fences of a New England farm on North Fork Pass, pines and autumn trees in the golden light](docs/shots/golden-dr2-north-fork-sierra-flyby.jpg) |
| Citroën Saxo Super 1600, Te Awanga Forward (DiRT Rally 2.0 stage) | Ford Sierra RS Cosworth 4x4 Group A, North Fork Pass (DiRT Rally 2.0 stage) |
| ![An Alpine A110 on a village lane in the morning mist on Semetin 2009](docs/shots/fog-semetin-alpine-chase.jpg) | ![A VW Golf II GTI in the low evening sun on Komarov Snow](docs/shots/golden-komarov-golf-chase.jpg) |
| Alpine A110 1600S Group 4, Semetin 2009 (stage by Vasek Sourek) | VW Golf II GTI 16V Group A, Komarov Snow (stage by Miro Kurek, Myra43 & Napa RBR Cup) |
| ![A Citroën Saxo Super 1600 on a ledge of Ghymno 2 in the golden light](docs/shots/golden-dr-ghymno2-epic-ledge.jpg) | ![An Alpine A110 at a hairpin on Col de Turini 1 in the golden light](docs/shots/golden-dr-turini-epic-hairpin.jpg) |
| Citroën Saxo Super 1600, Ghymno 2 (DiRT Rally stage) | Alpine A110 1600S Group 4, Col de Turini 1 (DiRT Rally stage) |
| ![A VW Golf II GTI on Akina Uphill at dusk, guardrails, road signs and the forest behind](docs/shots/golden-akina-golf-chase.jpg) | ![A Ford Sierra RS Cosworth 4x4 in light fog on Comb I](docs/shots/fog-621-sierra-chase.jpg) |
| VW Golf II GTI 16V Group A, Akina Uphill (Assetto Corsa track by Project Kaido) | Ford Sierra RS Cosworth 4x4 Group A, Comb I (stage by Edd Hartley) |

The whole set of 49, community cars among them: [docs/shots](docs/shots/README.md).

## Goals

**Physics beyond NGP.** Choose [Experimental (Physical)](docs/experimental-physics.md) in Settings > General > Physics to drive pack and spec cars with ReRBR's own suspension, drivetrain, tyres and damage model. NGP 7 remains the default.

Fully open source gameplay: Removing any need of a original RBR disc/install for base gameplay, only using it as a source of stages/cars. This means building models such as the helicopter, the bystanders, marshals, birds etc from scratch. Replacing sound effects, codrivers etc with our own. Getting at least small set of packaged cars with higher fidelity models and good physics. If any of you are good at modelling and want to help, please reach out to me!

Graphical fidelity: The goal isn't to make everything look the best it can, but to make a realistic environment for any kind of driving, be that a foggy mountain road in the dusk or a windy thunderstorm on a gravel road.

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
- **DiRT Rally stages** are converted the same way, so the same caveats about grip apply. Choose the DiRT Rally or
  DiRT Rally 2.0 folder on Import; nothing is searched for and nothing in it is changed. Tested so far: DiRT Rally's
  Linux (Feral) release and DiRT Rally 2.0's Steam release. DiRT Rally 2.0 lights its stages in-game, so their
  shading is ReRBR's and only half of its colour grade is kept. The rallycross venues aren't offered yet.
- **Assetto Corsa Rally stages** need the game installed, because its mods use its trees, houses and textures. Choose the
  game's folder on Import; the mods installed in it are listed too, and "Add a folder of mods…" takes unpacked mods from
  anywhere else. A mod that comes as an installer with its `kit` folder works unpacked as well: ReRBR reads the kit and
  never runs the installer. Hay bales a mod puts across the road stay there. A large stage takes a lot of memory to
  convert.
- **RSF-encrypted stages** are not decrypted; they stay in the list, marked unavailable.

## Install

ReRBR is in alpha: expect bugs, and please [report them](https://github.com/JodusNodus/rerbr/issues/new/choose).
Development happens mostly on macOS and Linux, so Windows may have more bugs for now.

1. **Download** your system's file from the newest [release](https://github.com/JodusNodus/rerbr/releases).
   Nothing else needs installing, and none of it is signed:
   - **Windows** 10 or later, x86_64: extract the `.zip` and start `rerbr.exe`. At "Windows protected your PC",
     press **More info**, then **Run anyway**. When a newer version is out, ReRBR offers to install it itself.
   - **macOS** 11 or later, Apple silicon: drag ReRBR from the `.dmg` to Applications. The first time macOS blocks
     it: press **Done**, then **Open Anyway** in System Settings → Privacy & Security.
   - **Linux** x86_64: `chmod +x` the `.AppImage` and start it. It needs FUSE 2 or 3; without it, add
     `--appimage-extract-and-run`.
2. **Start it.** The launcher takes it from there: **Get cars…** and **Get stages…** download ReRBR's own and list the
   community's. If you have Richard Burns Rally, add it too ([below](#adding-richard-burns-rally)).

### Adding Richard Burns Rally

ReRBR also plays the stages and cars of your own installs (Settings › General › Richard Burns Rally), first to last.
Where two have the same stage or car, the first one's is used:
- **A RallySimFans or other RBR install.** This is the easiest: it has the game, NGP, and the community's cars and
  stages. It is read in place and never written.
- **The DVD image, and no Windows at all:** the retail stages, cars and rally school come from the game's disc
  image, such as the one [on the Internet Archive](https://archive.org/details/richard-burns-rally-149731fe). Drop
  the `.iso` on Import or choose it with **Import disc image…**; the launcher copies what it uses from it once
  ([docs/import-disc.md](docs/import-disc.md)). ReRBR never downloads it for you and bundles nothing from it.
- **Nothing:** the cars and stages you add (and NGP, downloaded for you), without the rally school.

### SimHub

ReRBR sends its telemetry straight to [SimHub](https://www.simhubdash.com/) for dashboards, LEDs, bass shakers and
motion, with both NGP and Physical cars. This is new: please report what works and what doesn't in
[#18](https://github.com/JodusNodus/rerbr/issues/18).

1. Install SimHub 9.11.5 or newer.
2. In ReRBR, turn on **Send to SimHub** in Settings › General › Telemetry. Keep the address `127.0.0.1:6778`. On
   Windows this also adds ReRBR to SimHub.
3. Restart SimHub, find **ReRBR** in its list of games and activate it.
4. Start a drive. The data arrives while you're on a stage, not in the launcher or in a replay.

**ReRBR isn't in SimHub's list?** Close SimHub, copy [`ReRBR.simdef`](data/simhub/ReRBR.simdef) into
`%LocalAppData%\SimHub\ExternalSims\Definitions\ReRBR\` (make the folder) and start SimHub again.

**ReRBR on Linux or macOS, or on another PC than SimHub?** Copy the file as above on the PC with SimHub, set the
address in ReRBR to that PC's, such as `192.168.1.20:6778`, and allow UDP port 6778 through its firewall.

**Not sent yet:** steering wheel angle, oil temperature and pressure, damage, wheel slip and lock, lights, and your best
time. On circuits the lap time is the whole session's. **Send NGP telemetry**, just above, is a different format for tools
made for NGP; SimHub doesn't need it.

## Contributing

Found a bug? [Open an issue](https://github.com/JodusNodus/rerbr/issues/new?template=bug_report.yml). When a drive
stops with an error, the launcher offers to open one filled in with the end of its log (in `logs/`).

Start with [docs/development.md](docs/development.md): set up, running it, the code map, the rules and the checks.
For physics, see the [engineering reference](docs/physical-reference.md) and
[decisions and evidence](notes/physics-decisions.md). Open work is in [notes/status.md](notes/status.md).

## Credits

ReRBR stands on the work of many people. Thank you.

**Richard Burns Rally.** Made by Warthog Games and published by SCi Games in 2004. In memory of Richard Burns
(1971-2005).

**NGP.** WorkerBee, for NGP (Next Generation Physics), the physics ReRBR drives with.
[gvrc.de](https://gvrc.de/NGP.html) hosts NGP and the NGP car packs.

**RallySimFans.** The team that keeps RBR alive, and every car and stage author whose work players drive. The
captions above credit the community stages shown. Car models in [docs/shots](docs/shots/README.md) are by Shenshee (Audi
quattro A2), DMRally74 (Renault Clio Rally3), Ha3aP with a fix by WorkerBee (Ford Escort Mk II), G. Rodriguez &
D. Antonelli (Ford Fiesta Rally2), Atiwrc (BMW M3 E30) and others.

**Plugins and projects we learned from.**
- RBRHUD by Towerbrah: the cockpit dials are drawn from its gauge data.
- RBRControls (Steven Lee, mika-n, Towerbrah, Detegr, RSWats): an initial reference for the realistic H-shifter.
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

**Sounds, voice and models we ship.** Each keeps its own licence. The full credits are in the files linked here.
- ReRBR's own cars and stages are downloads ([docs/packs.md](docs/packs.md)): each shows its licence and credits in the
  launcher, and carries them. What such a car is on disc: [docs/cars.md](docs/cars.md).
- Sounds: recordings by Freesound contributors, CC0 and one CC BY 4.0
  ([`crates/rbr-sound/sounds/CREDITS.md`](crates/rbr-sound/sounds/CREDITS.md)).
- Built-in co-driver: the voice bm_daniel of [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) by hexgrad,
  Apache-2.0 (same file).
- Rescue helicopter: "Cargas fijas y variables sobre un helicóptero" by
  [Proxecto cREAgal](https://sketchfab.com/3d-models/cargas-fijas-y-variables-sobre-un-helicoptero-6b90476bc7a94847a21c9f852affdc6b),
  [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/). ReRBR stays non-commercial while it ships it
  ([`crates/rbr-render/assets/helicopter/CREDITS.md`](crates/rbr-render/assets/helicopter/CREDITS.md)).
- Crowd, marshals and photographers: [Microsoft Rocketbox](https://github.com/microsoft/Microsoft-Rocketbox) avatars
  and animations, Copyright (c) 2020 Microsoft, MIT
  ([`crates/rbr-render/assets/crowd/CREDITS.md`](crates/rbr-render/assets/crowd/CREDITS.md)).
- Driver and co-driver: Microsoft Rocketbox bodies (as above), their gloves on the hand of Blender Studio's
  [Human Base Meshes](https://www.blender.org/download/demo-files/), CC0
  ([`crates/rbr-render/assets/crew/CREDITS.md`](crates/rbr-render/assets/crew/CREDITS.md)).

## License

Copyright (C) the ReRBR authors. This program is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the
License, or (at your option) any later version. It is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See `LICENSE`.

Not covered: Richard Burns Rally itself, its binaries and its data, which are not in this repository and stay their
owners' property (bring your own copy).

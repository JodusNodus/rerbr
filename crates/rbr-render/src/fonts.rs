//! The launcher's and the menus' fonts, Geist and Geist Mono (`assets/fonts`, SIL OFL 1.1), as egui families of their
//! own: egui's Proportional and Monospace, which the HUD's look uses, stay as they are.

use egui::{FontData, FontDefinitions, FontFamily};

/// Geist Regular: running text.
pub fn regular() -> FontFamily {
    FontFamily::Name("Geist Regular".into())
}

/// Geist Medium, for emphasis in rows and buttons.
pub fn medium() -> FontFamily {
    FontFamily::Name("Geist Medium".into())
}

/// Geist SemiBold: titles.
pub fn semibold() -> FontFamily {
    FontFamily::Name("Geist SemiBold".into())
}

/// Geist Mono: figures that change in place.
pub fn mono() -> FontFamily {
    FontFamily::Name("Geist Mono".into())
}

/// Geist Mono Medium.
pub fn mono_medium() -> FontFamily {
    FontFamily::Name("Geist Mono Medium".into())
}

/// egui's fonts and the families above, each Geist first, then egui's (Ubuntu, the monochrome emoji and icon fonts) for
/// the glyphs Geist lacks.
pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let bundled: [(FontFamily, FontFamily, &'static [u8]); 5] = [
        (regular(), FontFamily::Proportional, include_bytes!("../assets/fonts/Geist-Regular.ttf")),
        (medium(), FontFamily::Proportional, include_bytes!("../assets/fonts/Geist-Medium.ttf")),
        (semibold(), FontFamily::Proportional, include_bytes!("../assets/fonts/Geist-SemiBold.ttf")),
        (mono(), FontFamily::Monospace, include_bytes!("../assets/fonts/GeistMono-Regular.ttf")),
        (mono_medium(), FontFamily::Monospace, include_bytes!("../assets/fonts/GeistMono-Medium.ttf")),
    ];
    // Hack has ▼ ▲ ● ↵ ↑ ↓, which no other font has: a last fallback for the proportional families too.
    let hack = "Hack".to_owned();
    for (family, rest, bytes) in bundled {
        let name = family.to_string();
        fonts.font_data.insert(name.clone(), FontData::from_static(bytes).into());
        let mut list = vec![name];
        list.extend(fonts.families.get(&rest).into_iter().flatten().cloned());
        if !list.contains(&hack) {
            list.push(hack.clone());
        }
        fonts.families.insert(family, list);
    }
    fonts
}

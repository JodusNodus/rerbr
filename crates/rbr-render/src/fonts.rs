//! The launcher's, the HUD's and the menus' fonts, Geist and Geist Mono (`assets/fonts`, SIL OFL 1.1): egui's
//! Proportional and Monospace, and their heavier faces as families of their own.

use egui::{FontData, FontDefinitions, FontFamily};

/// Geist Regular: running text.
pub fn regular() -> FontFamily {
    FontFamily::Proportional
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
    FontFamily::Monospace
}

/// Geist Mono Medium.
pub fn mono_medium() -> FontFamily {
    FontFamily::Name("Geist Mono Medium".into())
}

/// egui's fonts and the families above, each Geist first, then egui's (Ubuntu, the monochrome emoji and icon fonts) for
/// the glyphs Geist lacks.
pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let [proportional, monospace] = [regular(), mono()].map(|family| fonts.families[&family].clone());
    let bundled: [(FontFamily, &str, &Vec<String>, &'static [u8]); 5] = [
        (regular(), "Geist Regular", &proportional, include_bytes!("../assets/fonts/Geist-Regular.ttf")),
        (medium(), "Geist Medium", &proportional, include_bytes!("../assets/fonts/Geist-Medium.ttf")),
        (semibold(), "Geist SemiBold", &proportional, include_bytes!("../assets/fonts/Geist-SemiBold.ttf")),
        (mono(), "Geist Mono", &monospace, include_bytes!("../assets/fonts/GeistMono-Regular.ttf")),
        (mono_medium(), "Geist Mono Medium", &monospace, include_bytes!("../assets/fonts/GeistMono-Medium.ttf")),
    ];
    // Hack has ▼ ▲ ● ↵ ↑ ↓, which no other font has: a last fallback for the proportional families too.
    let hack = "Hack".to_owned();
    for (family, name, rest, bytes) in bundled {
        fonts.font_data.insert(name.to_owned(), FontData::from_static(bytes).into());
        let mut list = vec![name.to_owned()];
        list.extend(rest.iter().cloned());
        if !list.contains(&hack) {
            list.push(hack.clone());
        }
        fonts.families.insert(family, list);
    }
    fonts
}

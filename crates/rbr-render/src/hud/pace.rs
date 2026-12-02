//! The pace-note symbols. The meaning is the game's: `E62GameMenu::M5721c0` (0x5721c0) maps a key's tag to one of the
//! `GEN_BOX_PACE_VERSION1_*` sprites (`Gendef.h`), mirrored for the left corners, and to a colour (halved when drawn,
//! 0x574090). The stock HUD draws them (`stock::pace`).

use rbr_formats::pacenote::notes::{id, Note};
use rbr_gameplay::markers::flag_word_id;

/// What a symbol shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `R1` (easy) to `R6` (hairpin).
    Corner(u8),
    Twisty,
    Narrow,
    /// Over crest, bump and jump share the crest sprite.
    Crest,
    /// The ford's sprite is the waves.
    Water,
    /// Caution (`VERSION2_WARNING`).
    Caution,
    Flat,
    Bridge,
    Straight,
    /// A plugin-only call of a custom co-driver (`custom_symbol`), drawn as its short label.
    Text(&'static str),
}

/// How the pace notes show (ours, `--pace-card`): one card at the top centre for the call being driven to, with or
/// without the chip of the note that follows it, or not at all. The right-edge stack is the separate `--pace-stack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardMode {
    Off,
    Card,
    #[default]
    CardThen,
}

impl CardMode {
    pub const ALL: [CardMode; 3] = [CardMode::Off, CardMode::Card, CardMode::CardThen];

    /// The mode's name in `--pace-card` and the launcher's settings.
    pub const fn name(self) -> &'static str {
        match self {
            CardMode::Off => "off",
            CardMode::Card => "card",
            CardMode::CardThen => "then",
        }
    }

    pub fn parse(name: &str) -> Option<CardMode> {
        CardMode::ALL.into_iter().find(|m| m.name() == name)
    }

    /// The mode's name for the player.
    pub const fn label(self) -> &'static str {
        match self {
            CardMode::Off => "Off",
            CardMode::Card => "Card",
            CardMode::CardThen => "Card + then",
        }
    }
}

/// The card's range of sizes, percent (on top of the HUD's own scale).
pub const CARD_SCALES: std::ops::RangeInclusive<u16> = 50..=200;

/// The pace card's settings: its mode and size, percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaceCard {
    pub mode: CardMode,
    pub scale: u16,
}

impl Default for PaceCard {
    fn default() -> Self {
        PaceCard { mode: CardMode::default(), scale: 100 }
    }
}

/// The marks a corner carries (ours): the call's modifier bits (`modifier`) and the Pacenote plugin's modifier calls
/// (`CUT`, `DONTCUT`, `LONG`, `TIGHTENS`, `TIGHTENSBAD`, `MAYBE`), drawn on its icon rather than as notes of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods(u8);

impl Mods {
    pub const CUT: Mods = Mods(1);
    pub const DONT_CUT: Mods = Mods(2);
    pub const LONG: Mods = Mods(4);
    pub const TIGHTENS: Mods = Mods(8);
    pub const TIGHTENS_BAD: Mods = Mods(16);
    pub const MAYBE: Mods = Mods(32);
    /// The marks the icon draws, most important first: don't cut (else cut), then tightens (bad, else plain), then
    /// long, at most two; `MAYBE` has none.
    pub fn shown(self) -> Vec<Mods> {
        let pick = |first: Mods, second: Mods| [first, second].into_iter().find(|m| self.has(*m));
        let list =
            [pick(Mods::DONT_CUT, Mods::CUT), pick(Mods::TIGHTENS_BAD, Mods::TIGHTENS), pick(Mods::LONG, Mods::LONG)];
        list.into_iter().flatten().take(2).collect()
    }

    pub fn has(self, mark: Mods) -> bool {
        self.0 & mark.0 != 0
    }

    /// The marks of a key's flag word (the 1.02 modifier bits, as `rbr_formats::pacenote::notes::MODIFIERS`).
    pub fn of_flags(flags: u32) -> Mods {
        let bits = [(0x40, Mods::CUT), (0x20, Mods::DONT_CUT), (0x400, Mods::LONG), (0x4, Mods::TIGHTENS)];
        let bits = bits.into_iter().chain([(0x80, Mods::TIGHTENS_BAD), (0x2000, Mods::MAYBE)]);
        Mods(bits.filter(|(bit, _)| flags & bit != 0).fold(0, |all, (_, m)| all | m.0))
    }

    /// The mark a plugin modifier call (`id::CUT` and the like) says.
    fn of_call(call: u32) -> Option<Mods> {
        Some(match call {
            id::CUT => Mods::CUT,
            id::DONTCUT => Mods::DONT_CUT,
            id::LONG => Mods::LONG,
            id::TIGHTENS => Mods::TIGHTENS,
            id::TIGHTENSBAD => Mods::TIGHTENS_BAD,
            id::MAYBE => Mods::MAYBE,
            _ => return None,
        })
    }
}

impl std::ops::BitOr for Mods {
    type Output = Mods;
    fn bitor(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }
}

/// A symbol: what, which way, and the game's colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Symbol {
    pub kind: Kind,
    pub left: bool,
    /// The marks on a corner's icon.
    pub mods: Mods,
    /// The sprite's colour as drawn (the table's value times 0.5).
    pub colour: [f32; 3],
    pub tag: u32,
}

/// The tag's symbol, `None` for the tags the HUD skips (`E12_AllowTag` 0x474b70: distance, wide out, start, finish,
/// split, end and the keep calls have none).
pub fn symbol(tag: u32) -> Option<Symbol> {
    let (kind, left) = match tag {
        0..=5 => (Kind::Corner(6 - tag as u8), true),
        6..=11 => (Kind::Corner(tag as u8 - 5), false),
        12 => (Kind::Twisty, false),
        14 => (Kind::Narrow, false),
        16 | 19 | 20 => (Kind::Crest, false),
        17 => (Kind::Water, false),
        18 | 32 => (Kind::Caution, false),
        25 => (Kind::Flat, false),
        26 => (Kind::Flat, true),
        27 => (Kind::Bridge, false),
        28 => (Kind::Straight, false),
        _ => return None,
    };
    let rgb = match tag {
        1 | 10 => [1.9, 0.4, 0.4],
        2 | 9 | 18 => [2.0, 0.9, 0.5],
        3 | 8 => [2.0, 1.4, 0.7],
        4 | 7 => [1.9, 1.7, 1.0],
        5 | 6 => [1.7, 1.8, 1.4],
        12 => [1.3, 1.6, 1.6],
        14 | 16 => [1.4, 1.4, 1.4],
        17 | 27 => [1.3, 1.7, 2.0],
        19 | 20 => [1.7, 1.2, 1.6],
        25 | 26 => [1.9, 1.9, 1.7],
        28 => [1.4, 1.4, 1.4],
        _ => [2.0, 0.0, 0.0],
    };
    Some(Symbol { kind, left, mods: Mods::default(), colour: rgb.map(|c| (c * 0.5f32).min(1.0)), tag })
}

impl Symbol {
    /// The symbol with the marks of `flags` on a corner (the other kinds carry none).
    pub fn with_flags(self, flags: u32) -> Symbol {
        let mods = if matches!(self.kind, Kind::Corner(_)) { Mods::of_flags(flags) } else { Mods::default() };
        Symbol { mods: self.mods | mods, ..self }
    }
}

/// The menu bank's pace sprites (`rbr_formats::bnk`, `GEN_BOX_PACE_VERSION1_*`).
pub const SPRITES: std::ops::RangeInclusive<usize> = 0x4fe..=0x50c;

/// The kind's sprite in the menu bank: `M5721c0`'s second table (0x5723e9), mirrored for the left corners by the
/// caller; `None` for a custom co-driver's text calls.
pub fn sprite(kind: Kind) -> Option<usize> {
    Some(match kind {
        Kind::Corner(grade) => 0x502 + usize::from(grade),
        Kind::Bridge => 0x4fe,
        Kind::Crest => 0x500,
        Kind::Flat => 0x501,
        Kind::Narrow => 0x502,
        Kind::Straight => 0x509,
        Kind::Twisty => 0x50a,
        Kind::Caution => 0x50b,
        Kind::Water => 0x50c,
        Kind::Text(_) => return None,
    })
}

/// How far a modifier call may stand from the corner it qualifies, m: the plugin writes it 0.1 m after the corner
/// (`TIGHTENS`, `LONG`, `CUT`, `DONTCUT` and the rest follow their corner in every LuppisV3 file, a second one 0.1 m
/// after the first), and a few stand 0.1 m before it.
const MOD_REACH: f32 = 2.0;

/// Whether `call` is a link word (`AND`, `INTO`, `ONTO`) or a modifier call: the notes with no symbol of their own.
fn is_word(call: u32) -> bool {
    matches!(call, id::AND | id::INTO | id::ONTO) || Mods::of_call(call).is_some()
}

/// The symbol of a custom co-driver's note by itself: the water for `CAUTION_WATER`, else the game's symbol of its 1.02
/// stand-in (`type` bits 0-15: the id itself for a game id); `None` for the calls with nothing to show, which includes
/// the link words and the modifier calls (they mark their notes instead, [`custom_symbol_in`] and [`link_follows`]).
pub fn custom_symbol(note: &Note) -> Option<Symbol> {
    match note.id() {
        id::CAUTION_WATER => symbol(17),
        call if is_word(call) => None,
        _ => symbol(note.kind & 0xffff),
    }
    .map(|s| s.with_flags(note.flags))
}

/// The symbol of `notes[k]` with the marks that qualify it: its own flag bits and the modifier calls that follow it
/// within [`MOD_REACH`] (or, for a corner with no note before it so near, precede it).
pub fn custom_symbol_in(notes: &[Note], k: usize) -> Option<Symbol> {
    let mut symbol = custom_symbol(&notes[k])?;
    let at = notes[k].distance;
    let mut mods = symbol.mods;
    for note in notes[k + 1..].iter().take_while(|n| n.distance - at <= MOD_REACH) {
        match Mods::of_call(note.id()) {
            Some(m) => mods = mods | m,
            None if custom_symbol(note).is_some() => break,
            None => {}
        }
    }
    // Modifiers just before it belong to it unless an earlier note so near takes them.
    let owned = |m: usize| {
        notes[..m]
            .iter()
            .rev()
            .take_while(|n| notes[m].distance - n.distance <= MOD_REACH)
            .any(|n| custom_symbol(n).is_some())
    };
    for m in (0..k).rev().take_while(|&m| at - notes[m].distance <= MOD_REACH) {
        match Mods::of_call(notes[m].id()) {
            Some(call) if !owned(m) => mods = mods | call,
            None if custom_symbol(&notes[m]).is_some() => break,
            _ => {}
        }
    }
    symbol.mods = mods;
    Some(symbol)
}

/// Whether the call `notes[k]` is linked to the next one with a symbol by an `AND`, `INTO` or `ONTO` note between
/// them (the plugin's own link calls; the co-driver's gap links come with the fired call).
pub fn link_follows(notes: &[Note], k: usize) -> bool {
    for note in &notes[k + 1..] {
        if matches!(note.id(), id::AND | id::INTO | id::ONTO) {
            return true;
        }
        if custom_symbol(note).is_some() {
            return false;
        }
    }
    false
}

/// The symbol's label, as the co-driver calls it (rbr-recomp `notes/sound.md` 10.1).
pub fn label(symbol: &Symbol) -> &'static str {
    if let Kind::Text(word) = symbol.kind {
        return word;
    }
    match symbol.tag {
        0 | 11 => "hairpin",
        1 | 10 => "90",
        2 | 9 => "K",
        3 | 8 => "medium",
        4 | 7 => "fast",
        5 | 6 => "easy",
        12 => "twisty",
        14 => "narrows",
        16 => "over crest",
        17 => "ford",
        18 | 32 => "caution",
        19 => "bump",
        20 => "jump",
        25 | 26 => "flat",
        27 => "bridge",
        _ => "straight",
    }
}

/// The word the co-driver adds for the key's flags (`E25_BitId`, 0x4b5540), if any.
pub fn modifier(flags: u32) -> Option<&'static str> {
    Some(match flag_word_id(flags) {
        0x15 => "cut",
        0x16 => "don't cut",
        0x23 => "long",
        0x24 => "maybe",
        0x27 => "narrows",
        0x29 => "tightens bad",
        0x2a => "tightens",
        0x2d => "wide out",
        0x2e => "plus",
        0x2f => "minus",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each tag's sprite and mirroring are `M5721c0`'s (0x5721c0, its second jump table: tags 0-5 the corners
    /// 0x508 down to 0x503 mirrored, 6-11 the same unmirrored, 26 the flat mirrored).
    #[test]
    fn the_tags_take_the_games_sprites() {
        let game = [
            (0, 0x508, true),
            (1, 0x507, true),
            (2, 0x506, true),
            (3, 0x505, true),
            (4, 0x504, true),
            (5, 0x503, true),
            (6, 0x503, false),
            (7, 0x504, false),
            (8, 0x505, false),
            (9, 0x506, false),
            (10, 0x507, false),
            (11, 0x508, false),
            (12, 0x50a, false),
            (14, 0x502, false),
            (16, 0x500, false),
            (17, 0x50c, false),
            (18, 0x50b, false),
            (19, 0x500, false),
            (20, 0x500, false),
            (25, 0x501, false),
            (26, 0x501, true),
            (27, 0x4fe, false),
            (28, 0x509, false),
            (32, 0x50b, false),
        ];
        for (tag, sprite_id, left) in game {
            let symbol = symbol(tag).unwrap();
            assert_eq!((sprite(symbol.kind), symbol.left), (Some(sprite_id), left), "tag {tag}");
            assert!(SPRITES.contains(&sprite_id));
        }
    }

    #[test]
    fn corners_run_from_easy_to_hairpin_and_left_ones_are_mirrored() {
        assert_eq!(symbol(0).map(|s| (s.kind, s.left)), Some((Kind::Corner(6), true)));
        assert_eq!(symbol(5).map(|s| (s.kind, s.left)), Some((Kind::Corner(1), true)));
        assert_eq!(symbol(6).map(|s| (s.kind, s.left)), Some((Kind::Corner(1), false)));
        assert_eq!(symbol(11).map(|s| (s.kind, s.left)), Some((Kind::Corner(6), false)));
        assert_eq!(symbol(26).map(|s| (s.kind, s.left)), Some((Kind::Flat, true)));
    }

    #[test]
    fn the_skipped_tags_have_no_symbol() {
        for tag in [13, 15, 21, 22, 23, 24, 29, 30, 31] {
            assert_eq!(symbol(tag), None, "tag {tag}");
        }
        assert_eq!(symbol(17).unwrap().kind, Kind::Water);
        assert_eq!(symbol(32).unwrap().kind, Kind::Caution);
    }

    #[test]
    fn colours_are_the_tables_halved() {
        assert_eq!(symbol(0).unwrap().colour, [1.0, 0.0, 0.0]);
        assert_eq!(symbol(5).unwrap().colour, [0.85, 0.9, 0.7]);
        assert_eq!(modifier(4), Some("tightens"));
        assert_eq!(modifier(0), None);
    }

    #[test]
    fn custom_calls_map_through_their_stand_in_or_a_label() {
        let note = |kind, flags| Note { kind, flags, distance: 0.0 };
        // A game id maps as the game maps it, an extended id (here OVERCREST_NOLINK, 2269) through its stand-in.
        assert_eq!(custom_symbol(&note(3, 0)).map(|s| (s.kind, s.left)), Some((Kind::Corner(3), true)));
        assert_eq!(custom_symbol(&note(16, 2269 << 19 | 0x4000)), symbol(16));
        // The water has its symbol; the link words and modifier calls none of their own.
        assert_eq!(custom_symbol(&note(id::CAUTION_WATER, 0)), symbol(17));
        for call in
            [id::AND, id::INTO, id::ONTO, id::CUT, id::DONTCUT, id::LONG, id::TIGHTENS, id::TIGHTENSBAD, id::MAYBE]
        {
            assert_eq!(custom_symbol(&note(call, 0)), None, "{call:#x}");
        }
        for call in [id::EMPTY_CALL, id::SOUND_FILE, id::PLACEHOLDER] {
            assert_eq!(custom_symbol(&note(call, 0)), None);
        }
        // The plugin's modifier bits read through the game's words.
        assert_eq!(modifier(0x40), Some("cut"));
        assert_eq!(modifier(0x20), Some("don't cut"));
        assert_eq!(modifier(0x400), Some("long"));
        assert_eq!(modifier(0x2000), Some("maybe"));
    }

    #[test]
    fn modifier_calls_mark_the_corner_before_them_and_links_mark_the_chain() {
        let at = |kind, distance| Note { kind, flags: 0, distance };
        // `6 AND 4 LONG TIGHTENS` as the plugin writes it: the modifiers 0.1 m after their corner.
        let notes = [
            at(6, 100.0),
            at(id::AND, 120.0),
            at(4, 150.0),
            at(id::LONG, 150.1),
            at(id::TIGHTENS, 150.2),
            at(id::CUT, 400.0),
            at(5, 400.1),
            at(3, 600.0),
        ];
        assert_eq!(custom_symbol_in(&notes, 0).unwrap().mods, Mods::default());
        let long_tightens = custom_symbol_in(&notes, 2).unwrap().mods;
        assert!(long_tightens.has(Mods::LONG) && long_tightens.has(Mods::TIGHTENS) && !long_tightens.has(Mods::CUT));
        // One standing just before its corner belongs to it; the link and the modifiers are no notes of their own.
        assert!(custom_symbol_in(&notes, 6).unwrap().mods.has(Mods::CUT));
        assert_eq!(custom_symbol_in(&notes, 7).unwrap().mods, Mods::default());
        assert_eq!([1, 3, 4, 5].map(|k| custom_symbol_in(&notes, k)), [None; 4]);
        assert!(link_follows(&notes, 0) && !link_follows(&notes, 2) && !link_follows(&notes, 6));
        // The 1.02 bits mark a corner too, and only a corner.
        assert!(symbol(4).unwrap().with_flags(0x400 | 0x20).mods.has(Mods::DONT_CUT));
        assert_eq!(symbol(25).unwrap().with_flags(0x400).mods, Mods::default());
    }
}

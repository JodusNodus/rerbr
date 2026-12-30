//! The codriver's calls as RBR's pace notes.
use crate::course::Call;
use rbr_btb_writer::pacenotes::{with_distance_keys, Note, FLAG_LONG, FLAG_TIGHTENS, GRADES, TAG_CREST, TAG_JUMP};
use rbr_formats::pacenote::notes::{FLAG_CUT, FLAG_DONT_CUT, FLAG_TIGHTENS_BAD};

/// RBR's notes and flags that the converters do not write otherwise (`rbr_gameplay::markers`' words).
const NARROWS: (u32, u32) = (14, 0x1);
const WIDENS: (u32, u32) = (15, 0x2);
const CARE: u32 = 18;
const KEEP_RIGHT: u32 = 29;
const KEEP_LEFT: u32 = 30;

/// The note of a corner's word: `Left1` (the slowest) to `Left6`, `LeftFlat`, `LeftSquare`, `LeftHP`, `LeftAcuteHP`.
/// Both number their corners by the gear they are taken in, RBR's from the hairpin at 0 to flat at 6.
fn corner(token: &str) -> Option<u32> {
    let (left, grade) = match token.strip_prefix("Left") {
        Some(grade) => (true, grade),
        None => (false, token.strip_prefix("Right")?),
    };
    let at = match grade {
        "HP" | "AcuteHP" => 0,
        "Square" => 1,
        "Flat" => 6,
        _ => grade.parse::<usize>().ok().filter(|n| (1..=6).contains(n))?,
    };
    Some(if left { GRADES[at].0 } else { GRADES[at].1 })
}

/// What a word adds to the corner said with it; 0 for words RBR's codriver does not have.
fn flag(token: &str) -> u32 {
    match token {
        "Long" | "VeryLong" => FLAG_LONG,
        "TightensLate" | "Tightens" => FLAG_TIGHTENS,
        "SmallCut" | "Cut" => FLAG_CUT,
        "DontCut" => FLAG_DONT_CUT,
        "Narrows" => NARROWS.1,
        "Widens" | "Opens" => WIDENS.1,
        // `Tighten3`: to a corner that much slower.
        _ if token.starts_with("Tighten") => FLAG_TIGHTENS_BAD,
        _ => 0,
    }
}

/// The note a word is without a corner.
fn alone(token: &str) -> Option<u32> {
    Some(match token {
        "Narrows" => NARROWS.0,
        "Widens" => WIDENS.0,
        "Caution" => CARE,
        "KeepLeft" => KEEP_LEFT,
        "KeepRight" => KEEP_RIGHT,
        _ if token.contains("Jump") => TAG_JUMP,
        _ if token.contains("Crest") => TAG_CREST,
        _ => return None,
    })
}

/// The notes of the calls between the start gate and the finish, `from` and `to` on the stage's line. A call may hold several corners (`Left3 Into
/// Right4`): each is a note, and what follows a corner in it belongs to it.
pub fn notes(calls: &[Call], from: f64, to: f64) -> Vec<Note> {
    let mut out: Vec<Note> = Vec::new();
    for call in calls.iter().filter(|c| (0. ..to - from).contains(&c.at)) {
        let distance = from + call.at;
        let first = out.len();
        let mut turn = None;
        for token in &call.tokens {
            if let Some(tag) = corner(token) {
                turn = Some(out.len());
                out.push(Note { tag, flags: 0, distance });
            } else if let Some(at) = turn.filter(|_| flag(token) != 0) {
                out[at].flags |= flag(token);
            } else if let Some(tag) = alone(token).filter(|tag| out[first..].iter().all(|n| n.tag != *tag)) {
                out.push(Note { tag, flags: 0, distance });
            }
        }
    }
    with_distance_keys(&out, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_keeps_each_corners_own_words() {
        let tokens = ["OverCrest", "Left3", "Long", "Into", "RightHP", "DontCut", "Dist40"].map(Into::into).to_vec();
        let calls =
            [Call { at: 100., tokens, into: false }, Call { at: 900., tokens: vec!["Left1".into()], into: false }];
        let notes = notes(&calls, 50., 550.);
        let said: Vec<_> = notes.iter().map(|n| (n.tag, n.flags)).take(3).collect();
        assert_eq!(said, [(TAG_CREST, 0), (3, FLAG_LONG), (11, FLAG_DONT_CUT)]);
        assert!(notes.iter().take(3).all(|n| n.distance == 150.), "a call not counted from the start gate");
        assert!(notes.iter().all(|n| n.distance < 550.), "a call after the finish");
    }
}

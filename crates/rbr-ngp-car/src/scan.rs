//! A scan of an NGP physics script's text: its keys with their values' places, by the path of groups they sit in.
//!
//! The script is nested groups `( ... )` of `"quoted"` names, key atoms and the numbers after them; `;` and `//`
//! comments run to the end of the line (the same cut as `rbr_formats::lsp`). A group's **label** is the key just before it
//! (`Engine ("Engine" ...)`, `CarOptions ("(null)" ...)`), else its first quoted string, else empty. An **entry** is a
//! key (an atom that is not a number) and the numbers right after it. The scan keeps byte spans, so a value can be
//! replaced in the text without touching the rest.

/// A byte range of the text.
pub type Span = (usize, usize);

/// A key and its values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The labels of the groups the key sits in, outermost first.
    pub path: Vec<String>,
    pub key: String,
    pub key_span: Span,
    /// The value tokens' spans, in order.
    pub values: Vec<Span>,
}

impl Entry {
    /// The value tokens' text.
    pub fn texts<'a>(&self, text: &'a str) -> Vec<&'a str> {
        self.values.iter().map(|s| &text[s.0..s.1]).collect()
    }

    /// The text from the first value to the last, `None` for a key with no value.
    pub fn value_span(&self) -> Option<Span> {
        Some((self.values.first()?.0, self.values.last()?.1))
    }

    /// Whether the path ends with `suffix`.
    pub fn under(&self, suffix: &[&str]) -> bool {
        self.path.len() >= suffix.len()
            && self.path[self.path.len() - suffix.len()..].iter().zip(suffix).all(|(a, b)| a == b)
    }
}

/// Whether a token is a number: an optional sign, digits with at most one dot, at least one digit (the game's own test
/// accepts less; every number a car sets passes both).
pub fn is_number(t: &str) -> bool {
    let d = t.strip_prefix(['+', '-']).unwrap_or(t);
    d.bytes().all(|c| c.is_ascii_digit() || c == b'.')
        && d.bytes().filter(|&c| c == b'.').count() <= 1
        && d.bytes().any(|c| c.is_ascii_digit())
}

/// `atof` as the physics stores it: the text read as a double, then rounded to a float.
pub fn atof(t: &str) -> f32 {
    t.parse::<f64>().unwrap_or(0.0) as f32
}

enum Item {
    Atom(Span),
    Quoted(Span),
    Group(Vec<Item>),
}

struct Scanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

const MAX_DEPTH: usize = 64;

impl Scanner<'_> {
    fn trivia(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b' ' | b'\t' | b'\r' | b'\n' | 0 => self.pos += 1,
                b';' => self.line(),
                b'/' if self.bytes.get(self.pos + 1) == Some(&b'/') => self.line(),
                _ => break,
            }
        }
    }

    fn line(&mut self) {
        while self.bytes.get(self.pos).is_some_and(|&b| b != b'\n') {
            self.pos += 1;
        }
    }

    /// The items up to the closing `)` (consumed) or the end.
    fn items(&mut self, depth: usize) -> Result<Vec<Item>, String> {
        if depth > MAX_DEPTH {
            return Err("groups nested too deep".into());
        }
        let mut items = Vec::new();
        loop {
            self.trivia();
            let start = self.pos;
            match self.bytes.get(start) {
                None => return Ok(items),
                Some(b')') => {
                    self.pos += 1;
                    return Ok(items);
                }
                Some(b'(') => {
                    self.pos += 1;
                    items.push(Item::Group(self.items(depth + 1)?));
                }
                Some(b'"') => {
                    let end = self.bytes[start + 1..].iter().position(|&b| b == b'"').ok_or("unterminated string")?;
                    self.pos = start + end + 2;
                    items.push(Item::Quoted((start + 1, start + 1 + end)));
                }
                Some(_) => {
                    while let Some(&b) = self.bytes.get(self.pos) {
                        match b {
                            b' ' | b'\t' | b'\r' | b'\n' | 0 | b'(' | b')' | b'"' | b';' => break,
                            b'/' if self.bytes.get(self.pos + 1) == Some(&b'/') => break,
                            _ => self.pos += 1,
                        }
                    }
                    items.push(Item::Atom((start, self.pos)));
                }
            }
        }
    }
}

fn collect(text: &str, items: &[Item], path: &mut Vec<String>, out: &mut Vec<Entry>) {
    let mut current: Option<usize> = None;
    let mut previous_key: Option<&str> = None;
    for (i, item) in items.iter().enumerate() {
        match item {
            Item::Atom(s) if is_number(&text[s.0..s.1]) => {
                if let Some(e) = current {
                    out[e].values.push(*s);
                }
            }
            Item::Atom(s) => {
                current = Some(out.len());
                previous_key = Some(&text[s.0..s.1]);
                out.push(Entry { path: path.clone(), key: text[s.0..s.1].to_owned(), key_span: *s, values: vec![] });
                continue;
            }
            Item::Quoted(_) => current = None,
            Item::Group(inner) => {
                current = None;
                let label = match (previous_key, inner.first()) {
                    (Some(k), _) if i > 0 && matches!(&items[i - 1], Item::Atom(_)) => k.to_owned(),
                    (_, Some(Item::Quoted(s))) => text[s.0..s.1].to_owned(),
                    _ => String::new(),
                };
                path.push(label);
                collect(text, inner, path, out);
                path.pop();
            }
        }
        previous_key = None;
    }
}

/// The entries of a script's text, in order.
pub fn entries(text: &str) -> Result<Vec<Entry>, String> {
    let mut scanner = Scanner { bytes: text.as_bytes(), pos: 0 };
    let items = scanner.items(0)?;
    let mut out = Vec::new();
    // The file's outermost parentheses are the level the game's tokenizer starts in, not a group with a name.
    match items.as_slice() {
        [Item::Group(inner)] => collect(text, inner, &mut Vec::new(), &mut out),
        _ => collect(text, &items, &mut Vec::new(), &mut out),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "((\"PhysicsEngine\"\n DefManager\n (\n  (\"Car\"\n   (\"CAR_ROOT\"\n    InverseMass 0.0007 ; comment 1 2\n    vecCenterOfGravity 0 -1.385 0.32\n    Engine\n    (\"Engine\"\n     Tq_00_NGP +0.5\n     Flag\n    )\n   )))))";

    #[test]
    fn entries_carry_their_path_and_spans() {
        let e = entries(TEXT).unwrap();
        let keys: Vec<_> = e.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["DefManager", "InverseMass", "vecCenterOfGravity", "Engine", "Tq_00_NGP", "Flag"]);
        assert_eq!(e[1].path, ["PhysicsEngine", "DefManager", "Car", "CAR_ROOT"]);
        assert_eq!(e[1].texts(TEXT), ["0.0007"]);
        assert_eq!(e[2].texts(TEXT), ["0", "-1.385", "0.32"]);
        assert_eq!(e[4].path.last().unwrap(), "Engine");
        assert!(e[4].under(&["CAR_ROOT", "Engine"]) && !e[4].under(&["CAR_ROOT"]));
        let s = e[2].value_span().unwrap();
        assert_eq!(&TEXT[s.0..s.1], "0 -1.385 0.32");
        assert!(e[5].values.is_empty());
    }

    #[test]
    fn numbers_and_comments() {
        assert!(is_number("+0.5") && is_number("-1") && is_number(".5") && is_number("12."));
        assert!(!is_number("-") && !is_number(".") && !is_number("---") && !is_number("1e3") && !is_number("VE00"));
        assert_eq!(atof("0.1"), 0.1f32);
        assert!(entries("(\"a\" x 1 \"unterminated").is_err());
    }
}

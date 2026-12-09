//! An NGP `.lsp` file as a tree of keyed entries and child blocks, to merge several cars' files and write one back.
//! A list is `("name" key value... key ("child") ...)`; a word followed directly by a list names that child (`Engine
//! ("Engine" ...)`, the setups' `WheelLF (":-D" ...)`), a word followed by numbers or text is an entry. Bare numbers
//! after an entry belong to it (the drive block's brake table rows follow `BrakeWearLimit_NGP`): the game reads tokens
//! in order, and the tree keeps them in order.
use rbr_formats::lsp::{self, Node};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    /// The quoted name at the list's head (`CAR_ROOT`, `":-D"`).
    pub name: Option<String>,
    /// The word before the list in its parent (`Engine`, `WheelLF`).
    pub via: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Entry { key: String, values: Vec<String> },
    Child(Block),
}

fn is_number(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.')) && s.parse::<f64>().is_ok()
}

impl Block {
    /// What names the block among its siblings: the word before it, else its quoted name.
    pub fn ident(&self) -> &str {
        self.via.as_deref().or(self.name.as_deref()).unwrap_or("")
    }

    fn from_list(list: &[Node], via: Option<String>) -> Block {
        let mut block = Block { name: None, via, items: Vec::new() };
        let mut word: Option<String> = None;
        for (i, node) in list.iter().enumerate() {
            match node {
                Node::Quoted(s) if i == 0 => block.name = Some(s.clone()),
                Node::Quoted(s) => {
                    if let Some(Item::Entry { values, .. }) = block.items.last_mut() {
                        values.push(format!("\"{s}\""));
                    }
                }
                Node::Atom(a) if is_number(a) => {
                    if let Some(Item::Entry { values, .. }) = block.items.last_mut() {
                        values.push(a.clone());
                    }
                }
                Node::Atom(a) => {
                    // A word followed by a list names a child; otherwise it starts an entry.
                    if let Some(w) = word.take() {
                        block.items.push(Item::Entry { key: w, values: Vec::new() });
                    }
                    if matches!(list.get(i + 1), Some(Node::List(_))) {
                        word = Some(a.clone());
                    } else {
                        block.items.push(Item::Entry { key: a.clone(), values: Vec::new() });
                    }
                }
                Node::List(inner) => block.items.push(Item::Child(Block::from_list(inner, word.take()))),
            }
        }
        block
    }

    /// The file's outermost list.
    pub fn parse(text: &str) -> Result<Block, String> {
        let doc = lsp::parse(text).map_err(|e| e.to_string())?;
        match doc.as_slice() {
            [Node::List(top)] => Ok(Block::from_list(top, None)),
            _ => Err("not one top-level list".into()),
        }
    }

    pub fn write(&self, out: &mut String, depth: usize) {
        let pad = "\t".repeat(depth);
        if let Some(via) = &self.via {
            out.push_str(&format!("{pad}{via}\n"));
        }
        out.push_str(&pad);
        out.push('(');
        if let Some(name) = &self.name {
            out.push_str(&format!("\"{name}\""));
        }
        out.push('\n');
        for item in &self.items {
            match item {
                Item::Entry { key, values } => out.push_str(&format!("{pad}\t{key}\t\t{}\n", values.join(" "))),
                Item::Child(child) => child.write(out, depth + 1),
            }
        }
        out.push_str(&format!("{pad})\n"));
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        self.write(&mut s, 0);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "((\"PhysicsEngine\"\n DefManager\n (\n  (\"Car\"\n   (\"CAR_ROOT\"\n    InverseMass 0.0008 ; kg\n    Engine\n    (\"Engine\" Tq_00_NGP 0.25 Tq_01_NGP 0.28)\n    Brake 1 2\n    0.5 0.6\n   ))\n ))\n)";

    #[test]
    fn parses_words_children_and_trailing_numbers() {
        let t = Block::parse(T).unwrap();
        let Item::Child(engine) = &t.items[0] else { panic!("{:?}", t.items) };
        assert_eq!(engine.name.as_deref(), Some("PhysicsEngine"));
        let Item::Child(def) = &engine.items[0] else { panic!("{:?}", engine.items) };
        assert_eq!(def.via.as_deref(), Some("DefManager"));
        let root = match &def.items[0] {
            Item::Child(car) => match &car.items[0] {
                Item::Child(root) => root,
                x => panic!("{x:?}"),
            },
            x => panic!("{x:?}"),
        };
        assert_eq!(root.ident(), "CAR_ROOT");
        assert!(matches!(&root.items[0], Item::Entry { key, values } if key == "InverseMass" && values == &["0.0008"]));
        assert!(matches!(&root.items[1], Item::Child(e) if e.ident() == "Engine" && e.items.len() == 2));
        assert!(
            matches!(&root.items[2], Item::Entry { key, values } if key == "Brake" && values == &["1", "2", "0.5", "0.6"])
        );
    }

    #[test]
    fn writing_then_parsing_is_the_same_tree() {
        let t = Block::parse(T).unwrap();
        assert_eq!(Block::parse(&t.text()).unwrap(), t);
    }
}

//! A strict text patcher for NGP `.lsp` files: set the value of a key inside a named block, keeping everything else
//! (comments, layout, order) as it is. A block is named by its quoted name (`("CAR_WHEEL_LF"`) or by the bare word
//! before its `(` (`WheelLF`, as the setups write them); a path nests them. A missing block or key is an error, so a
//! donor that lacks a key the conversion sets is refused instead of silently skipped.
use std::ops::Range;

pub struct Lsp {
    pub text: String,
}

impl Lsp {
    pub fn new(text: String) -> Lsp {
        Lsp { text }
    }

    /// The range of the block `name` inside `within`: from its `(` to its matching `)`.
    fn block(&self, within: Range<usize>, name: &str) -> Result<Range<usize>, String> {
        let hay = self.text[within.clone()].to_owned();
        let quoted = format!("\"{name}\"");
        let mut offset = 0;
        let mut open = None;
        for line in hay.split_inclusive('\n') {
            let code = line.split(';').next().unwrap_or("");
            if let Some(i) = code.find(&quoted) {
                // `("NAME"`: the `(` just before the quote.
                if let Some(p) = code[..i].rfind('(') {
                    open = Some(offset + p);
                    break;
                }
            } else if code.split_whitespace().next() == Some(name) {
                // `Name` on its own line, its `(` on this line after it or on a later one.
                let from = offset + code.find(name).unwrap() + name.len();
                if let Some(p) = hay[from..].find('(') {
                    open = Some(from + p);
                    break;
                }
            }
            offset += line.len();
        }
        let open = open.ok_or_else(|| format!("no block {name:?}"))? + within.start;
        let mut depth = 0i32;
        let mut pos = open;
        for line in self.text[open..within.end].split_inclusive('\n') {
            let code = line.split(';').next().unwrap_or("");
            for (i, ch) in code.char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok(open..pos + i + 1);
                        }
                    }
                    _ => {}
                }
            }
            pos += line.len();
        }
        Err(format!("block {name:?} is not closed"))
    }

    fn scope(&self, path: &[&str]) -> Result<Range<usize>, String> {
        let mut range = 0..self.text.len();
        for name in path {
            range = self.block(range, name)?;
        }
        Ok(range)
    }

    /// The key's value text (everything after the key on its line, comment removed) in the block at `path`.
    pub fn get(&self, path: &[&str], key: &str) -> Result<String, String> {
        let (_, start, end) = self.find(path, key)?;
        Ok(self.text[start..end].trim().to_owned())
    }

    /// Where the key's line is: (line start, value start, value end), the value ending before a `;` comment.
    fn find(&self, path: &[&str], key: &str) -> Result<(usize, usize, usize), String> {
        let scope = self.scope(path).map_err(|e| format!("{}: {e}", path.join("/")))?;
        let mut offset = scope.start;
        // The block's own first line starts at its `(`, so a key on that line is not a key of this block.
        for line in self.text[scope.clone()].split_inclusive('\n') {
            let code_len = line.split(';').next().unwrap_or("").len();
            let code = &line[..code_len];
            let trimmed = code.trim_start();
            if let Some(rest) = trimmed.strip_prefix(key) {
                if rest.starts_with(|c: char| c.is_whitespace()) {
                    let value_start = offset + (code.len() - rest.len()) + rest.len() - rest.trim_start().len();
                    return Ok((offset, value_start, offset + code.trim_end().len()));
                }
            }
            offset += line.len();
        }
        Err(format!("{}: no key {key}", path.join("/")))
    }

    pub fn set(&mut self, path: &[&str], key: &str, value: &str) -> Result<(), String> {
        let (_, start, end) = self.find(path, key)?;
        self.text.replace_range(start..end, value);
        Ok(())
    }

    /// Adds `key value` on a new line after the line of `after` (same indent and line ending) in the block at `path`.
    pub fn insert_after(&mut self, path: &[&str], after: &str, key: &str, value: &str) -> Result<(), String> {
        let (line_start, _, _) = self.find(path, after)?;
        let line_end = self.text[line_start..].find('\n').map_or(self.text.len(), |i| line_start + i + 1);
        let line = &self.text[line_start..line_end];
        let indent = &line[..line.len() - line.trim_start().len()];
        let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
        let text = if line.ends_with('\n') {
            format!("{indent}{key}\t{value}{eol}")
        } else {
            format!("{eol}{indent}{key}\t{value}")
        };
        self.text.insert_str(line_end, &text);
        Ok(())
    }

    /// Adds `key value` as the first line of the block at `path`, indented as the line after it.
    pub fn insert_first(&mut self, path: &[&str], key: &str, value: &str) -> Result<(), String> {
        let scope = self.scope(path).map_err(|e| format!("{}: {e}", path.join("/")))?;
        let line = |from: usize| self.text[from..].find('\n').map_or(self.text.len(), |i| from + i + 1);
        let at = line(scope.start);
        let next = &self.text[at..line(at)];
        let indent = &next[..next.len() - next.trim_start().len()];
        let eol = if next.ends_with("\r\n") { "\r\n" } else { "\n" };
        let text = format!("{indent}{key}\t{value}{eol}");
        self.text.insert_str(at, &text);
        Ok(())
    }

    pub fn has_block(&self, path: &[&str]) -> bool {
        self.scope(path).is_ok()
    }

    /// A surface which inherited every drive key from common.lsp can lack this block.
    pub(crate) fn ensure_drive(&mut self) -> Result<(), String> {
        if !self.has_block(&["CAR_ROOT", "Drive"]) {
            let eol = if self.text.contains("\r\n") { "\r\n" } else { "\n" };
            self.insert_first(&["CAR_ROOT"], "Drive", &format!("(\"Drive\"{eol}\t\t)"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "((\"PhysicsEngine\"\n DefManager\n (\n  (\"Wheel\"\n\t(\"CAR_WHEEL_LF\"\n\t InverseMass\t0.0206 ; hub\n\t Tyre\n\t (\"Tyre\"\n\t  CarcassRadius_NGP\t0.305\n\t  InverseMass\t9\n\t  )\n\t))\n  (\"Wheel\"\n\t(\"CAR_WHEEL_RF\"\n\t InverseMass\t0.5\n\t))\n ))\n";

    #[test]
    fn a_surface_can_override_an_inherited_brake_without_replacing_its_drive() {
        let mut lsp = Lsp::new("(\"CAR_ROOT\"\r\n  SetupSpec 0\r\n)\r\n".into());
        lsp.ensure_drive().unwrap();
        let path = &["CAR_ROOT", "Drive"];
        lsp.insert_first(path, "BrakeRadiusEff_LF_NGP", "0.12").unwrap();
        lsp.ensure_drive().unwrap();
        assert_eq!(lsp.get(path, "BrakeRadiusEff_LF_NGP").unwrap(), "0.12");
        assert_eq!(lsp.text.matches("\"Drive\"").count(), 1);
        assert_eq!(lsp.text.matches('\n').count(), lsp.text.matches("\r\n").count());
    }

    #[test]
    fn sets_in_the_named_block_only() {
        let mut l = Lsp::new(T.to_owned());
        l.set(&["CAR_WHEEL_LF"], "InverseMass", "0.02").unwrap();
        l.set(&["CAR_WHEEL_LF", "Tyre"], "InverseMass", "7").unwrap();
        assert_eq!(l.get(&["CAR_WHEEL_LF"], "InverseMass").unwrap(), "0.02");
        assert_eq!(l.get(&["CAR_WHEEL_LF", "Tyre"], "InverseMass").unwrap(), "7");
        assert_eq!(l.get(&["CAR_WHEEL_RF"], "InverseMass").unwrap(), "0.5");
        assert!(l.text.contains("0.02 ; hub"), "the comment stays: {}", l.text);
    }

    #[test]
    fn inserts_after_a_key_with_the_files_line_ending() {
        let mut l = Lsp::new("((\"A\"\r\n  One\t1\r\n  Two\t2\r\n))\r\n".to_owned());
        l.insert_after(&["A"], "One", "OneAndAHalf", "1.5").unwrap();
        assert_eq!(l.text, "((\"A\"\r\n  One\t1\r\n  OneAndAHalf\t1.5\r\n  Two\t2\r\n))\r\n");
        assert!(l.insert_after(&["A"], "Nope", "X", "1").is_err());
    }

    #[test]
    fn inserts_a_key_first_in_its_block() {
        let mut l = Lsp::new(T.to_owned());
        l.insert_first(&["CAR_WHEEL_LF", "Tyre"], "Performance_NGP", "1").unwrap();
        assert_eq!(l.get(&["CAR_WHEEL_LF", "Tyre"], "Performance_NGP").unwrap(), "1");
        assert!(l.text.contains("(\"Tyre\"\n\t  Performance_NGP\t1\n\t  CarcassRadius_NGP"), "{}", l.text);
        assert!(l.insert_first(&["Nope"], "X", "1").is_err());
    }

    #[test]
    fn missing_things_are_errors() {
        let mut l = Lsp::new(T.to_owned());
        assert!(l.set(&["CAR_WHEEL_LB"], "InverseMass", "1").is_err());
        assert!(l.set(&["CAR_WHEEL_RF"], "Nope", "1").is_err());
        assert!(l.set(&["CAR_WHEEL_RF", "Tyre"], "InverseMass", "1").is_err());
    }
}

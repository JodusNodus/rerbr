//! The word stream of the text files read one word at a time (`repair`). The reader only hands out words; the module
//! maps the missing word to its own error, keeping its messages.
//!
//! `ai_ini` keeps its own line cursor: names are whole lines and its end errors carry line numbers.

/// The words, with the position of the next one.
pub(crate) struct Reader<'a> {
    words: Vec<&'a str>,
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(words: Vec<&'a str>) -> Self {
        Reader { words, pos: 0 }
    }

    /// The next word, or `None` at the end.
    pub(crate) fn next(&mut self) -> Option<&'a str> {
        let word = self.words.get(self.pos)?;
        self.pos += 1;
        Some(word)
    }

    pub(crate) fn peek(&self) -> Option<&'a str> {
        self.words.get(self.pos).copied()
    }
}

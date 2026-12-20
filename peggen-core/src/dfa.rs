/// **Regex** a regex that `#[peggen]` compiled to a DFA; it matches at the front of a text, leftmost-first
/// - `class` the byte class of each byte
/// - `table` the state after each state reads each class, or the text's end; state 0 is dead
/// - `width` how many columns a state has: the classes, then the text's end
/// - `start` the state before the first byte
/// - `marks` whether each state is entered one byte after a match ends
pub struct Regex {
    class: &'static [u8; 256],
    table: &'static [u32],
    width: usize,
    start: u32,
    marks: &'static [bool],
}

impl Regex {
    /// **new** a regex from the tables `#[peggen]` emits; panics, failing to compile in a `static`, if they disagree
    /// - `class` the byte class of each byte, each below `width - 1`
    /// - `table` `width` columns for each state of `marks`, each naming a state of `marks`
    /// - `width` the class count plus one
    /// - `start` a state of `marks`
    /// - `marks` one flag per state
    /// - `@return` the regex
    pub const fn new(
        class: &'static [u8; 256], table: &'static [u32], width: usize, start: u32, marks: &'static [bool],
    ) -> Regex {
        let fits = width > 1 && table.len() == width * marks.len();
        assert!(fits, "peggen: a regex table needs `width` columns a state");
        assert!((start as usize) < marks.len(), "peggen: a regex starts in a state it does not have");
        let mut place = 0;
        while place < class.len() {
            assert!((class[place] as usize) < width - 1, "peggen: a regex byte class has no column");
            place += 1;
        }
        let mut place = 0;
        while place < table.len() {
            assert!((table[place] as usize) < marks.len(), "peggen: a regex moves to a state it does not have");
            place += 1;
        }
        Regex { class, table, width, start, marks }
    }

    /// **find** matches at the front of `text`
    /// - `text` the text
    /// - `@return` the match's length, or none if nothing matches there
    pub(crate) fn find(&self, text: &str) -> Option<usize> {
        let mut state = self.start as usize;
        let mut found = None;
        for (place, &byte) in text.as_bytes().iter().enumerate() {
            state = self.table[state * self.width + usize::from(self.class[usize::from(byte)])] as usize;
            if state == 0 {
                return found;
            }
            if self.marks[state] {
                found = Some(place);
            }
        }
        state = self.table[state * self.width + self.width - 1] as usize;
        if self.marks[state] {
            found = Some(text.len());
        }
        found
    }
}

/// A regex that `#[peggen]` compiled into a DFA at compile time. It matches at the front of a text, leftmost-first,
/// as the `regex` crate matches `^(?:…)`, with no cache, no lock and nothing built at run time.
pub struct Regex {
    /// The byte class of each byte value.
    class: &'static [u8; 256],
    /// Row `s`, column `c`: the state after state `s` reads a byte of class `c`; the last column reads the end of the
    /// text. State 0 is dead.
    table: &'static [u32],
    /// Columns per row: the byte classes, then the end of the text.
    width: usize,
    /// The state before the first byte.
    start: u32,
    /// Whether each state is a match state; a match state is entered one byte after its match ends.
    marks: &'static [bool],
}

impl Regex {
    /// A DFA from the tables `#[peggen]` emits. Panics, failing to compile in a `static`, unless `table` has `width`
    /// columns per state of `marks`, every class is below `width - 1`, and every state named is below `marks.len()`.
    pub const fn new(
        class: &'static [u8; 256], table: &'static [u32], width: usize, start: u32, marks: &'static [bool],
    ) -> Regex {
        assert!(width > 1 && table.len() == width * marks.len(), "peggen: a regex table needs `width` columns a state");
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

    /// The length of the match at the front of `text`, if any.
    pub fn find(&self, text: &str) -> Option<usize> {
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

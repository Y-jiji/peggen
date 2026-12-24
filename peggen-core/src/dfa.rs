/// **Regex** a regex that `#[peggen]` compiled to a DFA; it matches at the front of a text, leftmost-first
/// - `class` the byte class of each byte
/// - `table` each transition's destination as a row offset in this table, with 0 the dead row
/// - `width` the number of columns per row, one per class plus end of input
/// - `start` the row before the first byte
/// - `marks` the first match row, entered one byte after a match ends, or the table length if none
pub struct Regex {
    class: &'static [u8; 256],
    table: &'static [u32],
    width: usize,
    start: u32,
    marks: u32,
}

impl Regex {
    /// **new** a regex from the tables `#[peggen]` emits; panics, failing to compile in a `static`, if they disagree
    /// - `class` the byte class of each byte, each below `width - 1`
    /// - `table` complete rows of row offsets, starting with the dead row
    /// - `width` the class count plus one
    /// - `start` the initial row offset
    /// - `marks` the offset separating non-matching rows from match rows
    /// - `@return` the regex
    pub const fn new(
        class: &'static [u8; 256], table: &'static [u32], width: usize, start: u32, marks: u32,
    ) -> Regex {
        let size = table.len();
        assert!(width > 1 && size.is_multiple_of(width), "peggen: incomplete regex rows");
        let valid = (start as usize).is_multiple_of(width) && (start as usize) < size;
        assert!(valid, "peggen: invalid regex start row");
        let valid = (marks as usize).is_multiple_of(width) && marks > 0 && marks as usize <= size;
        assert!(valid, "peggen: invalid regex match boundary");
        let mut place = 0;
        while place < class.len() {
            assert!((class[place] as usize) < width - 1, "peggen: a regex byte class has no column");
            place += 1;
        }
        let mut place = 0;
        while place < table.len() {
            let row = table[place] as usize;
            assert!(row.is_multiple_of(width) && row < size, "peggen: invalid regex transition");
            assert!(place >= width || row == 0, "peggen: a regex leaves its dead row");
            place += 1;
        }
        Regex { class, table, width, start, marks }
    }

    /// **find** matches at the front of `text`
    /// - `text` the text
    /// - `@return` the match's length, or none if nothing matches there
    #[inline]
    pub(crate) fn find(&self, text: &[u8]) -> Option<usize> {
        let (mut row, mut found) = (self.start, usize::MAX);
        for (place, &byte) in text.iter().enumerate() {
            row = self.table[row as usize + usize::from(self.class[usize::from(byte)])];
            if row == 0 {
                return (found != usize::MAX).then_some(found);
            }
            if row >= self.marks {
                found = place;
            }
        }
        if self.table[row as usize + self.width - 1] >= self.marks {
            found = text.len();
        }
        (found != usize::MAX).then_some(found)
    }
}

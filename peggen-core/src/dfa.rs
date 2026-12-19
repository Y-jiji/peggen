/// **Regex** a DFA compiled by `#[peggen]`; it matches at the front of a text, leftmost-first, like `^(?:…)`.
/// * `class` the byte class of each byte value.
/// * `table` row `s` (from entry `s`), column `c`: the row after `s` reads class `c` (last column: the text's end);
///   row 0 is dead.
/// * `width` columns per row: the byte classes, then the end of the text.
/// * `start` the row before the first byte.
/// * `mark` the first row of a match state, entered one byte after its match ends; the rows from it on all are.
pub struct Regex {
    class: &'static [u8; 256],
    table: &'static [u32],
    width: usize,
    start: u32,
    mark: u32,
}

impl Regex {
    /// A DFA from the tables `#[peggen]` emits. Panics, failing to compile in a `static`, unless `table` has whole
    /// rows of `width` columns, every class is below `width - 1`, row 0 is dead, and `start`, `mark` and every entry
    /// start a row.
    pub const fn new(class: &'static [u8; 256], table: &'static [u32], width: usize, start: u32, mark: u32) -> Regex {
        assert!(width > 1 && table.len() % width == 0, "peggen: a regex table needs `width` columns a row");
        let size = table.len();
        assert!(start as usize % width == 0 && (start as usize) < size, "peggen: a regex starts in a row it lacks");
        assert!(mark as usize % width == 0 && mark > 0 && mark as usize <= size, "peggen: a regex marks no row");
        let mut place = 0;
        while place < class.len() {
            assert!((class[place] as usize) < width - 1, "peggen: a regex byte class has no column");
            place += 1;
        }
        let mut place = 0;
        while place < size {
            let row = table[place] as usize;
            assert!(row % width == 0 && row < size, "peggen: a regex moves to a row it lacks");
            assert!(place >= width || row == 0, "peggen: a regex leaves its dead row");
            place += 1;
        }
        Regex { class, table, width, start, mark }
    }

    /// The bytes a match can start with, bit `b % 64` of word `b / 64` for byte `b`: those on which `start` moves to a
    /// row other than the dead row 0.
    pub(crate) const fn first(&self) -> [u64; 4] {
        let (mut out, mut byte) = ([0u64; 4], 0);
        while byte < 256 {
            let row = self.table[self.start as usize + self.class[byte] as usize];
            out[byte / 64] |= if row != 0 { 1 << (byte % 64) } else { 0 };
            byte += 1;
        }
        out
    }

    /// `find`, never inlined: for `Matcher::skip`, which many places inline.
    #[inline(never)]
    pub(crate) fn seek(&self, text: &[u8]) -> Option<usize> {
        self.find(text)
    }

    /// The length of the match at the front of `text`, if any.
    #[inline]
    pub(crate) fn find(&self, text: &[u8]) -> Option<usize> {
        let (class, table, mark) = (self.class, self.table, self.mark as usize);
        let (mut row, mut found) = (self.start as usize, usize::MAX);
        for (place, &byte) in text.iter().enumerate() {
            row = table[row + usize::from(class[usize::from(byte)])] as usize;
            if row == 0 {
                return (found != usize::MAX).then_some(found);
            }
            found = if row >= mark { place } else { found };
        }
        found = if table[row + self.width - 1] as usize >= mark { text.len() } else { found };
        (found != usize::MAX).then_some(found)
    }
}

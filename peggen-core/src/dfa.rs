use crate::ByteSet;

/// **Regex** a regex that `#[peggen]` compiled to a DFA; it matches at the front of a text, leftmost-first
/// - `class` the byte class of each byte
/// - `table` each transition's destination as a row offset in this table, with 0 the dead row
/// - `width` the number of columns per row, one per class plus end of input
/// - `start` the row before the first byte
/// - `marks` the first match row, entered one byte after a match ends, or the table length if none
/// - `first` the base and mask of bytes requiring a scan, and whether other bytes give an empty match
/// - `steps` shortest accepting completions per row when sampling is enabled
pub struct Regex {
    class: &'static [u8; 256],
    table: &'static [u32],
    width: usize,
    start: u32,
    marks: u32,
    first: Option<(u8, u64, bool)>,
    #[cfg(feature = "fuzz")]
    steps: &'static [u32],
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
        let mut regex = Regex {
            class, table, width, start, marks, first: None,
            #[cfg(feature = "fuzz")]
            steps: &[],
        };
        regex.first = regex.first();
        regex
    }

    /// **first** finds the starting bytes that need the DFA
    /// The default result is the match on empty input. A dead first transition proves a miss.
    /// A first transition into an accepting row with only dead exits proves an empty match,
    /// since the DFA reports matches one byte late. Every other transition needs a scan.
    /// - `@return` a compact mask and the default outcome, or none for a wider set
    const fn first(&self) -> Option<(u8, u64, bool)> {
        let start = self.start as usize;
        let empty = self.table[start + self.width - 1] >= self.marks;
        let mut scan = [false; 256];
        let mut column = 0;
        while column < self.width - 1 && column < scan.len() {
            let row = self.table[start + column];
            scan[column] = if !empty {
                row != 0
            } else if row < self.marks {
                true
            } else {
                let mut next = 0;
                while next < self.width && self.table[row as usize + next] == 0 {
                    next += 1;
                }
                next < self.width
            };
            column += 1;
        }
        let (mut bits, mut byte) = ([0; 32], 0);
        while byte < self.class.len() {
            if scan[self.class[byte] as usize] {
                bits[byte / 8] |= 1 << (byte % 8);
            }
            byte += 1;
        }
        match ByteSet::new(bits) {
            ByteSet::Mask(base, mask) => Some((base, mask, empty)),
            ByteSet::Bits(_) => None,
        }
    }

    /// **find** matches at the front of `text`
    /// - `text` the text
    /// - `@return` the match's length, or none if nothing matches there
    #[inline]
    pub(crate) fn find(&self, text: &[u8]) -> Option<usize> {
        if let Some((base, mask, empty)) = self.first
            && let Some(&byte) = text.first()
            && !ByteSet::Mask(base, mask).contains(byte)
        {
            return empty.then_some(0);
        }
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

#[cfg(feature = "fuzz")]
impl Regex {
    /// **paths** attaches the shortest completions computed by the macro
    /// - `steps` the fewest bytes to a match boundary from each row
    /// - `@return` the DFA with sampling enabled
    #[doc(hidden)]
    pub const fn paths(mut self, steps: &'static [u32]) -> Self {
        assert!(steps.len() == self.table.len() / self.width);
        self.steps = steps;
        self
    }

    /// **sample** appends a random accepting path, reserving enough bytes to finish at every step
    /// - `text` the input under construction
    /// - `rand` the generator's source of randomness
    /// - `limit` the maximum total input length
    /// - `@return` whether the terminal could finish within the limit
    pub(crate) fn sample(&self, text: &mut alloc::string::String, rand: &mut dyn rand::RngCore, limit: usize) -> bool {
        use rand::Rng;
        let mut row = self.start as usize;
        let mut left = limit - text.len();
        if self.steps.is_empty() || self.steps[row / self.width] as usize > left {
            return false;
        }
        let mut detours = 32;
        let (mut bytes, mut size) = ([0; 4], 0);
        loop {
            let distance = self.steps[row / self.width];
            let done = distance == 0;
            if done && (left == 0 || rand.random_bool(0.5)) {
                return size == 0;
            }
            let (mut choices, mut count) = ([0u8; 256], 0);
            for (byte, &class) in self.class.iter().enumerate() {
                let next = self.table[row + class as usize] as usize;
                let need = self.steps[next / self.width];
                if (need as usize) < left && (detours > 0 || need < distance) {
                    choices[count] = byte as u8;
                    count += 1;
                }
            }
            if count == 0 {
                return done && size == 0;
            }
            let byte = choices[rand.random_range(0..count)];
            row = self.table[row + self.class[byte as usize] as usize] as usize;
            if self.steps[row / self.width] >= distance {
                detours -= 1;
            }
            left -= 1;
            bytes[size] = byte;
            size += 1;
            if let Ok(letter) = core::str::from_utf8(&bytes[..size]) {
                text.push_str(letter);
                size = 0;
            } else if size == bytes.len() {
                return false;
            }
        }
    }
}

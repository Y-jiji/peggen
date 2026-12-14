/// One matched element. A variant's tag is pushed after its children and linked before them, so it is read first.
#[derive(Debug, Clone, Copy)]
pub enum Tag<'a> {
    /// A regex match: the matched slice.
    Text(&'a str),
    /// One variant's match: its `VIx`. Its place in the reading order gives its type. Read before its inner tags,
    /// pushed after them.
    Variant(VIx),
    /// One `repeat`: how many items matched. Read before the items, pushed after them.
    Many(usize),
}

/// A variant's declaration index within its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VIx(pub u16);

/// A variant group's number: one FNV-1a hash of its type's name and its variant set, worked out in const evaluation.
/// Equal sets of one type get the same one, wherever they are written; other groups differ unless the hash collides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TGIx(u64);

impl TGIx {
    /// The group `set` of the type named `title`: FNV-1a over the bytes of `title`, one `0xFF` byte, which no `str`
    /// holds, then the 16 bytes of `set`.
    pub(crate) const fn of(title: &str, set: u128) -> TGIx {
        const PRIME: u64 = 0x0000_0100_0000_01B3;
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        let bytes = title.as_bytes();
        let mut place = 0;
        while place < bytes.len() {
            hash = (hash ^ bytes[place] as u64).wrapping_mul(PRIME);
            place += 1;
        }
        hash = (hash ^ 0xFF).wrapping_mul(PRIME);
        let set = set.to_le_bytes();
        let mut place = 0;
        while place < set.len() {
            hash = (hash ^ set[place] as u64).wrapping_mul(PRIME);
            place += 1;
        }
        TGIx(hash)
    }
}

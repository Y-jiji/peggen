/// One matched element. A variant's tag is pushed after its children and linked before them, so it is read first.
#[derive(Debug, Clone, Copy)]
pub enum Tag<'a> {
    /// A regex match: the matched slice.
    Text(&'a str),
    /// One variant's match: its `VIx`, the `TGIx` of the call it belongs to, the text that call matched up to here,
    /// and whether that call recorded no message up to here. Its place in the reading order gives its type. Read
    /// before its inner tags, pushed after them.
    Variant(VIx, TGIx, &'a str, bool),
    /// One `repeat`: how many items matched. Read before the items, pushed after them.
    Many(usize),
    /// A call, or a repetition's remaining items, that a kept decision skipped: its `TGIx`, the input from its start,
    /// and how many bytes it took. `end` puts its tags in its place, so `Assembler` never reads one.
    Hole(TGIx, &'a str, usize),
}

/// A variant's declaration index within its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VIx(pub u16);

/// A variant group's number: one FNV-1a hash of its type's name and its list, worked out in const evaluation. Equal
/// lists in equal order of one type get the same one, wherever they are written; other groups differ unless the hash
/// collides. A repetition's number comes from `items`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TGIx(u64);

impl TGIx {
    /// The group of `list` in the type named `title`: FNV-1a over the bytes of `title`, one `0xFF` byte, which no
    /// `str` holds, then each `VIx` of `list` as two bytes.
    pub(crate) const fn of(title: &str, list: &[VIx]) -> TGIx {
        const PRIME: u64 = 0x0000_0100_0000_01B3;
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        let bytes = title.as_bytes();
        let mut place = 0;
        while place < bytes.len() {
            hash = (hash ^ bytes[place] as u64).wrapping_mul(PRIME);
            place += 1;
        }
        hash = (hash ^ 0xFF).wrapping_mul(PRIME);
        let mut place = 0;
        while place < list.len() {
            let [low, high] = list[place].0.to_le_bytes();
            hash = (hash ^ low as u64).wrapping_mul(PRIME);
            hash = (hash ^ high as u64).wrapping_mul(PRIME);
            place += 1;
        }
        TGIx(hash)
    }

    /// The repetition whose separator and item are the functions at `sep` and `item`, `sep` being 0 when no separator
    /// leads: FNV-1a over one `0xFE` byte and both addresses. Functions that share an address have equal code, so
    /// they match alike.
    pub(crate) fn items(sep: usize, item: usize) -> TGIx {
        const PRIME: u64 = 0x0000_0100_0000_01B3;
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        hash = (hash ^ 0xFE).wrapping_mul(PRIME);
        for byte in (sep as u64).to_le_bytes().into_iter().chain((item as u64).to_le_bytes()) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
        }
        TGIx(hash)
    }
}

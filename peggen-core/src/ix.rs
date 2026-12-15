use crate::{Failable, Matcher};

/// **Tag** one matched element; a parent tag is read before its children.
/// * `Text` a regex match: the matched slice.
/// * `Variant` a variant's match: its `VIx`; its place in the reading order gives its type.
/// * `Many` a `repeat`'s match: how many items matched.
/// * `Hole` a memoized call's match, in place of its tags: the call and its start position; `end` runs it again.
#[derive(Debug, Clone, Copy)]
pub enum Tag<'a> {
    Text(&'a str),
    Variant(VIx),
    Many(usize),
    Hole(fn(&mut Matcher<'a>) -> Failable, usize),
}

/// A variant's declaration index within its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VIx(pub u16);

/// A variant group's number: one FNV-1a hash of its type's name and its variant set, worked out in const evaluation.
/// Equal sets of one type get the same one, wherever they are written; other groups differ unless the hash collides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TGIx(u64);

/// A type's number: one FNV-1a hash of its name, worked out in const evaluation; types differ unless the hash collides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TIx(u64);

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

impl TIx {
    /// The type named `title`: FNV-1a over the bytes of `title`.
    pub(crate) const fn of(title: &str) -> TIx {
        const PRIME: u64 = 0x0000_0100_0000_01B3;
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        let bytes = title.as_bytes();
        let mut place = 0;
        while place < bytes.len() {
            hash = (hash ^ bytes[place] as u64).wrapping_mul(PRIME);
            place += 1;
        }
        TIx(hash)
    }
}

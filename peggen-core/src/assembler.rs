use crate::ix::{Tag, VIx};
use crate::rpn::RPNReader;
use alloc::vec::Vec;

/// **Assemble** phase 2 of a peggen type. With `extra = T`, `#[peggen]` implements `Assemble<'a, T>`; without it,
/// `Assemble<'a, Ex>` for every `Ex`.
/// * `assemble` takes the next `Case` tag, then reads the variant's tags from its last: its leading `Many` tags,
///   then its items last to first, so closures run in reverse input order, except that a repetition folds its items
///   first to last; returns the variant. With `extra` declared, every closure gets `&mut *extra` as its last
///   argument. Caller obligation: the next tag was pushed for one of this type's variants.
pub trait Assemble<'a, Ex>: Sized {
    fn assemble(assembler: &mut Assembler<'a>, extra: &mut Ex) -> Self;
}

/// **Assembler** phase 2 state from `Matcher::end`: hands out the tags from the last.
/// * `stack` the tags left.
/// * `place` how many tags it handed out, for panic messages.
pub struct Assembler<'a> {
    stack: RPNReader<Tag<'a>>,
    place: usize,
}

impl<'a> Assembler<'a> {
    /// Hands out the tags `stack` reads.
    pub(crate) fn new(stack: RPNReader<Tag<'a>>) -> Self {
        Assembler { stack, place: 0 }
    }

    /// Takes a `Case` tag and returns its `VIx`. Panics on another tag or past the end.
    /// Caller obligation: generated `assemble` takes tags in reading order, the order phase 1 matched them.
    #[inline]
    pub fn variant(&mut self) -> VIx {
        match self.stack.next() {
            Some(Tag::Case(vix)) => {
                self.place += 1;
                vix
            }
            other => panic!("peggen: expected a variant tag at {}, found {:?}", self.place, other),
        }
    }

    /// Takes a `Text` tag and returns its text. Panics on another tag or past the end.
    /// Caller obligation: generated `assemble` takes tags in reading order, the order phase 1 matched them.
    #[inline]
    pub fn text(&mut self) -> &'a str {
        match self.stack.next() {
            Some(Tag::Text(text)) => {
                self.place += 1;
                text
            }
            other => panic!("peggen: expected a text tag at {}, found {:?}", self.place, other),
        }
    }

    /// Takes a `Many` tag and returns its item count. Panics on another tag or past the end.
    /// Caller obligation: generated `assemble` takes tags in reading order, the order phase 1 matched them.
    #[inline]
    pub fn many(&mut self) -> usize {
        match self.stack.next() {
            Some(Tag::Many(count)) => {
                self.place += 1;
                count
            }
            other => panic!("peggen: expected a many tag at {}, found {:?}", self.place, other),
        }
    }

    /// Takes an `Open` tag. Panics on another tag or past the end.
    /// Caller obligation: generated `assemble` takes tags in reading order, the order phase 1 matched them.
    #[inline]
    pub fn open(&mut self) {
        match self.stack.next() {
            Some(Tag::Open) => self.place += 1,
            other => panic!("peggen: expected an open tag at {}, found {:?}", self.place, other),
        }
    }

    /// Reads a leading repetition with `Layout::Behind` of `count` items: `count - 1` items by `read(self, true)`,
    /// each with its separator, `Open`, then the first by `read(self, false)`; returns them first to last, none if
    /// `count` is 0. Caller obligation: as `open`'s.
    pub fn behind<T>(&mut self, count: usize, mut read: impl FnMut(&mut Self, bool) -> T)
        -> core::iter::Chain<core::option::IntoIter<T>, alloc::vec::IntoIter<T>> {
        if count == 0 {
            return None.into_iter().chain(Vec::new());
        }
        let held: Vec<T> = (1..count).map(|_| read(self, true)).collect();
        self.open();
        Some(read(self, false)).into_iter().chain(held)
    }
}

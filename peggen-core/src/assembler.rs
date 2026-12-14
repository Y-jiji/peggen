use crate::chain::Chain;
use crate::ix::{Tag, VIx};

/// Phase 2 of a peggen type.
/// With `extra = T`, `#[peggen]` implements `Assemble<'a, T>`; without it, `Assemble<'a, Ex>` for every `Ex`.
pub trait Assemble<'a, Ex>: Sized {
    /// Takes the next `Variant` tag, then reads the tags of the variant with its `VIx`, runs the closures in input
    /// order, and returns the variant. With `extra` declared, every closure gets `&mut *extra` as its last argument.
    /// Caller obligation: the next tag was pushed for one of this type's variants.
    fn assemble(assembler: &mut Assembler<'a>, extra: &mut Ex) -> Self;
}

/// Phase 2 state, finalized from a `Matcher` by `Matcher::end`: hands out the chain's tags in reading order.
pub struct Assembler<'a> {
    /// The tags left, read through the chain's links.
    stack: <Chain<Tag<'a>> as IntoIterator>::IntoIter,
    /// How many tags it handed out, for panic messages.
    place: usize,
}

impl<'a> Assembler<'a> {
    /// Starts at the first tag of `stack` in reading order.
    pub(crate) fn new(stack: Chain<Tag<'a>>) -> Self {
        Assembler { stack: stack.into_iter(), place: 0 }
    }

    /// Takes a `Variant` tag and returns its `VIx`. Panics on another tag or past the end.
    /// Caller obligation: generated `assemble` takes tags in reading order, the order phase 1 matched them.
    pub fn variant(&mut self) -> VIx {
        match self.stack.next() {
            Some(Tag::Variant(vix, ..)) => {
                self.place += 1;
                vix
            }
            other => panic!("peggen: expected a variant tag at {}, found {:?}", self.place, other),
        }
    }

    /// Takes a `Text` tag and returns its text. Panics on another tag or past the end.
    /// Caller obligation: generated `assemble` takes tags in reading order, the order phase 1 matched them.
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
    pub fn many(&mut self) -> usize {
        match self.stack.next() {
            Some(Tag::Many(count)) => {
                self.place += 1;
                count
            }
            other => panic!("peggen: expected a many tag at {}, found {:?}", self.place, other),
        }
    }
}

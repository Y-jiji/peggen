#![no_std]

extern crate alloc;
use alloc::vec::Vec;
mod ix;         pub use ix::{VIx, Failable, ErrorMsg, ErrorKind};
mod memo;
mod apply;      pub use apply::*;
mod dfa;        pub use dfa::Regex;
mod rpn;
mod stk;
mod matcher;    pub use matcher::{Matcher, Layout};
mod grammar;    pub use grammar::{MatchGroup, MatchType, MatchVariant};
mod assembler;  pub use assembler::{Assembler, Assemble};

/// Matches all of `input` as `Ty` through `Matcher::choose::<Ty, 0>` on `Matcher::new(input)`, skipping `Ty`'s
/// `space` regex around it as `SPACETRIM` says, then assembles it with `extra`. `Ty` may be `nullable`.
/// `Ok` holds the value and the `Error` messages; `Err` holds the messages, a `Fatal` one last. Fulfills
/// `Matcher::end`'s obligation.
pub fn parse<'a, Ty, Ex>(input: &'a str, extra: &mut Ex) -> Result<(Ty, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>>
where
    Ty: MatchType + Assemble<'a, Ex>,
{
    let mut matcher = Matcher::new(input);
    if let Some((rx, true, _)) = Ty::SPACETRIM {
        matcher.skip(rx);
    }
    let done = matcher.choose::<Ty, 0>();
    if let (Failable::Success, Some((rx, _, true))) = (done, Ty::SPACETRIM) {
        matcher.skip(rx);
    }
    let (mut assembler, messages) = matcher.end(done)?;
    Ok((Ty::assemble(&mut assembler, extra), messages))
}

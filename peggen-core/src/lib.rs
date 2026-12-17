#![no_std]

extern crate alloc;
use alloc::vec::Vec;
mod ix;         pub use ix::{VIx, Failable, ErrorMsg, ErrorKind};
mod memo;
mod apply;      pub use apply::*;
mod dfa;        pub use dfa::Regex;
mod rpn;
mod analysis;   pub use analysis::{Node, NodeRef, Rule, analyzelateopen};
mod stk;
mod matcher;    pub use matcher::{Matcher, Layout};
mod grammar;    pub use grammar::{Match, MatchVariant, mask};
mod assembler;  pub use assembler::{Assembler, Assemble};

/// Matches all of `input` as `Ty` through `Matcher::choose::<Ty, 0>` on `Matcher::new(input)`, skipping
/// `Ty::SPACE` around it as `TRIMHEAD` and `TRIMTAIL` say, then assembles it with `extra`. `Ty` may be `nullable`.
/// `Ok` holds the value and the `Error` messages; `Err` holds the messages, a `Fatal` one last. Fulfills
/// `Matcher::end`'s obligation.
pub fn parse<'a, Ty, Ex>(input: &'a str, extra: &mut Ex) -> Result<(Ty, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>>
where
    Ty: Match + Assemble<'a, Ex>,
{
    let mut matcher = Matcher::new(input);
    if let (true, Some(rx)) = (Ty::TRIMHEAD, Ty::SPACE) {
        matcher.skip(rx);
    }
    let done = matcher.choose::<Ty, 0>();
    if let (Failable::Success, true, Some(rx)) = (done, Ty::TRIMTAIL, Ty::SPACE) {
        matcher.skip(rx);
    }
    let (mut assembler, messages) = matcher.end(done)?;
    Ok((Ty::assemble(&mut assembler, extra), messages))
}

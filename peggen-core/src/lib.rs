#![no_std]
extern crate alloc;
use alloc::vec::Vec;
mod tag;
mod chain;
mod report;
mod matcher;
mod grammar;
mod assembler;
mod apply;
mod leftrec;
mod dfa;
mod memo;
mod track;

pub use tag::{Tag, VIx, TGIx};
pub use leftrec::{Branch, GroupStart, LeftRecursion, VariantStart, branches};
pub use report::{Message, MessageKind};
pub use matcher::{Matcher, Failable};
pub use grammar::{Match, MatchVariant, Assemble, vix};
pub use assembler::Assembler;
pub use apply::*;
pub use dfa::Regex;
pub use memo::Hotness;

/// `parsewith` with `Hotness::default()`.
pub fn parse<'a, Ty, Ex>(input: &'a str, extra: &mut Ex) -> Result<(Ty, Vec<Message<'a>>), Vec<Message<'a>>>
where
    Ty: Match + Assemble<'a, Ex>,
{
    parsewith(input, extra, Hotness::default())
}

/// Matches all of `input` as `Ty` through `Matcher::choice` on `Matcher::with(input, hot)`, then assembles it with
/// `extra`. `Ok` holds the value and the `Error` messages; `Err` holds the messages, a `Fatal` one last.
/// Fulfills `Matcher::end`'s obligation: it passes `end` what `choice` returned.
pub fn parsewith<'a, Ty, Ex>(
    input: &'a str, extra: &mut Ex, hot: Hotness,
) -> Result<(Ty, Vec<Message<'a>>), Vec<Message<'a>>>
where
    Ty: Match + Assemble<'a, Ex>,
{
    let mut matcher = Matcher::with(input, hot);
    let done = matcher.choice::<Ty>();
    let (mut assembler, messages) = matcher.end(done)?;
    Ok((Ty::assemble(&mut assembler, extra), messages))
}

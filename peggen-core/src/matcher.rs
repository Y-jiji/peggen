use crate::assembler::Assembler;
use crate::grammar::{MatchGroup, MatchType, VIx};
use crate::rpn::{Checkpoint, RPNList};
use crate::Regex;

/// **Tag** one matched element, read after the elements inside it
/// - `'a` the input's lifetime
/// - `Text` a regex match: the matched text
/// - `Case` a variant match: which variant; its type follows from where it is read
#[derive(Debug, Clone, Copy)]
pub(crate) enum Tag<'a> {
    Text(&'a str),
    Case(VIx),
}

/// **Failable** how matching an element ended
/// - `Pass` it matched; the next element goes on from where it ended
/// - `Miss` it did not match; the enclosing choice undoes what it took
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    Pass,
    Miss,
}

/// **Matcher** phase 1: matches the input from its front and records what matched
/// - `'a` the input's lifetime
/// - `inp` the input
/// - `pos` how much of the input is matched
/// - `rpn` what matched so far, each element after the elements inside it
/// - `ckp` where the next matched element goes
pub struct Matcher<'a> {
    inp: &'a str,
    pos: usize,
    rpn: RPNList<Tag<'a>>,
    ckp: Checkpoint,
}

impl<'a> Matcher<'a> {
    /// **run** matches all of `input` as one `Ty`
    /// - `Ty` the type
    /// - `input` the text
    /// - `@return` what matched, to assemble; or the input left where the match ended, all of it if `Ty` missed
    pub(crate) fn run<Ty: MatchType>(input: &'a str) -> Result<Assembler<'a>, &'a str> {
        let mut m = Matcher { inp: input, pos: 0, rpn: RPNList::new(), ckp: Checkpoint::default() };
        match m.choose::<Ty, 0>() {
            Failable::Pass if m.pos == input.len() => Ok(Assembler::new(m.rpn.finalize())),
            _ => Err(&input[m.pos..]),
        }
    }

    /// **literal** matches `lit` at the front of the input
    /// - `lit` the text to match
    /// - `@return` whether the input goes on with `lit`
    pub fn literal(&mut self, lit: &str) -> Failable {
        if !self.inp[self.pos..].starts_with(lit) {
            return Failable::Miss;
        }
        self.pos += lit.len();
        Failable::Pass
    }

    /// **regex** matches `rx` at the front of the input and records the matched text
    /// - `rx` the regex
    /// - `@return` whether `rx` matches there
    pub fn regex(&mut self, rx: &Regex) -> Failable {
        let Some(end) = rx.find(&self.inp[self.pos..]) else {
            return Failable::Miss;
        };
        self.rpn.push(Tag::Text(&self.inp[self.pos..self.pos + end]), &mut self.ckp);
        self.pos += end;
        Failable::Pass
    }

    /// **choose** matches the first variant of the call's group that matches at the front, and records it
    /// - `Ty` the called type
    /// - `SET` the variants the call names, as `MatchGroup` reads it
    /// - `@return` whether a variant matched; if none did, nothing it tried is kept
    pub fn choose<Ty: MatchGroup<SET>, const SET: u128>(&mut self) -> Failable {
        let (pos, ckp) = (self.pos, self.ckp);
        let mut set = Ty::GROUP;
        while set != 0 {
            let vix = VIx::low(set);
            set &= set - 1;
            if <Ty as MatchType>::variant(self, vix) == Failable::Pass {
                self.rpn.push(Tag::Case(vix), &mut self.ckp);
                return Failable::Pass;
            }
            self.rpn.undo(ckp);
            (self.pos, self.ckp) = (pos, ckp);
        }
        Failable::Miss
    }
}

use crate::assembler::Assembler;
use crate::grammar::{GroupInfo, Match};
use crate::rpn::RPNList;
use crate::Regex;

/// **Matcher** phase 1: matches the input from its front and records what matched
/// - `'a` the input's lifetime
/// - `inp` the input
/// - `pos` how much of the input is matched
/// - `rpn` what matched so far, each element after the elements inside it
pub struct Matcher<'a> {
    inp: &'a str,
    pos: usize,
    rpn: RPNList<Tag<'a>>,
}

/// **Tag** one matched element, read after the elements inside it
/// - `'a` the input's lifetime
/// - `Text` a regex match: the matched text
/// - `Case` a variant match: its place in declaration order; its type follows from where it is read
#[derive(Debug, Clone, Copy)]
pub(crate) enum Tag<'a> {
    Text(&'a str),
    Case(u8),
}

/// **Failable** how matching an element ended
/// - `Pass` it matched; the next element goes on from where it ended
/// - `Miss` it did not match; the enclosing choice undoes what it took
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    Pass,
    Miss,
}

impl<'a> Matcher<'a> {
    /// **run** matches all of `input` as one `Ty`
    /// - `Ty` the type
    /// - `input` the text
    /// - `@return` what matched, to assemble; or the input left where the match ended, all of it if `Ty` missed
    pub(crate) fn run<Ty: Match>(input: &'a str) -> Result<Assembler<'a>, &'a str> {
        let mut m = Matcher { inp: input, pos: 0, rpn: RPNList::new() };
        match m.choose(const { &Ty::INFO.all() }) {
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
        self.rpn.push(Tag::Text(&self.inp[self.pos..self.pos + end]), &mut self.rpn.ckpt());
        self.pos += end;
        Failable::Pass
    }

    /// **skip** takes the space `rx` matches at the front of the input, if any; records nothing
    /// - `rx` the space regex
    pub fn skip(&mut self, rx: &Regex) {
        if let Some(end) = rx.find(&self.inp[self.pos..]) {
            self.pos += end;
        }
    }

    /// **choose** matches the first variant of `group` that matches and records it, skipping space as `group` says
    /// - `group` the call's group
    /// - `@return` whether a variant matched; if none did, nothing it took is kept, the space before included
    #[inline]
    pub fn choose(&mut self, group: &'static GroupInfo) -> Failable {
        let start = self.pos;
        if let (true, Some(rx)) = (group.trimhead, group.space) {
            self.skip(rx);
        }
        let (pos, back) = (self.pos, self.rpn.ckpt());
        let done = group.each(|item| {
            if (item.func)(self) == Failable::Pass {
                self.rpn.push(Tag::Case(item.numb), &mut self.rpn.ckpt());
                return Failable::Pass;
            }
            self.rpn.undo(back);
            self.pos = pos;
            Failable::Miss
        });
        match (done, group.trimtail, group.space) {
            (Failable::Pass, true, Some(rx)) => self.skip(rx),
            (Failable::Miss, _, _) => self.pos = start,
            _ => {}
        }
        done
    }
}

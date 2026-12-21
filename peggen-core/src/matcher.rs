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
/// - `Case` a variant match: its elaborated variant's `numb`; its type follows from where it is read
/// - `Many` how many items an option or a repetition matched; read before its items, which come first to last
#[derive(Debug, Clone, Copy)]
pub(crate) enum Tag<'a> {
    Text(&'a str),
    Case(u8),
    Many(usize),
}

/// **Failable** how matching an element ended
/// - `Pass` it matched; the next element goes on from where it ended
/// - `Miss` it did not match; from a Matcher primitive, the Matcher is as it was before the call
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
        self.rpn.push(Tag::Text(&self.inp[self.pos..self.pos + end]));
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
        let pos = self.pos;
        let done = group.each(|item| {
            self.rpn.open();
            let done = (item.func)(self);
            self.rpn.close(done == Failable::Miss);
            match done {
                Failable::Pass => self.rpn.push(Tag::Case(item.numb)),
                Failable::Miss => self.pos = pos,
            }
            done
        });
        match (done, group.trimtail, group.space) {
            (Failable::Pass, true, Some(rx)) => self.skip(rx),
            (Failable::Miss, _, _) => self.pos = start,
            _ => {}
        }
        done
    }

    /// **maybe** matches `item` at most once, then records how many times: 1 or 0
    /// - `Fx` the type of `item`
    /// - `item` matches the option's group; on Miss, what it took may stay, and `maybe` undoes it
    /// - `@return` `Pass`, as an option always matches
    pub fn maybe<Fx: FnOnce(&mut Self) -> Failable>(&mut self, item: Fx) -> Failable {
        let pos = self.pos;
        self.rpn.open();
        let done = item(self);
        self.rpn.close(done == Failable::Miss);
        let count = match done {
            Failable::Pass => 1,
            Failable::Miss => {
                self.pos = pos;
                0
            }
        };
        self.rpn.push(Tag::Many(count));
        Failable::Pass
    }

    /// **repeat** matches `item`, then `sep` and `item` again and again, until a round misses or eats nothing
    /// - `Sx` the type of `sep`
    /// - `Ix` the type of `item`
    /// - `least` the fewest items: 0 for `*`, 1 for `+`
    /// - `sep` matches what stands between two items; on Miss, what it took may stay, and `repeat` undoes it
    /// - `item` matches one item; on Miss, what it took may stay, and `repeat` undoes it
    /// - `@return` whether `least` items matched
    pub fn repeat<Sx, Ix>(&mut self, least: usize, mut sep: Sx, mut item: Ix) -> Failable
    where
        Sx: FnMut(&mut Self) -> Failable,
        Ix: FnMut(&mut Self) -> Failable,
    {
        let (start, mut count) = (self.pos, 0);
        self.rpn.open();
        loop {
            let pos = self.pos;
            self.rpn.open();
            self.rpn.rewind();
            let done = (count == 0 || sep(self) == Failable::Pass) && item(self) == Failable::Pass && self.pos != pos;
            self.rpn.close(!done);
            if !done {
                self.pos = pos;
                break;
            }
            count += 1;
        }
        let short = count < least;
        self.rpn.close(short);
        if short {
            self.pos = start;
            return Failable::Miss;
        }
        self.rpn.push(Tag::Many(count));
        Failable::Pass
    }

    /// **look** matches `item`, then undoes it: a predicate, which takes no input and records nothing
    /// - `Fx` the type of `item`
    /// - `want` whether `item` must match, for `(…)&`, or must not, for `(…)!`
    /// - `item` matches the predicate's group; what it took may stay, and `look` undoes it
    /// - `@return` `Pass` if `item` matched as `want` says, else `Miss`; the Matcher is as before the call either way
    pub fn look<Fx: FnOnce(&mut Self) -> Failable>(&mut self, want: bool, item: Fx) -> Failable {
        let pos = self.pos;
        self.rpn.open();
        let found = item(self) == Failable::Pass;
        self.rpn.close(true);
        self.pos = pos;
        if found == want { Failable::Pass } else { Failable::Miss }
    }
}

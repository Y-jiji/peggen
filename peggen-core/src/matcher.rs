use crate::assembler::Assembler;
use crate::grammar::{Pattern, PatternInfo, TypeInfo};
use crate::rpn::RPNWriter;
use crate::Regex;
use core::marker::PhantomData;

/// **Matcher** phase 1: matches the input from its front and records what matched
/// - `'a` the input's lifetime
/// - `P` the root type, whose `Pattern::GROUP` each call reads
/// - `inp` the input
/// - `pos` how much of the input is matched
/// - `rpn` what matched so far, each element after the elements inside it
/// - `pat` the root type, of which it holds no value
pub struct Matcher<'a, P> {
    inp: &'a str,
    pos: usize,
    rpn: RPNWriter<Tag<'a>>,
    pat: PhantomData<P>,
}

/// **Tag** one matched element, read after the elements inside it
/// - `'a` the input's lifetime
/// - `Text` a regex match: the matched text
/// - `Case` a variant match: its variant's `numb`; its type follows from where it is read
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

impl<'a, P: Pattern> Matcher<'a, P> {
    /// **run** matches all of `input` as one `P`, by a bare call of it: the first place of `P::GROUP`
    /// - `input` the text
    /// - `@return` what matched, to assemble; or the input left where the match ended, all of it if `P` missed
    pub(crate) fn run(input: &'a str) -> Result<Assembler<'a>, &'a str> {
        let mut m = Self { inp: input, pos: 0, rpn: RPNWriter::new(), pat: PhantomData };
        match m.choose::<P>(0) {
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

    /// **space** takes the space `rx` matches at the front of the input; records nothing
    /// - `rx` the space regex
    /// - `@return` `Miss` if `rx` can't match there, not even the empty string; then it takes nothing
    pub fn space(&mut self, rx: &Regex) -> Failable {
        let Some(end) = rx.find(&self.inp[self.pos..]) else {
            return Failable::Miss;
        };
        self.pos += end;
        Failable::Pass
    }

    /// **skip** matches `item` but keeps no record of it, as for a `sep`, whose values are dropped
    /// - `Fx` the type of `item`
    /// - `item` matches what is skipped; on Miss, what it took may stay, and `skip` undoes it
    /// - `@return` whether `item` matched; if so, `pos` stays past it; `rpn` is sealed meanwhile, so it takes nothing
    pub fn skip<Fx: FnOnce(&mut Self) -> Failable>(&mut self, item: Fx) -> Failable {
        let pos = self.pos;
        let token = self.rpn.open(true);
        let done = item(self);
        self.rpn.close(token, true);
        if done == Failable::Miss {
            self.pos = pos;
        }
        done
    }

    /// **choose** matches the first variant of a call's group that matches and records it, skipping space as `Ty` says
    /// - `Ty` the called type, whose `space`, `trimhead` and `trimtail` it reads at compile time
    /// - `slot` the call's group: its place in `P::GROUP`; if the skip after the first variant that matches misses,
    ///   the call misses
    /// - `@return` whether the call matched, as `(A / B) S` in PEG; if not, nothing it took is kept, space included
    #[inline]
    pub fn choose<Ty: PatternInfo>(&mut self, slot: usize) -> Failable {
        let (trimhead, trimtail, space) = const {
            let ty = TypeInfo::of::<Ty>();
            (ty.trimhead, ty.trimtail, ty.space)
        };
        let start = self.pos;
        if let (true, Some(rx)) = (trimhead, space)
            && self.space(rx) == Failable::Miss
        {
            return Failable::Miss;
        }
        let (pos, mut tail, mut done) = (self.pos, Failable::Pass, Failable::Miss);
        for item in P::GROUP[slot].list {
            let token = self.rpn.open(false);
            done = Ty::variant::<P>(self, item.casenumb);
            if let (Failable::Pass, true, Some(rx)) = (done, trimtail, space) {
                tail = self.space(rx);
            }
            let kept = done == Failable::Pass && tail == Failable::Pass;
            self.rpn.close(token, !kept);
            if kept {
                self.rpn.push(Tag::Case(item.casenumb));
            } else {
                self.pos = pos;
            }
            if done == Failable::Pass {
                break;
            }
        }
        if done == Failable::Pass && tail == Failable::Pass {
            return Failable::Pass;
        }
        self.pos = start;
        Failable::Miss
    }

    /// **maybe** matches `item` at most once, then records how many times: 1 or 0
    /// - `Fx` the type of `item`
    /// - `item` matches the option's group; on Miss, what it took may stay, and `maybe` undoes it
    /// - `@return` `Pass`, as an option always matches
    pub fn maybe<Fx: FnOnce(&mut Self) -> Failable>(&mut self, item: Fx) -> Failable {
        let pos = self.pos;
        let token = self.rpn.open(false);
        let done = item(self);
        self.rpn.close(token, done == Failable::Miss);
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
        let whole = self.rpn.open(false);
        loop {
            let pos = self.pos;
            let round = self.rpn.open(false);
            self.rpn.rewind();
            let done = (count == 0 || sep(self) == Failable::Pass) && item(self) == Failable::Pass && self.pos != pos;
            self.rpn.close(round, !done);
            if !done {
                self.pos = pos;
                break;
            }
            count += 1;
        }
        let short = count < least;
        self.rpn.close(whole, short);
        if short {
            self.pos = start;
            return Failable::Miss;
        }
        self.rpn.push(Tag::Many(count));
        Failable::Pass
    }
}

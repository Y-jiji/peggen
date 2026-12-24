use crate::Regex;
use crate::assembler::Assembler;
use crate::pattern::{CallPredictor, Pattern, PatternInfo, TypeInfo};
use crate::rpn::{RPNStash, RPNWriter};
use alloc::vec::Vec;
use core::marker::PhantomData;

/// **Matcher** phase 1: matches the input from its front and records what matched
/// - `'a` the input's lifetime
/// - `P` the root type, whose `Pattern::GROUP` each call reads
/// - `inp` the input
/// - `pos` how much of the input is matched
/// - `rpn` what matched so far, each element after the elements inside it
/// - `stk` each call that grows and has not returned, innermost last; those at one position are on top together
/// - `pat` the root type, of which it holds no value
pub struct PrimitiveMatcher<'a, P> {
    inp: &'a str,
    pos: usize,
    rpn: RPNWriter<Tag<'a>>,
    stk: Vec<Frame>,
    pat: PhantomData<P>,
}

/// **Frame** a growing call on `PrimitiveMatcher::stk`, unique by type and position
/// - `kind` its group's `GroupPredictor::kind`
/// - `head` where its variants start after the head skip
/// - `seed` absent in round one, then the previous variant, its end after the tail skip and its stashed records
struct Frame {
    kind: usize,
    head: usize,
    seed: Option<(u8, usize, RPNStash)>,
}

/// **Tag** one matched element, read after the elements inside it
/// - `'a` the input's lifetime
/// - `Text` a regex match: the matched text
/// - `Case` a variant match: its variant's `numb`; its type follows from where it is read
/// - `Many` how many items an option or a repetition matched; read before its items, which come first to last
#[derive(Debug, Clone, Copy)]
pub enum Tag<'a> {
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

impl<'a, P: Pattern> PrimitiveMatcher<'a, P> {
    /// **run** matches all of `input` as one `P`, by a bare call of it: the first place of `P::GROUP`
    /// - `input` the text
    /// - `@return` what matched, to assemble; or the input left where the match ended, all of it if `P` missed
    pub(crate) fn run(input: &'a str) -> Result<Assembler<'a>, &'a str> {
        let mut m = Self {
            inp: input,
            pos: 0,
            rpn: RPNWriter::new(),
            stk: Vec::new(),
            pat: PhantomData,
        };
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
        self.rpn
            .push(Tag::Text(&self.inp[self.pos..self.pos + end]));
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

    /// **choose** skips leading space and reads the seed of this type at this position if a frame exists.
    /// A missing or unlisted seed misses. A fresh call runs one round and, for a recursive group, keeps
    /// running rounds while each advances past the previous seed.
    /// - `Ty` the called type
    /// - `slot` the call's group in `P::GROUP`
    /// - `@return` whether the call matched, with input and records restored on a miss
    #[inline]
    pub fn choose<Ty: PatternInfo>(&mut self, slot: usize) -> Failable {
        let (ty, start) = (const { TypeInfo::of::<Ty>() }, self.pos);
        if let (true, Some(rx)) = (ty.trimhead, ty.space) && self.space(rx) == Failable::Miss {
            return Failable::Miss;
        }
        let (head, group, place) = (self.pos, &P::GROUP[slot], self.stk.len());
        let mut frames = self.stk.iter().rev().take_while(|frame| frame.head == head);
        if let Some(frame) = frames.find(|frame| frame.kind == group.kind) {
            if let Some((numb, end, hold)) = &frame.seed
                && group.list.iter().any(|item| item.casenumb == *numb)
            {
                self.rpn.attach(hold);
                self.pos = *end;
                return Failable::Pass;
            }
            self.pos = start;
            return Failable::Miss;
        }
        if group.grow {
            self.stk.push(Frame { kind: group.kind, head, seed: None });
        }
        let mut token = self.rpn.open(false);
        let done = loop {
            self.pos = head;
            let won = self.round::<Ty>(slot);
            if group.grow && let Some((_, end, hold)) = self.stk[place].seed.take() {
                let grew = won.is_some() && self.pos > end;
                token = self.rpn.settle(token, hold, grew);
                if !grew {
                    self.pos = end;
                    break Failable::Pass;
                }
            }
            let Some(numb) = won else { break Failable::Miss };
            if !group.grow {
                break Failable::Pass;
            }
            self.stk[place].seed = Some((numb, self.pos, self.rpn.stash(token)));
            token = self.rpn.open(false);
        };
        if group.grow {
            self.stk.pop();
        }
        self.rpn.close(token, done == Failable::Miss);
        if done == Failable::Miss {
            self.pos = start;
        }
        done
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
            let done = (count == 0 || sep(self) == Failable::Pass)
                && item(self) == Failable::Pass
                && self.pos != pos;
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

    /// **round** tries the predicted variants in order and applies the tail skip to the first match.
    /// A failed tail skip ends this round. `choose` restores the previous seed or rolls the call back.
    /// - `Ty` the called type
    /// - `slot` the call's group in `P::GROUP`
    /// - `@return` the recorded variant number with `pos` past the tail skip, or none on a miss
    fn round<Ty: PatternInfo>(&mut self, slot: usize) -> Option<u8> {
        let (trimhead, trimtail, space) = const {
            let ty = TypeInfo::of::<Ty>();
            (ty.trimhead, ty.trimtail, ty.space)
        };
        let (inp, head, group) = (self.inp, self.pos, &P::GROUP[slot]);
        let eats = |at: usize| space.map_or(Some(0), |rx| rx.find(&inp[at..]));
        // [1] byte membership
        let holds = |bits: &[u8; 32], at: usize| match inp.as_bytes().get(at) {
            Some(&byte) => bits[usize::from(byte / 8)] >> (byte % 8) & 1 == 1,
            None => *bits == [u8::MAX; 32],
        };
        // [2] seed readers
        let read = group.grow && (!trimhead || eats(head) == Some(0));
        let seed = self
            .stk
            .last()
            .filter(|_| read)
            .and_then(|frame| frame.seed.as_ref())
            .map(|&(numb, end, _)| (numb, end));
        let past = seed.map(|(_, end)| end);
        let glue = past.and_then(|at| eats(at).map(|size| at + size));
        let takes = |call: &CallPredictor| {
            let Some((numb, _)) = seed else { return false };
            let list = P::GROUP[call.callslot].list;
            let next = if call.gluetrim { glue } else { past };
            list.iter().any(|var| var.casenumb == numb)
                && next.is_some_and(|at| holds(&call.nextbyte, at))
        };
        for item in group.list {
            let starve = read && !item.leadcall.is_empty() && !item.leadcall.iter().any(takes);
            if starve || !holds(&item.leadbyte, head) {
                continue;
            }
            let token = self.rpn.open(false);
            let done = Ty::variant::<P>(self, item.casenumb);
            self.rpn.close(token, done == Failable::Miss);
            if done == Failable::Pass {
                if let (true, Some(rx)) = (trimtail, space) && self.space(rx) == Failable::Miss {
                    return None;
                }
                self.rpn.push(Tag::Case(item.casenumb));
                return Some(item.casenumb);
            }
            self.pos = head;
        }
        None
    }
}

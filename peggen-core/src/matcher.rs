use crate::{ByteSet, Regex};
use crate::assembler::Assembler;
use crate::pattern::{CallPredictor, GroupPredictor, GroupSelector, Pattern, PatternInfo, TypeInfo};
use crate::rpn::{RPNStash, RPNWriter};
use alloc::vec::Vec;
use core::marker::PhantomData;
use core::ops::Range;

/// **MISSCAP** how many independent misses one parse can remember
const MISSCAP: usize = 64;

/// **Matcher** matches a root pattern and records the matches for assembly
/// - `'a` the input's lifetime
/// - `P` the root type supplying the groups
/// - `inp` the input
/// - `pos` the current byte offset in the input
/// - `rpn` each matched element after its children
/// - `stk` active growth frames, innermost last
/// - `err` messages retained by the current match
/// - `neg` missed choices by head offset and group slot, both `usize::MAX` while empty
/// - `pat` the root type, of which the matcher holds no value
pub struct Matcher<'a, P> {
    inp: &'a str,
    pos: usize,
    rpn: RPNWriter<Tag<'a>>,
    stk: Vec<Frame>,
    err: Vec<ErrorMsg<'a>>,
    neg: [(usize, usize); MISSCAP],
    pat: PhantomData<P>,
}

/// **Frame** a growing call on `Matcher::stk`, unique by type and position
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
/// - `Pass` the matcher continues from the end of the match
/// - `Miss` the enclosing operation restores its starting position
/// - `Esca` the matcher keeps the position where a committed element failed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    Pass,
    Miss,
    Esca,
}

/// **ErrorMsg** a diagnostic produced during matching
/// - `'a` the input lifetime
/// - `span` the text a handler matched or the unmatched suffix
/// - `text` the diagnostic message
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorMsg<'a> {
    pub span: &'a str,
    pub text: &'static str,
}

impl ErrorMsg<'_> {
    /// **locate** finds the beginning of the diagnostic
    /// - `input` the original input, panics if it does not contain this slice
    /// - `@return` the one-based line and column, counting Unicode scalar values
    pub fn locate(&self, input: &str) -> (usize, usize) {
        let at = (self.span.as_ptr() as usize).wrapping_sub(input.as_ptr() as usize);
        assert!(input.is_char_boundary(at) && self.span.len() <= input.len() - at, "peggen: span outside input");
        let head = &input[..at];
        let line = head.matches('\n').count() + 1;
        let column = head.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        (line, column)
    }
}

impl<'a, P: Pattern> Matcher<'a, P> {
    /// **run** matches all of `input` as one `P`, starting at byte zero
    /// - `input` the text
    /// - `@return` the records and recovery messages, or the messages with the stopping point last
    pub(crate) fn run(input: &'a str) -> Result<(Assembler<'a>, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
        let mut m = Self {
            inp: input,
            pos: 0,
            rpn: RPNWriter::new(),
            stk: Vec::new(),
            err: Vec::new(),
            neg: [(usize::MAX, usize::MAX); MISSCAP],
            pat: PhantomData,
        };
        if m.choose::<P, ()>() == Failable::Pass && m.pos == input.len() {
            Ok((Assembler::new(m.rpn.finalize()), m.err))
        } else {
            m.err.push(ErrorMsg { span: &input[m.pos..], text: "parsing stops here" });
            Err(m.err)
        }
    }

    /// **literal** matches `lit` without recording it
    /// - `lit` the literal
    /// - `@return` whether the next bytes match `lit`
    pub fn literal(&mut self, lit: &str) -> Failable {
        if !self.inp[self.pos..].starts_with(lit) {
            return Failable::Miss;
        }
        self.pos += lit.len();
        Failable::Pass
    }

    /// **regex** records the text matched by `rx`
    /// - `rx` the regex
    /// - `@return` whether `rx` matched
    #[inline]
    pub fn regex(&mut self, rx: &Regex) -> Failable {
        let start = self.pos;
        let done = self.space(rx);
        if done == Failable::Pass {
            self.rpn.push(Tag::Text(&self.inp[start..self.pos]));
        }
        done
    }

    /// **space** matches space without recording it
    /// - `rx` the space regex
    /// - `@return` whether `rx` matched, including an empty match
    #[inline]
    pub fn space(&mut self, rx: &Regex) -> Failable {
        let Some(size) = rx.find(&self.inp.as_bytes()[self.pos..]) else { return Failable::Miss };
        self.pos += size;
        Failable::Pass
    }

    /// **skip** matches `item` with recording sealed
    /// - `Fx` the type of `item`
    /// - `item` what to skip
    /// - `@return` the item's outcome, including any escalation
    pub fn skip<Fx: FnOnce(&mut Self) -> Failable>(&mut self, item: Fx) -> Failable {
        let (start, mark) = (self.pos, self.err.len());
        let token = self.rpn.open(true);
        let done = item(self);
        self.rpn.close(token);
        if done == Failable::Miss {
            self.pos = start;
            self.err.truncate(mark);
        }
        done
    }

    /// **group** resolves a call at compile time, even in a variant excluded by the root
    /// - `Ty` the called type
    /// - `G` the selected variants
    /// - `@return` the slot and predictor if the root reaches this group
    const fn group<Ty: PatternInfo, G: GroupSelector>() -> Option<(usize, &'static GroupPredictor)> {
        match P::HELPERTYPE.place(TypeInfo::of::<Ty>(), G::NAMES) {
            Some(slot) => Some((slot, &P::GROUP[slot])),
            None => None,
        }
    }

    /// **choose** rejects impossible starts, then reads an active seed or runs rounds while the match grows
    /// A multi-variant call can reuse a miss only when no frame starts at its head. Earlier frames start
    /// no later than the innermost one, and a call cannot read a seed behind its head.
    /// - `Ty` the called type
    /// - `G` the selected variants
    /// - `@return` a pass after the tail skip, a miss before the head skip, or an escalation even if a seed matched
    ///
    /// SHAME(TALLFUNC)
    #[inline]
    pub fn choose<Ty: PatternInfo, G: GroupSelector>(&mut self) -> Failable {
        let (slot, group) = const { Self::group::<Ty, G>() }.expect("peggen: unreachable call");
        if !self.matchesat(&group.lead, self.pos) {
            return Failable::Miss;
        }
        let (ty, start) = (const { TypeInfo::of::<Ty>() }, self.pos);
        if let (true, Some(rx)) = (ty.trimhead, ty.space) && self.space(rx) == Failable::Miss {
            return Failable::Miss;
        }
        let (head, place) = (self.pos, self.stk.len());
        let mut frames = self.stk.iter().rev().take_while(|frame| frame.head == head);
        if let Some(frame) = frames.find(|frame| frame.kind == group.kind) {
            if let Some((numb, end, hold)) = &frame.seed && group.list.iter().any(|item| item.casenumb == *numb) {
                self.rpn.attach(hold);
                self.pos = *end;
                return Failable::Pass;
            }
            self.pos = start;
            return Failable::Miss;
        }
        let index = (head ^ slot.wrapping_mul(37)) % MISSCAP;
        let free = group.list.len() > 1 && self.stk.last().is_none_or(|frame| frame.head != head);
        if free && self.neg[index] == (head, slot) {
            self.pos = start;
            return Failable::Miss;
        }
        if group.grow {
            self.stk.push(Frame { kind: group.kind, head, seed: None });
        }
        let (mut fresh, mut token) = (0..group.list.len(), self.rpn.open(false));
        let done = loop {
            let mark = self.err.len();
            let won = self.round::<Ty, G>(&mut fresh);
            if group.grow && let Some((_, last, hold)) = self.stk[place].seed.take() {
                let grew = matches!(won, Ok(Some(_))) && self.pos > last;
                token = self.rpn.settle(token, hold, grew);
                if !grew && won.is_ok() {
                    self.pos = last;
                    self.err.truncate(mark);
                    break Failable::Pass;
                }
            }
            let numb = match won {
                Ok(Some(_)) if !group.grow || fresh.end == 0 => break Failable::Pass,
                Ok(Some(numb)) => numb,
                Ok(None) => {
                    self.pos = start;
                    break Failable::Miss;
                }
                Err(()) => break Failable::Esca,
            };
            self.stk[place].seed = Some((numb, self.pos, self.rpn.stash(token)));
            self.pos = head;
            token = self.rpn.open(false);
        };
        if free && done == Failable::Miss {
            self.neg[index] = (head, slot);
        }
        self.stk.truncate(place);
        if done != Failable::Pass {
            self.rpn.reset();
        }
        self.rpn.close(token);
        done
    }

    /// **maybe** records whether `item` matched
    /// - `Fx` the type of `item`
    /// - `item` what to try
    /// - `@return` a pass even if the item is absent, or the item's escalation
    pub fn maybe<Fx: FnOnce(&mut Self) -> Failable>(&mut self, item: Fx) -> Failable {
        let (start, mark) = (self.pos, self.err.len());
        let token = self.rpn.open(false);
        let done = item(self);
        if done != Failable::Pass {
            self.rpn.reset();
        }
        self.rpn.close(token);
        let count = match done {
            Failable::Pass => 1,
            Failable::Miss => {
                self.pos = start;
                self.err.truncate(mark);
                0
            }
            Failable::Esca => return done,
        };
        self.rpn.push(Tag::Many(count));
        Failable::Pass
    }

    /// **repeat** accepts each advancing item along with its preceding separator
    /// - `Sx` the type of `sep`
    /// - `Ix` the type of `item`
    /// - `least` the minimum item count
    /// - `sep` what to match between items
    /// - `item` what to repeat
    /// - `@return` a pass, a miss if too few matched, or an escalation from a separator or item
    pub fn repeat<Sx, Ix>(&mut self, least: usize, mut sep: Sx, mut item: Ix) -> Failable
    where
        Sx: FnMut(&mut Self) -> Failable,
        Ix: FnMut(&mut Self) -> Failable,
    {
        let (start, base, mut count) = (self.pos, self.err.len(), 0);
        let whole = self.rpn.open(false);
        loop {
            let (end, mark) = (self.pos, self.err.len());
            let round = self.rpn.open(false);
            self.rpn.rewind();
            let gap = if count == 0 { Failable::Pass } else { sep(self) };
            let step = if gap == Failable::Pass { item(self) } else { gap };
            let grew = step == Failable::Pass && self.pos > end;
            if !grew {
                self.rpn.reset();
            }
            self.rpn.close(round);
            if grew {
                count += 1;
                continue;
            }
            if step == Failable::Esca {
                self.rpn.reset();
                self.rpn.close(whole);
                return step;
            }
            self.pos = end;
            self.err.truncate(mark);
            break;
        }
        let short = count < least;
        if short {
            self.rpn.reset();
        }
        self.rpn.close(whole);
        if short {
            self.pos = start;
            self.err.truncate(base);
            return Failable::Miss;
        }
        self.rpn.push(Tag::Many(count));
        Failable::Pass
    }

    /// **round** selects the first non-missing variant, then tries its handlers on escalation
    /// Each attempt starts with the round's open segment empty. A failed tail skip ends the round.
    /// - `Ty` the called type
    /// - `G` the selected variants
    /// - `fresh` the untried range, after known independent misses and before any independent winner
    /// - `@return` the winning ordinary variant, none on a miss, or an error on escalation
    /// SHAME(TALLFUNC)
    fn round<Ty: PatternInfo, G: GroupSelector>(&mut self, fresh: &mut Range<usize>) -> Result<Option<u8>, ()> {
        let (trimhead, trimtail, space) = const {
            let ty = TypeInfo::of::<Ty>();
            (ty.trimhead, ty.trimtail, ty.space)
        };
        let head = self.pos;
        let (_, group) = const { Self::group::<Ty, G>() }.expect("peggen: unreachable call");
        let eats = |at: usize| space.map_or(Some(0), |rx| rx.find(self.inp.as_bytes().get(at..)?));
        // [1] seed readers
        let read = group.grow && (!trimhead || eats(head) == Some(0));
        let seed = self.stk.last().filter(|_| read)
            .and_then(|frame| frame.seed.as_ref()).map(|&(numb, end, _)| (numb, end));
        let past = seed.map(|(_, end)| end);
        let glue = past.and_then(|at| eats(at).map(|size| at + size));
        let takes = |m: &Self, call: &CallPredictor| {
            let Some((numb, _)) = seed else { return false };
            let list = P::GROUP[call.callslot].list;
            let next = if call.gluetrim { glue } else { past };
            list.iter().any(|var| var.casenumb == numb)
                && next.is_some_and(|at| m.matchesat(&call.nextbyte, at))
        };
        let run = |m: &mut Self, case| {
            m.pos = head;
            let done = Ty::variant::<P>(m, case);
            if done != Failable::Pass {
                m.rpn.reset();
            }
            done
        };
        let mark = self.err.len();
        let (index, item, done) = 'choice: {
            for (index, item) in group.list[..fresh.end].iter().enumerate() {
                if index < fresh.start && !item.leadself {
                    continue;
                }
                let starve = read && !item.leadcall.is_empty()
                    && !item.leadcall.iter().any(|call| takes(self, call));
                if starve || !self.matchesat(&item.leadbyte, head) {
                    continue;
                }
                let done = run(self, item.casenumb);
                if done != Failable::Miss {
                    break 'choice (index, item, done);
                }
                self.err.truncate(mark);
            }
            return Ok(None);
        };
        let mut case = item.casenumb;
        if done == Failable::Esca {
            // [2] original failure
            let (at, keep) = (self.pos, self.err.len());
            loop {
                case += 1;
                let Some(&Some(text)) = Ty::ERRORS.get(usize::from(case)) else {
                    self.pos = at;
                    return Err(());
                };
                if run(self, case) == Failable::Pass {
                    self.err.drain(mark..keep);
                    self.err.push(ErrorMsg { span: &self.inp[head..self.pos], text });
                    break;
                }
                self.err.truncate(keep);
            }
        }
        if let (true, Some(rx)) = (trimtail, space) && self.space(rx) == Failable::Miss {
            self.err.truncate(mark);
            return Ok(None);
        }
        *fresh = if item.leadself { fresh.start.max(index + 1)..fresh.end } else { index..index };
        self.rpn.push(Tag::Case(case));
        Ok(Some(item.casenumb))
    }

    /// **matchesat** tests the byte or EOF at a given offset against a prediction
    /// - `bits` the byte set, with `0xFF` reserved for EOF since it cannot occur in UTF-8
    /// - `at` the offset to test, up to and including `self.inp.len()`
    /// - `@return` whether the set contains the byte or EOF at that offset
    #[inline]
    fn matchesat(&self, bits: &ByteSet, at: usize) -> bool {
        let byte = self.inp.as_bytes().get(at).copied().unwrap_or(u8::MAX);
        bits.contains(byte)
    }
}

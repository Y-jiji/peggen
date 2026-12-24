use crate::Regex;
use crate::assembler::Assembler;
use crate::pattern::{CallPredictor, Pattern, PatternInfo, TypeInfo};
use crate::rpn::{RPNStash, RPNWriter};
use alloc::vec::Vec;
use core::marker::PhantomData;
use core::ops::Range;

/// **Matcher** matches a root pattern and records the matches for assembly
/// - `'a` the input's lifetime
/// - `P` the root type supplying the groups
/// - `inp` the input
/// - `rpn` each matched element after its children
/// - `stk` active growth frames, innermost last
/// - `pat` the root type, of which the matcher holds no value
pub struct Matcher<'a, P> {
    inp: &'a str,
    rpn: RPNWriter<Tag<'a>>,
    stk: Vec<Frame>,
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

/// **Failable** the outcome and byte position after matching an element
/// - `Pass` the byte immediately after the match
/// - `Miss` the byte where this operation started
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    Pass(usize),
    Miss(usize),
}

impl<'a, P: Pattern> Matcher<'a, P> {
    /// **run** matches all of `input` as one `P`, starting at byte zero
    /// - `input` the text
    /// - `@return` the records for assembly or the unmatched suffix, all of `input` if `P` missed
    pub(crate) fn run(input: &'a str) -> Result<Assembler<'a>, &'a str> {
        let mut m = Self {
            inp: input,
            rpn: RPNWriter::new(),
            stk: Vec::new(),
            pat: PhantomData,
        };
        match m.choose::<P>(0, 0) {
            Failable::Pass(end) if end == input.len() => Ok(Assembler::new(m.rpn.finalize())),
            Failable::Pass(pos) | Failable::Miss(pos) => Err(&input[pos..]),
        }
    }

    /// **literal** matches `lit` without recording it
    /// - `pos` the starting byte
    /// - `lit` the literal
    /// - `@return` the end position or a miss
    pub fn literal(&self, pos: usize, lit: &str) -> Failable {
        if self.inp.get(pos..).is_some_and(|text| text.starts_with(lit)) {
            Failable::Pass(pos + lit.len())
        } else {
            Failable::Miss(pos)
        }
    }

    /// **regex** records the text matched by `rx`
    /// - `pos` the starting byte
    /// - `rx` the regex
    /// - `@return` the end position or a miss
    pub fn regex(&mut self, pos: usize, rx: &Regex) -> Failable {
        let done = self.space(pos, rx);
        if let Failable::Pass(end) = done {
            self.rpn.push(Tag::Text(&self.inp[pos..end]));
        }
        done
    }

    /// **space** matches space without recording it
    /// - `pos` the starting byte
    /// - `rx` the space regex
    /// - `@return` the end position or a miss
    pub fn space(&self, pos: usize, rx: &Regex) -> Failable {
        match self.inp.get(pos..).and_then(|text| rx.find(text)) {
            Some(size) => Failable::Pass(pos + size),
            None => Failable::Miss(pos),
        }
    }

    /// **skip** matches `item` with recording sealed
    /// - `Fx` the type of `item`
    /// - `pos` the starting byte
    /// - `item` what to skip
    /// - `@return` the item's end position or a miss
    pub fn skip<Fx: FnOnce(&mut Self, usize) -> Failable>(&mut self, pos: usize, item: Fx) -> Failable {
        let token = self.rpn.open(true);
        let done = item(self, pos);
        self.rpn.close(token, true);
        done
    }

    /// **choose** reads an active seed or runs rounds while the match grows
    /// - `Ty` the called type
    /// - `pos` the byte before the head skip
    /// - `slot` the call's group in `P::GROUP`
    /// - `@return` the end after the tail skip or a miss with the records restored
    #[inline]
    pub fn choose<Ty: PatternInfo>(&mut self, pos: usize, slot: usize) -> Failable {
        let ty = const { TypeInfo::of::<Ty>() };
        let head = match (ty.trimhead, ty.space) {
            (true, Some(rx)) => match self.space(pos, rx) {
                Failable::Pass(end) => end,
                miss => return miss,
            },
            _ => pos,
        };
        let (group, place) = (&P::GROUP[slot], self.stk.len());
        let mut frames = self.stk.iter().rev().take_while(|frame| frame.head == head);
        if let Some(frame) = frames.find(|frame| frame.kind == group.kind) {
            if let Some((numb, end, hold)) = &frame.seed
                && group.list.iter().any(|item| item.casenumb == *numb)
            {
                self.rpn.attach(hold);
                return Failable::Pass(*end);
            }
            return Failable::Miss(pos);
        }
        if group.grow {
            self.stk.push(Frame { kind: group.kind, head, seed: None });
        }
        let mut fresh = 0..group.list.len();
        let mut token = self.rpn.open(false);
        let done = loop {
            let (won, end) = self.round::<Ty>(head, slot, &mut fresh);
            if group.grow && let Some((_, last, hold)) = self.stk[place].seed.take() {
                let grew = won.is_some() && end > last;
                token = self.rpn.settle(token, hold, grew);
                if !grew {
                    break Failable::Pass(last);
                }
            }
            let Some(numb) = won else { break Failable::Miss(pos) };
            if !group.grow || fresh.end == 0 {
                break Failable::Pass(end);
            }
            self.stk[place].seed = Some((numb, end, self.rpn.stash(token)));
            token = self.rpn.open(false);
        };
        if group.grow {
            self.stk.pop();
        }
        self.rpn.close(token, matches!(done, Failable::Miss(_)));
        done
    }

    /// **maybe** records whether `item` matched
    /// - `Fx` the type of `item`
    /// - `pos` the starting byte
    /// - `item` what to try
    /// - `@return` a pass at the item's end, or at `pos` if absent
    pub fn maybe<Fx: FnOnce(&mut Self, usize) -> Failable>(&mut self, pos: usize, item: Fx) -> Failable {
        let token = self.rpn.open(false);
        let (count, end) = match item(self, pos) {
            Failable::Pass(end) => (1, end),
            Failable::Miss(start) => (0, start),
        };
        self.rpn.close(token, count == 0);
        self.rpn.push(Tag::Many(count));
        Failable::Pass(end)
    }

    /// **repeat** accepts each advancing item along with its preceding separator
    /// - `Sx` the type of `sep`
    /// - `Ix` the type of `item`
    /// - `pos` the starting byte
    /// - `least` the minimum item count
    /// - `sep` what to match between items
    /// - `item` what to repeat
    /// - `@return` the end of the repetition or a miss if too few items matched
    pub fn repeat<Sx, Ix>(&mut self, pos: usize, least: usize, mut sep: Sx, mut item: Ix) -> Failable
    where
        Sx: FnMut(&mut Self, usize) -> Failable,
        Ix: FnMut(&mut Self, usize) -> Failable,
    {
        let (mut end, mut count) = (pos, 0);
        let whole = self.rpn.open(false);
        loop {
            let round = self.rpn.open(false);
            self.rpn.rewind();
            let gap = if count == 0 { Failable::Pass(end) } else { sep(self, end) };
            if let Failable::Pass(at) = gap
                && let Failable::Pass(next) = item(self, at)
                && next > end
            {
                self.rpn.close(round, false);
                end = next;
                count += 1;
            } else {
                self.rpn.close(round, true);
                break;
            }
        }
        let short = count < least;
        self.rpn.close(whole, short);
        if short {
            return Failable::Miss(pos);
        }
        self.rpn.push(Tag::Many(count));
        Failable::Pass(end)
    }

    /// **round** tries the predicted variants in order and applies the tail skip to the first match.
    /// A failed tail skip ends the round.
    /// - `Ty` the called type
    /// - `head` the byte after the head skip
    /// - `slot` the call's group in `P::GROUP`
    /// - `fresh` the untried range, after known independent misses and before any independent winner
    /// - `@return` the variant and its end on success, or `(None, head)` on a miss
    fn round<Ty: PatternInfo>(&mut self, head: usize, slot: usize, fresh: &mut Range<usize>) -> (Option<u8>, usize) {
        let (trimhead, trimtail, space) = const {
            let ty = TypeInfo::of::<Ty>();
            (ty.trimhead, ty.trimtail, ty.space)
        };
        let (inp, group) = (self.inp, &P::GROUP[slot]);
        let eats = |at: usize| space.map_or(Some(0), |rx| rx.find(inp.get(at..)?));
        // [1] byte membership
        let holds = |bits: &[u8; 32], at: usize| match inp.as_bytes().get(at) {
            Some(&byte) => bits[usize::from(byte / 8)] >> (byte % 8) & 1 == 1,
            None => *bits == [u8::MAX; 32],
        };
        // [2] seed readers
        let read = group.grow && (!trimhead || eats(head) == Some(0));
        let seed = self.stk.last().filter(|_| read)
            .and_then(|frame| frame.seed.as_ref()).map(|&(numb, end, _)| (numb, end));
        let past = seed.map(|(_, end)| end);
        let glue = past.and_then(|at| eats(at).map(|size| at + size));
        let takes = |call: &CallPredictor| {
            let Some((numb, _)) = seed else { return false };
            let list = P::GROUP[call.callslot].list;
            let next = if call.gluetrim { glue } else { past };
            list.iter().any(|var| var.casenumb == numb)
                && next.is_some_and(|at| holds(&call.nextbyte, at))
        };
        for (index, item) in group.list[..fresh.end].iter().enumerate() {
            if index < fresh.start && !item.leadself {
                continue;
            }
            let starve = read && !item.leadcall.is_empty() && !item.leadcall.iter().any(takes);
            if starve || !holds(&item.leadbyte, head) {
                continue;
            }
            let token = self.rpn.open(false);
            let done = Ty::variant::<P>(self, head, item.casenumb);
            self.rpn.close(token, matches!(done, Failable::Miss(_)));
            if let Failable::Pass(mut end) = done {
                if let (true, Some(rx)) = (trimtail, space) {
                    let Failable::Pass(tail) = self.space(end, rx) else { return (None, head) };
                    end = tail;
                }
                *fresh = if item.leadself { fresh.start.max(index + 1)..fresh.end } else { index..index };
                self.rpn.push(Tag::Case(item.casenumb));
                return (Some(item.casenumb), end);
            }
        }
        (None, head)
    }
}

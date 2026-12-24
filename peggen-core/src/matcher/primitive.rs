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

/// **Frame** a call that grows, on `Matcher::stk`; at most one per type and position
/// - `kind` its group's `GroupPredictor::kind`
/// - `head` where its variants start: past its head skip
/// - `seed` its seed once a round grew: the variant's `numb`, and where it ended, past the tail skip
/// - `hold` during a round, the stash of the seed's records, which a seed read attaches
struct Frame {
    kind: usize,
    head: usize,
    seed: Option<(u8, usize)>,
    hold: Option<RPNStash>,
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

    /// **choose** matches a call and records it, skipping space as `Ty` says, where a seed holds its own tail skip:
    /// where a call of `Ty` grows at the same place, it reads that call's seed if `slot` lists the seed's variant,
    /// else misses, as it does before that call has a seed; otherwise it grows if the group's `grow` holds, else it
    /// runs `once`
    /// - `Ty` the called type, whose `space`, `trimhead` and `trimtail` it reads at compile time
    /// - `slot` the call's group: its place in `P::GROUP`; if the tail skip after a match misses, the call misses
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
        let (head, group, call) = (self.pos, &P::GROUP[slot], self.rpn.open(false));
        // [1] the innermost call of this type growing here
        let frames = self
            .stk
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, frame)| frame.head == head);
        let found = frames
            .into_iter()
            .find(|(_, frame)| frame.kind == group.kind);
        let done = match found.map(|(place, frame)| (place, frame.seed)) {
            Some((place, Some((numb, end))))
                if group.list.iter().any(|item| item.casenumb == numb) =>
            {
                let hold = self.stk[place]
                    .hold
                    .as_ref()
                    .expect("peggen: a seed is read only during a round");
                self.rpn.attach(hold);
                self.pos = end;
                Failable::Pass
            }
            Some(_) => Failable::Miss,
            None if group.grow => self.grow::<Ty>(slot, head),
            None => match (self.once::<Ty>(slot, head, false), trimtail, space) {
                (None, _, _) => Failable::Miss,
                (Some(_), true, Some(rx)) => self.space(rx),
                (Some(_), _, _) => Failable::Pass,
            },
        };
        self.rpn.close(call, done == Failable::Miss);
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

    /// **once** records the first variant of the call's group that matches at `head`, running only those its
    /// predictors let through: `leadbyte` holds the byte at `head`; and, in a round of `grow` where the head skip eats
    /// nothing, a variant with a `leadcall` needs a seed that one of those calls lists, and the byte past that seed in
    /// the call's `nextbyte`; at the end of the input, a byte set holds the end only if it holds every byte
    /// - `Ty` the called type
    /// - `slot` the call's group, in `P::GROUP`
    /// - `head` where its variants start
    /// - `grow` whether a round of `grow` runs it; then that growth's frame is on top of `stk`
    /// - `@return` that variant's `numb`, with `pos` past it; none if none matched, with `pos` at `head`
    fn once<Ty: PatternInfo>(&mut self, slot: usize, head: usize, grow: bool) -> Option<u8> {
        let (trimhead, space) = const {
            let ty = TypeInfo::of::<Ty>();
            (ty.trimhead, ty.space)
        };
        let inp = self.inp;
        let eats = |at: usize| space.map_or(Some(0), |rx| rx.find(&inp[at..]));
        // [1] byte membership
        let holds = |bits: &[u8; 32], at: usize| match inp.as_bytes().get(at) {
            Some(&byte) => bits[usize::from(byte / 8)] >> (byte % 8) & 1 == 1,
            None => *bits == [u8::MAX; 32],
        };
        // [2] seed readers
        let read = grow && (!trimhead || eats(head) == Some(0));
        let seed = self
            .stk
            .last()
            .and_then(|frame| frame.seed)
            .filter(|_| read);
        // [3] reader's next byte
        let past = seed.map(|(_, end)| end);
        let glue = past.and_then(|at| eats(at).map(|size| at + size));
        let takes = |call: &CallPredictor| {
            let listed = |numb: u8| {
                P::GROUP[call.callslot]
                    .list
                    .iter()
                    .any(|var| var.casenumb == numb)
            };
            let next = if call.gluetrim { glue } else { past };
            seed.is_some_and(|(numb, _)| listed(numb))
                && next.is_some_and(|at| holds(&call.nextbyte, at))
        };
        for item in P::GROUP[slot].list {
            let starve = read && !item.leadcall.is_empty() && !item.leadcall.iter().any(takes);
            if starve || !holds(&item.leadbyte, head) {
                continue;
            }
            let token = self.rpn.open(false);
            let done = Ty::variant::<P>(self, item.casenumb);
            self.rpn.close(token, done == Failable::Miss);
            if done == Failable::Pass {
                self.rpn.push(Tag::Case(item.casenumb));
                return Some(item.casenumb);
            }
            self.pos = head;
        }
        None
    }

    /// **grow** grows a seed at `head`: each round stashes the last round's records, runs `once`, then the tail skip
    /// of `Ty`, and settles, so a seed ends where a call returns; it stops at the first round that misses, whose tail
    /// skip misses, or that does not end past the seed, which then goes back in
    /// - `Ty` the called type
    /// - `slot` the call's group, in `P::GROUP`
    /// - `head` where its variants start
    /// - `@return` whether round 1 matched; then `pos` is past the seed and its tail skip, which is all `rpn` keeps
    fn grow<Ty: PatternInfo>(&mut self, slot: usize, head: usize) -> Failable {
        let (trimtail, space) = const {
            let ty = TypeInfo::of::<Ty>();
            (ty.trimtail, ty.space)
        };
        let (place, kind) = (self.stk.len(), P::GROUP[slot].kind);
        self.stk.push(Frame {
            kind,
            head,
            seed: None,
            hold: None,
        });
        let mut grow = self.rpn.open(false);
        loop {
            self.stk[place].hold = Some(self.rpn.stash(grow));
            let round = self.rpn.open(false);
            let won = match (self.once::<Ty>(slot, head, true), trimtail, space) {
                (Some(numb), true, Some(rx)) => (self.space(rx) == Failable::Pass).then_some(numb),
                (won, _, _) => won,
            };
            let end = self.pos;
            let grew = won.is_some() && self.stk[place].seed.is_none_or(|(_, last)| end > last);
            let hold = self.stk[place]
                .hold
                .take()
                .expect("peggen: a round holds its stash");
            grow = self.rpn.settle(round, hold, grew);
            self.pos = head;
            match won {
                Some(numb) if grew => self.stk[place].seed = Some((numb, end)),
                _ => break,
            }
        }
        let frame = self.stk.pop().expect("peggen: `grow` pushed its frame");
        self.rpn.close(grow, frame.seed.is_none());
        match frame.seed {
            Some((_, end)) => {
                self.pos = end;
                Failable::Pass
            }
            None => Failable::Miss,
        }
    }
}

use crate::ix::{ErrorKind, ErrorMsg, Failable, GrowthTail, Memo, RepeatTail, TIx, Tag, VIx};
use crate::reach::{Analyzed, direct};
use crate::rpn::{Checkpoint, RPNList};
use crate::stk::CallStack;
use crate::{Assembler, Match, Regex};
use alloc::vec::Vec;

/// A call is stored only if running it again would cost more than this, in terminals, repetitions and calls.
/// `memo-all` stores every call; `memo-off` none, and looks none up.
const THRESHOLD: usize = if cfg!(feature = "memo-off") {
    usize::MAX
} else if cfg!(feature = "memo-all") {
    0
} else {
    16
};

/// **Layout** where `repeat` puts its tags (docs/ARCH_RPN_LIST.md Tags).
/// * `Within` not leading: `Open`, the items last to first, then `Many`.
/// * `Before` leading, its item cannot read a seed: `Open`, then the items last to first; no `Many`, and nothing
///   at all if no item matched.
/// * `Behind` leading, its item can read a seed: the first item, `Open`, then the others last to first; no `Many`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Within,
    Before,
    Behind,
}

/// **Round** how one round of a growth ended.
/// * `Grows` a variant matched: the `#[parse]` variant tried, and the variant whose `Case` tag to push.
/// * `Stops` no variant matched, or one reused from an earlier round did: the growth ends.
/// * `Fails` a `Failure` that no `#[error]` variant recovered.
enum Round {
    Grows(VIx, VIx),
    Stops,
    Fails,
}

/// **Matcher** phase 1 state: the atoms that generated variant code calls.
/// * `inp` the input given to `new`.
/// * `pos` how many bytes of `inp` are matched.
/// * `err` the messages, in recording order.
/// * `rpn` the tags so far, in RPN.
/// * `ckp` where the next tag goes.
/// * `stk` the running group calls.
/// * `mem` the memo.
pub struct Matcher<'a> {
    inp: &'a str,
    pos: usize,
    err: Vec<ErrorMsg<'a>>,
    rpn: RPNList<Tag<'a>>,
    ckp: Checkpoint,
    stk: CallStack,
    mem: Memo<'a>,
}

impl<'a> Matcher<'a> {
    /// Starts at the front of `input` with no tags, no messages, no running call and an empty memo.
    pub fn new(input: &'a str) -> Self {
        let (err, rpn, stk, mem) = (Vec::new(), RPNList::new(), CallStack::default(), Memo::default());
        Matcher { inp: input, pos: 0, err, rpn, ckp: Checkpoint::default(), stk, mem }
    }

    /// Ends phase 1. `Success` with no input left: replays each `Hole`, `Tail` and `Grow` into a fresh list read in
    /// its place (a `Tail`'s steps each in front of the last), dropping their messages, then `Ok` with an
    /// `Assembler` over the tags, and messages. Else `Err` with messages, plus a `Fatal` "parsing stops here" over
    /// the input left. Panics if a replay fails. Caller obligation: `done` is what the last element returned.
    pub fn end(mut self, done: Failable) -> Result<(Assembler<'a>, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
        if done != Failable::Success || self.pos != self.inp.len() {
            let span = &self.inp[self.pos..];
            self.err.push(ErrorMsg { span, kind: ErrorKind::Fatal, text: "parsing stops here" });
            return Err(self.err);
        }
        if !self.mem.hit {
            return Ok((Assembler::new(self.rpn), self.err));
        }
        let (mut out, mut front) = (RPNList::new(), Checkpoint::default());
        let mut stack = Vec::from([core::mem::replace(&mut self.rpn, RPNList::new()).finalize()]);
        while let Some(read) = stack.last_mut() {
            let Some(tag) = read.next() else {
                stack.pop();
                continue;
            };
            let err = self.err.len();
            (self.rpn, self.ckp) = (RPNList::new(), Checkpoint::default());
            let fine = match tag {
                Tag::Hole(call, pos) => {
                    self.pos = pos;
                    call(&mut self) == Failable::Success
                }
                Tag::Tail(sep, item, pos, size) => {
                    let (mut step, mut fine) = (Checkpoint::default(), true);
                    self.pos = pos;
                    for _ in 0..size {
                        self.ckp = step;
                        fine &= sep(&mut self) == Failable::Success && item(&mut self) == Failable::Success;
                        step = self.rpn.ckpt(step);
                    }
                    fine
                }
                Tag::Grow(grow, start, var, end, size) => grow(&mut self, start, var, end, size) == Failable::Success,
                tag => {
                    let mut at = front;
                    out.push(tag, &mut at);
                    front = out.ckpt(front);
                    continue;
                }
            };
            assert!(fine, "peggen: a memoized match failed again");
            self.err.truncate(err);
            stack.push(core::mem::replace(&mut self.rpn, RPNList::new()).finalize());
        }
        Ok((Assembler::new(out), self.err))
    }

    /// Records a message of `kind` over the input from the start of the innermost running group call, or from the
    /// front if none runs, to the current position. An `#[error]` variant calls it last, so it covers what it ate.
    pub fn message(&mut self, kind: ErrorKind, text: &'static str) {
        let from = self.stk.top().map_or(0, |top| top.0);
        self.err.push(ErrorMsg { span: &self.inp[from..self.pos], kind, text });
    }

    /// Eats `lit` at the front, counting 1 on the running call. `Mismatch` if the input does not start with it.
    pub fn literal(&mut self, lit: &str) -> Failable {
        self.stk.count(1);
        if !self.inp[self.pos..].starts_with(lit) {
            return Failable::Mismatch;
        }
        self.pos += lit.len();
        Failable::Success
    }

    /// Eats what `rx` matches at the front, counting 1, and pushes `Text`. `Mismatch` if nothing matches there.
    pub fn regex(&mut self, rx: &Regex) -> Failable {
        self.stk.count(1);
        let Some(end) = rx.find(&self.inp[self.pos..]) else {
            return Failable::Mismatch;
        };
        let text = &self.inp[self.pos..self.pos + end];
        self.rpn.push(Tag::Text(text), &mut self.ckp);
        self.pos += end;
        Failable::Success
    }

    /// Eats the spaces `rx` matches at the front; pushes nothing; never misses.
    pub fn skip(&mut self, rx: &Regex) {
        if let Some(end) = rx.find(&self.inp[self.pos..]) {
            self.pos += end;
        }
    }

    /// Matches at most `max` items, `sep` before each but the first, as `layout` says (docs/ARCH_RPN_LIST.md); an
    /// item that misses or eats nothing is rolled back and ends them. Past the first item, a stored tail that fits
    /// replaces the rest, as one `Tail` tag; a run that `max` did not cut stores its tails after items costing over
    /// `THRESHOLD`. Returns the state and the count; `Failure` passes on; `Mismatch`, rolled back, below `min`.
    /// Caller obligation: a leading one's count goes to `many` at its unit's end.
    /// SADDLER: SHAME(TALLFUNC)
    pub fn repeat(
        &mut self, min: usize, max: usize,
        sep: fn(&mut Self) -> Failable,
        item: fn(&mut Self) -> Failable,
        layout: Layout,
    ) -> (Failable, usize) {
        self.stk.count(1);
        let (pos, err, start) = self.snapshot();
        if layout != Layout::Behind {
            self.rpn.push(Tag::Open, &mut self.ckp);
        }
        let key = (item as usize, sep as usize);
        let (mut front, mut end, mut cut, mut count) = (self.ckp, None, false, 0);
        let (mut ends, mut marks, mut since) = (Vec::new(), Vec::new(), self.stk.top().map_or(0, |top| top.5));
        loop {
            if count == max {
                cut = true;
                break;
            }
            let found = (count > 0).then(|| self.mem.rep.get(&(key.0, key.1, self.pos))).flatten();
            if let Some(tail) = found.filter(|tail| tail.cnt <= max - count) {
                let (cnt, last, msg) = (tail.cnt, tail.end, tail.msg.clone());
                self.err.extend_from_slice(&self.mem.msg[msg]);
                if cnt > 0 {
                    let mut at = front;
                    self.rpn.push(Tag::Tail(sep, item, self.pos, cnt), &mut at);
                    end = end.or(Some(at));
                    self.mem.hit = true;
                }
                (self.pos, count) = (last, count + cnt);
                break;
            }
            let (at, mark) = (self.pos, self.err.len());
            self.ckp = front;
            let step = match count > 0 {
                true => match sep(self) {
                    Failable::Success => item(self),
                    other => other,
                },
                false => item(self),
            };
            match step {
                Failable::Success if self.pos > at => {
                    count += 1;
                    ends.push(self.pos);
                    if layout == Layout::Behind && count == 1 {
                        self.rpn.push(Tag::Open, &mut self.ckp);
                        front = self.ckp;
                    } else {
                        let next = self.rpn.ckpt(front);
                        end = end.or((next != front).then_some(self.ckp));
                        front = next;
                    }
                    let cost = self.stk.top().map_or(0, |top| top.5);
                    if cost - since > THRESHOLD {
                        marks.push((count, self.err.len()));
                        since = cost;
                    }
                }
                Failable::Success | Failable::Mismatch => {
                    self.rollback(at, mark, front);
                    break;
                }
                Failable::Failure => return (Failable::Failure, count),
            }
        }
        if let (false, Some(&(_, first))) = (cut, marks.first()) {
            let base = self.mem.msg.len();
            self.mem.msg.extend_from_slice(&self.err[first..]);
            for &(at, msg) in &marks {
                let tail = RepeatTail { end: self.pos, cnt: count - at, msg: base + msg - first..self.mem.msg.len() };
                self.mem.rep.insert((key.0, key.1, ends[at - 1]), tail);
            }
        }
        if count < min || (count == 0 && layout != Layout::Within) {
            self.rollback(pos, err, start);
            return (if count < min { Failable::Mismatch } else { Failable::Success }, 0);
        }
        self.ckp = end.unwrap_or(front);
        if layout == Layout::Within {
            self.rpn.push(Tag::Many(count), &mut self.ckp);
        }
        (Failable::Success, count)
    }

    /// Matches `item` once, or rolls it back if it misses or eats nothing; pushes `Many` after it unless `lead`.
    /// Returns the state and the count; `Failure` passes on. Caller obligation: as `repeat`'s, when `lead`.
    pub fn maybe(&mut self, item: impl FnOnce(&mut Self) -> Failable, lead: bool) -> (Failable, usize) {
        self.stk.count(1);
        let (pos, err, start) = self.snapshot();
        let count = match item(self) {
            Failable::Success if self.pos > pos => 1,
            Failable::Failure => return (Failable::Failure, 0),
            _ => {
                self.rollback(pos, err, start);
                0
            }
        };
        if !lead {
            self.rpn.push(Tag::Many(count), &mut self.ckp);
        }
        (Failable::Success, count)
    }

    /// Pushes `Many(count)`: a leading `?`, `*` or `+`'s count, at its unit's end.
    pub fn many(&mut self, count: usize) {
        self.rpn.push(Tag::Many(count), &mut self.ckp);
    }

    /// Calls `Ty`'s variants in `SET`; `0`: all but `Ty::ERROR`. `CallStack::trypush` gives `Mismatch`, a running
    /// seed read in place, or a new call. Called by another call and with no running call below it that it reaches
    /// (`CallStack::reach`), it may be in the memo. Else it grows in rounds (`round`): a round's first match, or a
    /// `Failure`'s first matching `#[error]` variant, replaces a shorter seed; unmarked variants run once. A `direct`
    /// growth with no running call it reaches stops at a stored growth tail, pushing `Grow`, and stores its tails
    /// every `THRESHOLD` (`stash`). Unrecovered `Failure` escalates from where it failed.
    /// SADDLER: SHAME(TALLFUNC)
    pub fn choose<Ty: Match, const SET: u128>(&mut self) -> Failable {
        let (typ, set, keep, line) = const {
            let every = if Ty::VNAME.is_empty() { 0 } else { u128::MAX >> (128 - Ty::VNAME.len()) };
            let set = if SET == 0 { every & !Ty::ERROR } else { SET };
            let keep = <Ty as Analyzed>::MARKS & set;
            (TIx::of(Ty::TITLE), set, keep, direct(Ty::NODE.get(), set, keep))
        };
        let (pos, mark, start) = self.snapshot();
        let root = self.stk.top().is_none();
        let entered = self.stk.trypush(typ, set, pos, mark, start);
        self.stk.count(1);
        match entered {
            Err(()) => return Failable::Mismatch,
            Ok(Some(end)) => {
                self.pos = end;
                return Failable::Success;
            }
            Ok(None) => {}
        }
        let free = THRESHOLD != usize::MAX && !root && !self.stk.reach::<Ty>(set);
        if let Some((out, end, msg)) = free.then(|| self.mem.tab.get(&(typ, set, pos))).flatten().cloned() {
            self.err.extend_from_slice(&self.mem.msg[msg]);
            self.stk.pop(true);
            if out == Failable::Success {
                self.rpn.push(Tag::Hole(Self::choose::<Ty, SET>, pos), &mut self.ckp);
                self.mem.hit = true;
            }
            self.pos = end;
            return out;
        }
        let (mut reuse, mut seeded, mut last, mut rounds) = ([0u128; 2], false, VIx(0), 0);
        let (mut marks, mut since) = (Vec::new(), self.stk.top().map_or(0, |top| top.5));
        let fail = loop {
            let (_, end, _, _, hits, _) = self.stk.top().expect("peggen: `choose` lost its call");
            match self.round::<Ty>(set, keep, &mut reuse) {
                Round::Grows(vix, tag) if self.pos > end || !seeded => {
                    self.rpn.push(Tag::Case(tag), &mut self.ckp);
                    self.stk.seed(vix, self.pos, self.err.len(), self.ckp);
                    (seeded, last, rounds) = (true, vix, rounds + 1);
                    let (_, _, _, _, hit, cost) = self.stk.top().expect("peggen: `choose` lost its call");
                    if hit == hits {
                        break false;
                    }
                    if !(free && line) {
                        continue;
                    }
                    if let Some(tail) = self.mem.grw.get(&(typ, set, self.pos)) {
                        let (var, close, size, msg) = (tail.var, tail.end, tail.cnt, tail.msg.clone());
                        self.err.extend_from_slice(&self.mem.msg[msg]);
                        if size > 0 {
                            let grow = Tag::Grow(Self::grow::<Ty, SET>, pos, vix, self.pos, size);
                            self.rpn.push(grow, &mut self.ckp);
                            self.stk.seed(var, close, self.err.len(), self.ckp);
                            (self.mem.hit, last, rounds) = (true, var, rounds + size);
                        }
                        break false;
                    }
                    if cost - since > THRESHOLD {
                        marks.push((self.pos, rounds, self.err.len()));
                        since = cost;
                    }
                }
                Round::Fails => break true,
                Round::Grows(..) | Round::Stops => break false,
            }
        };
        let store = free && self.stk.top().is_some_and(|top| top.5 > THRESHOLD);
        let (end, err, rpn) = self.stk.pop(store);
        let out = match (fail, seeded) {
            (true, _) => Failable::Failure,
            (false, true) => Failable::Success,
            (false, false) => Failable::Mismatch,
        };
        if !fail {
            self.rollback(end, err, rpn);
        }
        if free && line && !fail && !marks.is_empty() {
            self.stash((typ, set), &marks, last, self.pos, rounds);
        }
        if store {
            let base = self.mem.msg.len();
            self.mem.msg.extend_from_slice(&self.err[mark..]);
            self.mem.tab.insert((typ, set, pos), (out, self.pos, base..self.mem.msg.len()));
        }
        out
    }

    /// Replays a stored growth tail of `Ty` in group `SET`: seeds `Ty` at `start` with the seed `var` ending at
    /// `end`, then runs `size` rounds of its marked variants. Panics if a round does not grow, or the stack is not
    /// empty. Caller obligation: `Matcher::end` calls it through a `Grow` tag, with a fresh list.
    fn grow<Ty: Match, const SET: u128>(&mut self, start: usize, var: VIx, end: usize, size: usize) -> Failable {
        let (typ, set, keep) = const {
            let every = if Ty::VNAME.is_empty() { 0 } else { u128::MAX >> (128 - Ty::VNAME.len()) };
            let set = if SET == 0 { every & !Ty::ERROR } else { SET };
            (TIx::of(Ty::TITLE), set, <Ty as Analyzed>::MARKS & set)
        };
        assert!(self.stk.top().is_none(), "peggen: a stored growth replays only with no running call");
        let (mark, at) = (self.err.len(), self.ckp);
        assert!(self.stk.trypush(typ, set, start, mark, at) == Ok(None), "peggen: a stored growth found its call");
        self.stk.seed(var, end, mark, at);
        let mut reuse = [0u128; 2];
        for _ in 0..size {
            let (_, end, _, _, _, _) = self.stk.top().expect("peggen: `grow` lost its call");
            match self.round::<Ty>(keep, keep, &mut reuse) {
                Round::Grows(vix, tag) if self.pos > end => {
                    self.rpn.push(Tag::Case(tag), &mut self.ckp);
                    self.stk.seed(vix, self.pos, self.err.len(), self.ckp);
                }
                _ => panic!("peggen: a stored growth failed again"),
            }
        }
        let (end, err, rpn) = self.stk.pop(false);
        self.rollback(end, err, rpn);
        Failable::Success
    }

    /// One round of the top's growth: tries `set`'s variants from the top's start on its seed, in order, with the
    /// `#[error]` step; skips the unmarked ones (outside `keep`) that missed before, in `reuse[0]`, and stops at
    /// those that matched before, in `reuse[1]`, recording both.
    fn round<Ty: Match>(&mut self, set: u128, keep: u128, reuse: &mut [u128; 2]) -> Round {
        let (pos, _, err, at, _, _) = self.stk.top().expect("peggen: `round` without a running call");
        let mut rest = set & !reuse[0];
        while rest != 0 {
            let bit = rest & rest.wrapping_neg();
            rest ^= bit;
            if reuse[1] & bit != 0 {
                return Round::Stops;
            }
            let vix = VIx(bit.trailing_zeros() as u16);
            self.rollback(pos, err, at);
            let found = match Ty::variant(self, vix) {
                Failable::Success => Some(vix),
                Failable::Mismatch => None,
                Failable::Failure => {
                    let after = Ty::ERROR.checked_shr(vix.0 as u32 + 1).unwrap_or(0);
                    let mut fixes = (vix.0 + 1..vix.0 + 1 + (!after).trailing_zeros() as u16).map(VIx);
                    let (fail, kept) = (self.pos, self.err.split_off(err));
                    let fix = fixes.find(|&fix| {
                        self.rollback(pos, err, at);
                        Ty::variant(self, fix) == Failable::Success
                    });
                    if fix.is_none() {
                        self.err.truncate(err);
                        self.err.extend(kept);
                        self.pos = fail;
                        return Round::Fails;
                    }
                    fix
                }
            };
            if keep & bit == 0 {
                reuse[found.is_some() as usize] |= bit;
            }
            if let Some(tag) = found {
                return Round::Grows(vix, tag);
            }
        }
        Round::Stops
    }

    /// Stores a direct growth's tails: per mark `(end, rounds, messages)` taken during the growth, the rest up to its
    /// last seed `var` ending at `last`, after `total` rounds; copies the messages after the first mark once.
    fn stash(&mut self, key: (TIx, u128), marks: &[(usize, usize, usize)], var: VIx, last: usize, total: usize) {
        let (first, base) = (marks.first().map_or(self.err.len(), |mark| mark.2), self.mem.msg.len());
        self.mem.msg.extend_from_slice(&self.err[first..]);
        for &(end, rounds, msg) in marks {
            let tail = GrowthTail { var, end: last, cnt: total - rounds, msg: base + msg - first..self.mem.msg.len() };
            self.mem.grw.insert((key.0, key.1, end), tail);
        }
    }

    /// The position, message count and current checkpoint.
    fn snapshot(&self) -> (usize, usize, Checkpoint) {
        (self.pos, self.err.len(), self.ckp)
    }

    /// Back to `pos` with `err` messages, the tags undone to `rpn`, which becomes the current checkpoint. Panics if
    /// `err` is past the messages. Caller obligation: `rpn` is valid, which fulfills `RPNList::undo`'s.
    fn rollback(&mut self, pos: usize, err: usize, rpn: Checkpoint) {
        assert!(err <= self.err.len(), "peggen: `rollback` got more messages than are recorded");
        self.rpn.undo(rpn);
        self.err.truncate(err);
        (self.pos, self.ckp) = (pos, rpn);
    }
}

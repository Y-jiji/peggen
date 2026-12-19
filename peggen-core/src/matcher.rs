use crate::ix::{ErrorKind, ErrorMsg, Failable, Tag, VIx};
use crate::memo::Memo;
use crate::rpn::{Checkpoint, RPNList};
use crate::stk::CallStack;
use crate::{Assembler, MatchGroup, MatchType, Regex};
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
/// * `Doubt` a variant of a level the match jumped over did not mismatch on the seed: a skipped one may match.
enum Round {
    Grows(VIx, VIx),
    Stops,
    Fails,
    Doubt,
}

/// **Replay** what a `Tail` or `Grow` tag runs again, kept apart so tags stay small.
/// * `Tail` separator, item, start and item count.
/// * `Grow` the growth, its start, the seed's variant and end, and the round count.
#[derive(Clone, Copy)]
enum Replay<'a> {
    Tail(fn(&mut Matcher<'a>) -> Failable, fn(&mut Matcher<'a>) -> Failable, usize, usize),
    Grow(fn(&mut Matcher<'a>, usize, VIx, usize, usize) -> Failable, usize, VIx, usize, usize),
}

/// **Matcher** phase 1 state: the atoms that generated variant code calls.
/// * `inp` the input given to `new`.
/// * `pos` how many bytes of `inp` are matched.
/// * `err` the messages, in recording order.
/// * `rpn` the tags so far, in RPN.
/// * `ckp` where the next tag goes.
/// * `stk` the running group calls.
/// * `mem` the memo.
/// * `hit` whether a `Hole`, `Tail` or `Grow` tag was pushed, so `end` replays.
/// * `spc` the last `skip`: its regex's address, start and end; a `skip` of that regex there ends there again.
/// * `org` the start of the innermost running call with no stack entry (`flat`), or 0 if none runs.
/// * `rpl` what each `Tail` and `Grow` tag runs again, at the place the tag holds.
pub struct Matcher<'a> {
    inp: &'a str,
    pos: usize,
    err: Vec<ErrorMsg<'a>>,
    rpn: RPNList<Tag<'a>>,
    ckp: Checkpoint,
    stk: CallStack,
    mem: Memo<'a>,
    hit: bool,
    spc: (usize, usize, usize),
    org: usize,
    rpl: Vec<Replay<'a>>,
}

impl<'a> Matcher<'a> {
    /// Starts at the front of `input` with no tags, no messages, no running call and an empty memo.
    pub(crate) fn new(input: &'a str) -> Self {
        let (err, rpn, stk, mem) = (Vec::new(), RPNList::new(), CallStack::default(), Memo::default());
        let spc = (0, usize::MAX, 0);
        let rpl = Vec::new();
        Matcher { inp: input, pos: 0, err, rpn, ckp: Checkpoint::default(), stk, mem, hit: false, spc, org: 0, rpl }
    }

    /// Ends phase 1. `Success` with no input left: replays each `Hole`, `Tail` and `Grow` into a fresh list read in
    /// its place (a `Tail`'s steps each in front of the last), dropping their messages, then `Ok` with an
    /// `Assembler` over the tags, and messages. Else `Err` with messages, plus a `Fatal` "parsing stops here" over
    /// the input left. Panics if a replay fails. Caller obligation: `done` is what the last element returned.
    pub(crate) fn end(mut self, done: Failable) -> Result<(Assembler<'a>, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
        if done != Failable::Success || self.pos != self.inp.len() {
            let span = &self.inp[self.pos..];
            self.err.push(ErrorMsg { span, kind: ErrorKind::Fatal, text: "parsing stops here" });
            return Err(self.err);
        }
        let mut read = core::mem::replace(&mut self.rpn, RPNList::new()).splicer();
        while let Some(tag) = read.next().filter(|_| self.hit) {
            if !matches!(tag, Tag::Hole(..) | Tag::Tail(..) | Tag::Grow(..)) {
                continue;
            }
            let err = self.err.len();
            (self.rpn, self.ckp) = (RPNList::new(), Checkpoint::default());
            let fine = match tag {
                Tag::Hole(call, pos) => {
                    self.pos = pos;
                    call(&mut self) == Failable::Success
                }
                Tag::Tail(at) | Tag::Grow(at) => match self.rpl[at] {
                    Replay::Tail(sep, item, pos, size) => {
                        let (mut step, mut fine) = (Checkpoint::default(), true);
                        self.pos = pos;
                        for _ in 0..size {
                            self.ckp = step;
                            fine &= sep(&mut self) == Failable::Success && item(&mut self) == Failable::Success;
                            step = self.rpn.ckpt(step);
                        }
                        fine
                    }
                    Replay::Grow(grow, start, var, end, size) => {
                        grow(&mut self, start, var, end, size) == Failable::Success
                    }
                },
                _ => unreachable!("peggen: only `Hole`, `Tail` and `Grow` replay"),
            };
            assert!(fine, "peggen: a memoized match failed again");
            self.err.truncate(err);
            read.splice(core::mem::replace(&mut self.rpn, RPNList::new()));
        }
        let read = read.finalize();
        Ok((Assembler::new(read), self.err))
    }

    /// Records a message of `kind` over the input from the start of the innermost running group call, or from the
    /// front if none runs, to the current position. An `#[error]` variant calls it last, so it covers what it ate.
    pub fn message(&mut self, kind: ErrorKind, text: &'static str) {
        let from = self.stk.top().map_or(0, |top| top.0).max(self.org);
        self.err.push(ErrorMsg { span: &self.inp[from..self.pos], kind, text });
    }

    /// Eats `lit` at the front, counting 1 on the running call. `Mismatch` if the input does not start with it.
    #[inline]
    pub fn literal(&mut self, lit: &str) -> Failable {
        self.stk.count(1);
        if !self.inp.as_bytes()[self.pos..].starts_with(lit.as_bytes()) {
            return Failable::Mismatch;
        }
        self.pos += lit.len();
        Failable::Success
    }

    /// Eats what `rx` matches at the front, counting 1, and pushes `Text`. `Mismatch` if nothing matches there.
    #[inline]
    pub fn regex(&mut self, rx: &Regex) -> Failable {
        self.stk.count(1);
        let Some(end) = rx.find(&self.inp.as_bytes()[self.pos..]) else {
            return Failable::Mismatch;
        };
        let text = &self.inp[self.pos..self.pos + end];
        self.rpn.push(Tag::Text(text), &mut self.ckp);
        self.pos += end;
        Failable::Success
    }

    /// Eats the spaces `rx` matches at the front; pushes nothing; never misses.
    #[inline]
    pub fn skip(&mut self, rx: &Regex) {
        let (key, start) = (rx as *const Regex as usize, self.pos);
        if self.spc.0 == key && self.spc.1 == start {
            self.pos = self.spc.2;
            return;
        }
        if let Some(end) = rx.seek(&self.inp.as_bytes()[start..]) {
            self.pos += end;
        }
        self.spc = (key, start, self.pos);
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
        let (mut marks, mut since) = (Vec::new(), self.stk.top().map_or(0, |top| top.5));
        loop {
            if count == max {
                cut = true;
                break;
            }
            let found = if count > 0 { self.mem.tail((key.0, key.1, self.pos)) } else { None };
            if let Some((last, cnt, msgs)) = found.filter(|found| found.1 <= max - count) {
                self.err.extend_from_slice(msgs);
                if cnt > 0 {
                    let mut at = front;
                    self.rpl.push(Replay::Tail(sep, item, self.pos, cnt));
                    self.rpn.push(Tag::Tail(self.rpl.len() - 1), &mut at);
                    end = end.or(Some(at));
                    self.hit = true;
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
                        marks.push((self.pos, count, self.err.len()));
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
        if !cut {
            self.mem.tails(key, self.pos, count, &marks, &self.err);
        }
        if count < min || (count == 0 && layout != Layout::Within) {
            self.rollback(pos, err, start);
            return (if count < min { Failable::Mismatch } else { Failable::Success }, 0);
        }
        self.ckp = end.map_or(front, |end| self.rpn.renew(end));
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

    /// Matches `item`, then rolls it back unless it returned `Failure`, which passes on: `Success` if it matched and
    /// `want`, or missed and not `want`, else `Mismatch`. Eats nothing and pushes nothing.
    pub fn look(&mut self, item: impl FnOnce(&mut Self) -> Failable, want: bool) -> Failable {
        self.stk.count(1);
        let (pos, err, start) = self.snapshot();
        let found = match item(self) {
            Failable::Success => true,
            Failable::Mismatch => false,
            Failable::Failure => return Failable::Failure,
        };
        self.rollback(pos, err, start);
        if found == want { Failable::Success } else { Failable::Mismatch }
    }

    /// Pushes `Many(count)`: a leading `?`, `*` or `+`'s count, at its unit's end.
    pub fn many(&mut self, count: usize) {
        self.rpn.push(Tag::Many(count), &mut self.ckp);
    }

    /// Calls `Ty`'s variants in `SET` (`0`: the `#[parse]` ones), as docs/ARCH.md's chapters say: `Mismatch` at a
    /// byte outside their FIRST set; else a running seed read in place, a memo hit, or growth rounds (`round`) over
    /// the variants whose FIRST set holds the byte. Unrecovered `Failure` escalates. Fails to compile unless
    /// `MatchGroup::GROUP` does, as `trypush` requires.
    /// SADDLER: SHAME(TALLFUNC)
    pub fn choose<Ty: MatchType, const SET: u128>(&mut self) -> Failable {
        let (typ, set, keep, line) = const {
            let (set, keep) = (<Ty as MatchGroup<SET>>::GROUP, <Ty as MatchGroup<SET>>::GROWTH.keep);
            (<Ty as MatchGroup<0>>::TYPEANALYSIS.ident, set, keep, <Ty as MatchGroup<SET>>::GROWTH.line)
        };
        let lower = const { <Ty as MatchGroup<SET>>::GROWTH.skip };
        let (pos, mark, start) = self.snapshot();
        let first: &[u128; 256] = const { &{ <Ty as MatchGroup<0>>::TYPEANALYSIS.first } };
        let live = self.inp.as_bytes().get(pos).map_or(set, |&byte| first[usize::from(byte)] & set);
        if live == 0 {
            return Failable::Mismatch;
        }
        if const { !<Ty as MatchGroup<SET>>::LEFTREC } && self.stk.top().is_some() {
            return self.flat::<Ty, SET>(live, (pos, mark, start));
        }
        let root = self.stk.top().is_none();
        let entered = self.stk.trypush::<Ty>(set, pos, mark, start);
        self.stk.count(1);
        match entered {
            Err(()) => return Failable::Mismatch,
            Ok(Some(end)) => {
                self.pos = end;
                return Failable::Success;
            }
            Ok(None) => {}
        }
        let mut free = None;
        let found = self.mem.stored(typ, pos) && self.free::<Ty>(root, set, &mut free);
        if let Some((out, end, msgs)) = if found { self.mem.call((typ, set, pos)) } else { None } {
            self.err.extend_from_slice(msgs);
            self.stk.pop(true);
            if out == Failable::Success {
                self.rpn.push(Tag::Hole(Self::choose::<Ty, SET>, pos), &mut self.ckp);
                self.hit = true;
            }
            self.pos = end;
            return out;
        }
        if keep == 0 {
            let out = match self.round::<Ty>(live, keep, &mut [0u128; 2], (0, 0, 0), None) {
                Round::Grows(_, tag) => {
                    self.rpn.push(Tag::Case(tag), &mut self.ckp);
                    Failable::Success
                }
                Round::Fails => Failable::Failure,
                Round::Stops | Round::Doubt => Failable::Mismatch,
            };
            let store = self.stk.top().is_some_and(|top| top.5 > THRESHOLD)
                && self.free::<Ty>(root, set, &mut free)
                && self.mem.again((typ, set, pos));
            self.stk.pop(store);
            if out == Failable::Mismatch {
                self.rollback(pos, mark, start);
            }
            if store {
                self.mem.keep((typ, set, pos), out, self.pos, &self.err[mark..]);
            }
            return out;
        }
        let (mut reuse, mut seeded, mut last, mut rounds) = ([0u128; 2], false, VIx::low(1), 0);
        let (mut marks, mut since) = (Vec::new(), self.stk.top().map_or(0, |top| top.5));
        let calm = self.settled::<Ty>(pos);
        let mut skip = if calm { lower } else { (0, 0, 0) };
        let fail = loop {
            let (_, end, _, _, hits, _) = self.stk.top().expect("peggen: `choose` lost its call");
            let round = self.round::<Ty>(live, keep, &mut reuse, skip, (seeded && calm).then_some(last));
            let doubt = match &round {
                Round::Doubt | Round::Fails => true,
                Round::Grows(..) => self.pos <= end,
                Round::Stops => false,
            };
            if skip.0 != 0 && doubt {
                self.rollback(pos, mark, start);
                self.stk.pop(false);
                let again = self.stk.trypush::<Ty>(set, pos, mark, start);
                assert!(again == Ok(None), "peggen: a restarted call found a running one");
                (reuse, seeded, last, rounds, skip) = ([0u128; 2], false, VIx::low(1), 0, (0, 0, 0));
                (marks, since) = (Vec::new(), self.stk.top().map_or(0, |top| top.5));
                continue;
            }
            match round {
                Round::Grows(vix, tag) if self.pos > end || !seeded => {
                    self.rpn.push(Tag::Case(tag), &mut self.ckp);
                    self.stk.seed(vix, self.pos, self.err.len(), self.ckp);
                    (seeded, last, rounds) = (true, vix, rounds + 1);
                    let (_, _, _, _, hit, cost) = self.stk.top().expect("peggen: `choose` lost its call");
                    if hit == hits {
                        break false;
                    }
                    if !line || !self.free::<Ty>(root, set, &mut free) {
                        continue;
                    }
                    if let Some((var, close, size, msgs)) = self.mem.growth((typ, set, self.pos)) {
                        self.err.extend_from_slice(msgs);
                        if size > 0 {
                            self.rpl.push(Replay::Grow(Self::grow::<Ty, SET>, pos, vix, self.pos, size));
                            self.rpn.push(Tag::Grow(self.rpl.len() - 1), &mut self.ckp);
                            self.stk.seed(var, close, self.err.len(), self.ckp);
                            (self.hit, last, rounds) = (true, var, rounds + size);
                        }
                        break false;
                    }
                    if cost - since > THRESHOLD {
                        marks.push((self.pos, rounds, self.err.len()));
                        since = cost;
                    }
                }
                Round::Fails => break true,
                Round::Grows(..) | Round::Stops | Round::Doubt => break false,
            }
        };
        let store = self.stk.top().is_some_and(|top| top.5 > THRESHOLD)
            && self.free::<Ty>(root, set, &mut free)
            && self.mem.again((typ, set, pos));
        let (end, err, rpn) = self.stk.pop(store);
        let out = match (fail, seeded) {
            (true, _) => Failable::Failure,
            (false, true) => Failable::Success,
            (false, false) => Failable::Mismatch,
        };
        if !fail {
            self.rollback(end, err, rpn);
        }
        if !fail && !marks.is_empty() {
            self.mem.growths((typ, set), (last, self.pos), rounds, &marks, &self.err);
        }
        if store {
            self.mem.keep((typ, set, pos), out, self.pos, &self.err[mark..]);
        }
        out
    }

    /// Replays a stored growth tail of `Ty` in group `SET`: seeds `Ty` at `start` with the seed `var` ending at
    /// `end`, then runs `size` rounds of its marked variants. Panics if a round does not grow, or the stack is not
    /// empty. Caller obligation: `Matcher::end` calls it through a `Grow` tag, with a fresh list.
    fn grow<Ty: MatchType, const SET: u128>(&mut self, start: usize, var: VIx, end: usize, size: usize) -> Failable {
        let (set, keep) = const { (<Ty as MatchGroup<SET>>::GROUP, <Ty as MatchGroup<SET>>::GROWTH.keep) };
        assert!(self.stk.top().is_none(), "peggen: a stored growth replays only with no running call");
        let (mark, at) = (self.err.len(), self.ckp);
        assert!(self.stk.trypush::<Ty>(set, start, mark, at) == Ok(None), "peggen: a stored growth found its call");
        self.stk.seed(var, end, mark, at);
        let (mut reuse, calm, mut last) = ([0u128; 2], self.settled::<Ty>(start), var);
        for _ in 0..size {
            let (_, end, _, _, _, _) = self.stk.top().expect("peggen: `grow` lost its call");
            match self.round::<Ty>(keep, keep, &mut reuse, (0, 0, 0), calm.then_some(last)) {
                Round::Grows(vix, tag) if self.pos > end => {
                    self.rpn.push(Tag::Case(tag), &mut self.ckp);
                    self.stk.seed(vix, self.pos, self.err.len(), self.ckp);
                    last = vix;
                }
                _ => panic!("peggen: a stored growth failed again"),
            }
        }
        let (end, err, rpn) = self.stk.pop(false);
        self.rollback(end, err, rpn);
        Failable::Success
    }

    /// `choose` for `Ty@SET` that cannot left-recurse (`MatchGroup::LEFTREC`), at variants `live`, from `back`'s
    /// place, message count and checkpoint: reads a running seed as `CallStack::seek` says, else runs with no stack
    /// entry; `org` holds its start. The top's `varcnt` takes its cost, a stored call's but 1. Panics if the stack is
    /// empty.
    /// SADDLER: SHAME(TALLFUNC)
    fn flat<Ty: MatchType, const SET: u128>(&mut self, live: u128, back: (usize, usize, Checkpoint)) -> Failable {
        let (typ, set) = const { (<Ty as MatchGroup<0>>::TYPEANALYSIS.ident, <Ty as MatchGroup<SET>>::GROUP) };
        let (pos, mark, start) = back;
        let since = self.stk.top().expect("peggen: `flat` with no entry to count on").5;
        self.stk.count(1);
        match self.stk.seek::<Ty>(set, pos) {
            Err(()) => return Failable::Mismatch,
            Ok(Some(end)) => {
                self.pos = end;
                return Failable::Success;
            }
            Ok(None) => {}
        }
        let mut free = None;
        let mut loose = |this: &Self| *free.get_or_insert_with(|| {
            THRESHOLD != usize::MAX && !this.stk.above::<Ty>(set, pos)
        });
        if self.mem.stored(typ, pos) && loose(self) {
            if let Some((out, end, msgs)) = self.mem.call((typ, set, pos)) {
                self.err.extend_from_slice(msgs);
                if out == Failable::Success {
                    self.rpn.push(Tag::Hole(Self::choose::<Ty, SET>, pos), &mut self.ckp);
                    self.hit = true;
                }
                self.pos = end;
                return out;
            }
        }
        let errs = const { <Ty as MatchGroup<0>>::TYPEANALYSIS.error != 0 };
        let (mut rest, mut out, outer) = (live, Failable::Mismatch, self.org);
        if errs {
            self.org = pos;
        }
        while rest != 0 {
            let vix = VIx::low(rest);
            rest &= !vix.bit();
            let tag = match Ty::variant(self, vix) {
                Failable::Success => vix,
                Failable::Mismatch => {
                    self.rollback(pos, mark, start);
                    continue;
                }
                Failable::Failure if !errs => {
                    out = Failable::Failure;
                    break;
                }
                Failable::Failure => {
                    let ties = const { <Ty as MatchGroup<0>>::TYPEANALYSIS.piece };
                    let fixes = vix.after(const { <Ty as MatchGroup<0>>::TYPEANALYSIS.error }, ties);
                    let (fail, kept) = (self.pos, self.err.split_off(mark));
                    let mut fixes = (0..fixes.count_ones()).scan(fixes, |left, _| {
                        let fix = VIx::low(*left);
                        *left &= !fix.bit();
                        Some(fix)
                    });
                    let fix = fixes.find(|&fix| {
                        self.rollback(pos, mark, start);
                        Ty::variant(self, fix) == Failable::Success
                    });
                    let Some(fix) = fix else {
                        self.err.truncate(mark);
                        self.err.extend(kept);
                        self.pos = fail;
                        out = Failable::Failure;
                        break;
                    };
                    fix
                }
            };
            self.rpn.push(Tag::Case(tag), &mut self.ckp);
            out = Failable::Success;
            break;
        }
        if errs {
            self.org = outer;
        }
        let cost = self.stk.top().expect("peggen: `flat` lost its entry to count on").5 - since;
        if cost > THRESHOLD && loose(self) && self.mem.again((typ, set, pos)) {
            self.stk.uncount(cost - 1);
            self.mem.keep((typ, set, pos), out, self.pos, &self.err[mark..]);
        }
        out
    }

    /// One round of the top's growth: tries `set`'s variants from the top's start on its seed with the `#[error]`
    /// step; skips those that missed before (outside `keep`), in `reuse[0]`, stops at those that matched, in
    /// `reuse[1]`, and skips `skip`'s lower ones not reading `seed` and those whose rest cannot follow it; `Doubt`
    /// if a skipped one may match.
    /// SADDLER: SHAME(TALLFUNC)
    fn round<Ty: MatchType>(
        &mut self, set: u128, keep: u128, reuse: &mut [u128; 2], skip: (u128, u128, u128), seed: Option<VIx>,
    ) -> Round {
        let (pos, end, err, at, _, _) = self.stk.top().expect("peggen: `round` without a running call");
        let (heads, reads): (&[u128; 128], &[u128; 128]) = const {
            (&{ <Ty as MatchGroup<0>>::TYPEANALYSIS.heads }, &{ <Ty as MatchGroup<0>>::TYPEANALYSIS.reads })
        };
        let (lower, outer, common) = skip;
        let reach = seed.map_or(0, |seed| reads[seed.get() as usize]);
        let skipped = set & lower & !reach;
        if skipped != 0 {
            self.stk.poke();
        }
        let mut rest = set & !reuse[0] & !skipped;
        if rest & reach != 0 {
            let tail = if let Some((rx, _, true)) = Ty::SPACETRIM { Some(rx) } else { None };
            let kept = rest & (self.follow::<Ty>(end, tail) | !reach);
            if kept != rest {
                self.stk.poke();
            }
            rest = kept;
        }
        while rest != 0 {
            let bit = rest & rest.wrapping_neg();
            rest ^= bit;
            if reuse[1] & bit != 0 {
                return Round::Stops;
            }
            let vix = VIx::low(bit);
            self.rollback(pos, err, at);
            let found = match Ty::variant(self, vix) {
                Failable::Success => Some(vix),
                Failable::Mismatch => None,
                Failable::Failure => {
                    let ties = const { <Ty as MatchGroup<0>>::TYPEANALYSIS.piece };
                    let fixes = vix.after(const { <Ty as MatchGroup<0>>::TYPEANALYSIS.error }, ties);
                    let mut fixes = (0..fixes.count_ones()).scan(fixes, |rest, _| {
                        let fix = VIx::low(*rest);
                        *rest &= !fix.bit();
                        Some(fix)
                    });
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
                if lower == 0 {
                    return Round::Grows(vix, tag);
                }
                let later = !(bit | (bit - 1));
                let probe = match seed {
                    Some(_) if outer & bit != 0 => return Round::Doubt,
                    Some(_) => set & lower & later & reach & !reads[vix.get() as usize],
                    None if common & bit != 0 => 0,
                    None => {
                        let (mut miss, mut left) = (0u128, set & lower);
                        while left != 0 {
                            let low = VIx::low(left);
                            left &= !low.bit();
                            let head = heads[low.get() as usize];
                            miss |= if head & bit == 0 { head } else { 0 };
                        }
                        set & !keep & later & miss
                    }
                };
                if probe != 0 && !self.probe::<Ty>(probe) {
                    return Round::Doubt;
                }
                return Round::Grows(vix, tag);
            }
        }
        Round::Stops
    }

    /// Runs each variant of `set` in order on the top's seed, its tags in front of the current match's, and whether
    /// each mismatched; then puts the match back as it was.
    fn probe<Ty: MatchType>(&mut self, set: u128) -> bool {
        let (pos, _, err, at, _, _) = self.stk.top().expect("peggen: `probe` without a running call");
        let (end, ckp, kept) = (self.pos, self.ckp, self.err.split_off(err));
        let front = self.rpn.ckpt(at);
        let (mut rest, mut quiet) = (set, true);
        while rest != 0 && quiet {
            let vix = VIx::low(rest);
            rest &= !vix.bit();
            (self.pos, self.ckp) = (pos, front);
            quiet = Ty::variant(self, vix) == Failable::Mismatch;
            self.rollback(pos, err, front);
        }
        self.err.extend(kept);
        (self.pos, self.ckp) = (end, ckp);
        quiet
    }

    /// The position, message count and current checkpoint.
    #[inline]
    fn snapshot(&self) -> (usize, usize, Checkpoint) {
        (self.pos, self.err.len(), self.ckp)
    }

    /// Whether the skip of `Ty`'s `space` regex that a call of `Ty` makes before itself under `SPACETRIM` eats
    /// nothing at `pos`, so a first item calling `Ty` there runs at `pos` and reads the seed of `Ty`'s running call
    /// there.
    fn settled<Ty: MatchType>(&mut self, pos: usize) -> bool {
        let Some((rx, true, _)) = Ty::SPACETRIM else {
            return true;
        };
        let back = self.pos;
        self.pos = pos;
        self.skip(rx);
        let calm = self.pos == pos;
        self.pos = back;
        calm
    }

    /// The variants of `Ty` whose items after a first call may start after that call ends at `end`
    /// (`TypeAnalysis::after`): at the place past the call's trailing trim `tail` and, outside
    /// `TypeAnalysis::glued`, one more skip of `Ty`'s `space` regex. Every variant at the end of the input.
    fn follow<Ty: MatchType>(&mut self, end: usize, tail: Option<&Regex>) -> u128 {
        let (after, glued): (&[u128; 256], u128) = const {
            (&{ <Ty as MatchGroup<0>>::TYPEANALYSIS.after }, <Ty as MatchGroup<0>>::TYPEANALYSIS.glued)
        };
        let back = self.pos;
        self.pos = end;
        if let Some(rx) = tail {
            self.skip(rx);
        }
        let near = self.pos;
        if let Some((rx, _, _)) = Ty::SPACETRIM {
            self.skip(rx);
        }
        let far = self.pos;
        self.pos = back;
        let bytes = self.inp.as_bytes();
        let at = |place: usize| bytes.get(place).map_or(u128::MAX, |&byte| after[usize::from(byte)]);
        at(far) & !glued | at(near) & glued
    }

    /// Whether the top's call, of `Ty` in group `set`, may use or fill the memo (`free` in docs/ARCH_MEMO.md): the
    /// memo is on, the call has a caller (not `root`), and no entry below it at its start is a type it reaches. The
    /// entries below do not change while it runs, so `known` keeps the answer.
    fn free<Ty: MatchType>(&self, root: bool, set: u128, known: &mut Option<bool>) -> bool {
        *known.get_or_insert_with(|| THRESHOLD != usize::MAX && !root && !self.stk.reach::<Ty>(set))
    }

    /// Back to `pos` with `err` messages, the tags undone to `rpn`, which becomes the current checkpoint. Panics if
    /// `err` is past the messages. Caller obligation: `rpn` is valid, which fulfills `RPNList::undo`'s.
    #[inline]
    fn rollback(&mut self, pos: usize, err: usize, rpn: Checkpoint) {
        assert!(err <= self.err.len(), "peggen: `rollback` got more messages than are recorded");
        self.rpn.undo(rpn);
        self.err.truncate(err);
        (self.pos, self.ckp) = (pos, rpn);
    }
}

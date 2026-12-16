use crate::ix::{ErrorKind, ErrorMsg, Failable, Memo, TIx, Tag, Tail, VIx};
use crate::stk::CallStack;
use crate::ttll::{Checkpoint, TTLList};
use crate::{Assembler, Callee, Match, Regex};
use alloc::rc::Rc;
use alloc::vec::Vec;

/// A call is stored only if running it again would cost more than this, in variants and items. `memo-all` stores
/// every call; `memo-off` none, and looks none up.
const THRESHOLD: usize = if cfg!(feature = "memo-off") {
    usize::MAX
} else if cfg!(feature = "memo-all") {
    0
} else {
    16
};

/// **Matcher** phase 1 state: the atoms that generated variant code calls.
/// * `inp` the input given to `new`.
/// * `pos` how many bytes of `inp` are matched.
/// * `err` the messages, in recording order.
/// * `ppn` the tags so far, in prefix order.
/// * `stk` the running group calls.
/// * `mem` the memo.
pub struct Matcher<'a> {
    inp: &'a str,
    pos: usize,
    err: Vec<ErrorMsg<'a>>,
    ppn: TTLList<Tag<'a>>,
    stk: CallStack,
    mem: Memo<'a>,
}

impl<'a> Matcher<'a> {
    /// Starts at the front of `input` with no tags, no messages, no running call and an empty memo.
    pub fn new(input: &'a str) -> Self {
        let (err, ppn, stk, mem) = (Vec::new(), TTLList::new(), CallStack::default(), Memo::default());
        Matcher { inp: input, pos: 0, err, ppn, stk, mem }
    }

    /// Ends phase 1. `Success` with no input left: runs each `Hole`'s call and each `Tail`'s items again in its place,
    /// dropping their messages, then `Ok` with an `Assembler` over the tags, and messages. Else `Err` with messages,
    /// plus a `Fatal` "parsing stops here" over the input left. Panics if a hole or tail fails again.
    /// Caller obligation: `done` is what the last element returned.
    pub fn end(mut self, done: Failable) -> Result<(Assembler<'a>, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
        if done == Failable::Success && self.pos == self.inp.len() && !self.mem.hit {
            return Ok((Assembler::new(self.ppn), self.err));
        }
        if done == Failable::Success && self.pos == self.inp.len() {
            let mut out = TTLList::new();
            let mut stack = Vec::from([core::mem::replace(&mut self.ppn, TTLList::new()).finalize()]);
            while let Some(read) = stack.last_mut() {
                match read.next() {
                    Some(Tag::Hole(call, pos)) => {
                        let err = self.err.len();
                        self.pos = pos;
                        assert!(call(&mut self) == Failable::Success, "peggen: a memoized call failed again");
                        self.err.truncate(err);
                        stack.push(core::mem::replace(&mut self.ppn, TTLList::new()).finalize());
                    }
                    Some(Tag::Tail(sep, item, pos, size)) => {
                        let err = self.err.len();
                        self.pos = pos;
                        for _ in 0..size {
                            let fine = sep(&mut self) == Failable::Success && item(&mut self) == Failable::Success;
                            assert!(fine, "peggen: a memoized repetition failed again");
                        }
                        self.err.truncate(err);
                        stack.push(core::mem::replace(&mut self.ppn, TTLList::new()).finalize());
                    }
                    Some(tag) => {
                        out.push(tag, &mut out.ckpt());
                    }
                    None => {
                        stack.pop();
                    }
                }
            }
            return Ok((Assembler::new(out), self.err));
        }
        let span = &self.inp[self.pos..];
        self.err.push(ErrorMsg { span, kind: ErrorKind::Fatal, text: "parsing stops here" });
        Err(self.err)
    }

    /// Records a message of `kind` over the input from the start of the innermost running group call, or from the
    /// front if none runs, to the current position. An `#[error]` variant calls it last, so it covers what it ate.
    pub fn message(&mut self, kind: ErrorKind, text: &'static str) {
        let from = self.stk.top().map_or(0, |top| top.0);
        self.err.push(ErrorMsg { span: &self.inp[from..self.pos], kind, text });
    }

    /// Eats `lit` at the front. `Mismatch` if the input does not start with it.
    pub fn literal(&mut self, lit: &str) -> Failable {
        if !self.inp[self.pos..].starts_with(lit) {
            return Failable::Mismatch;
        }
        self.pos += lit.len();
        Failable::Success
    }

    /// Eats what `rx` matches at the front and pushes `Text`. `Mismatch` if nothing matches there.
    pub fn regex(&mut self, rx: &Regex) -> Failable {
        let Some(end) = rx.find(&self.inp[self.pos..]) else {
            return Failable::Mismatch;
        };
        let text = &self.inp[self.pos..self.pos + end];
        self.ppn.push(Tag::Text(text), &mut self.ppn.ckpt());
        self.pos += end;
        Failable::Success
    }

    /// Eats the spaces `rx` matches at the front; pushes nothing; never misses.
    pub fn skip(&mut self, rx: &Regex) {
        if let Some(end) = rx.find(&self.inp[self.pos..]) {
            self.pos += end;
        }
    }

    /// Matches at most `max` items, `sep` before each but the first; an item that misses or eats nothing is rolled
    /// back and ends them. Past the first item, a stored tail that fits replaces the rest, as one `Tail` tag; a run
    /// that `max` did not cut stores its tails after items costing over `THRESHOLD`. Pushes `Many` before the items.
    /// `Failure` passes on; `Mismatch`, rolled back, if fewer than `min` matched.
    /// SADDLER: SHAME(TALLFUNC)
    pub fn repeat(
        &mut self, min: usize, max: usize,
        sep: fn(&mut Self) -> Failable,
        item: fn(&mut Self) -> Failable,
    ) -> Failable {
        let (pos, err, mut ppn) = self.snapshot();
        let (key, mut since, mut cut, mut lent) = ((item as usize, sep as usize), self.mem.cnt, false, 0);
        let (mut ends, mut offs, mut marks) = (Vec::new(), Vec::new(), Vec::new());
        let mut count = 0;
        loop {
            if count == max {
                cut = true;
                break;
            }
            let found = (count > 0).then(|| self.mem.rep.get(&(key.0, key.1, self.pos))).flatten();
            if let Some((tail, at)) = found.filter(|(tail, at)| tail.size - at <= max - count) {
                let size = tail.size - at;
                lent = tail.msgs.len() - tail.offs[*at];
                self.err.extend_from_slice(&tail.msgs[tail.offs[*at]..]);
                if size > 0 {
                    self.ppn.push(Tag::Tail(sep, item, self.pos, size), &mut self.ppn.ckpt());
                    self.mem.hit = true;
                }
                self.pos = tail.last;
                count += size;
                break;
            }
            self.mem.cnt += 1;
            let (at, mark, back) = self.snapshot();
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
                    offs.push(mark - err);
                    if self.mem.cnt - since > THRESHOLD {
                        marks.push(count);
                        since = self.mem.cnt;
                    }
                }
                Failable::Success | Failable::Mismatch => {
                    self.rollback(at, mark, back);
                    break;
                }
                Failable::Failure => return Failable::Failure,
            }
        }
        if !cut && !marks.is_empty() {
            offs.push(self.err.len() - err - lent);
            let (msgs, last) = (self.err[err..].to_vec(), self.pos);
            let tail = Rc::new(Tail { offs, msgs, size: count, last });
            for at in marks {
                self.mem.rep.insert((key.0, key.1, ends[at - 1]), (tail.clone(), at));
            }
        }
        if count < min {
            self.rollback(pos, err, ppn);
            return Failable::Mismatch;
        }
        self.ppn.push(Tag::Many(count), &mut ppn);
        Failable::Success
    }

    /// Calls `Ty`'s variants in `SET`; `0`: all but `Ty::ERROR`. `CallStack::trypush` gives `Mismatch`, a running
    /// seed (copying its tags), or a new call, which hides `Ty`'s older calls here; so, called by another call and
    /// with no other type it reaches running here (`CallStack::reach`), it may be in the memo. Else it grows in
    /// rounds: a round's first match, or a `Failure`'s first matching `#[error]` variant, replaces a shorter seed.
    /// Unrecovered `Failure` escalates from where it failed.
    /// SADDLER: SHAME(TALLFUNC)
    pub fn choose<Ty: Match, const SET: u128>(&mut self) -> Failable {
        let (typ, set) = const {
            let every = if Ty::VNAME.is_empty() { 0 } else { u128::MAX >> (128 - Ty::VNAME.len()) };
            (TIx::of(Ty::TITLE), if SET == 0 { every & !Ty::ERROR } else { SET })
        };
        let (pos, mark, ppn) = self.snapshot();
        let root = self.stk.top().is_none();
        match self.stk.trypush(typ, set, pos, mark, ppn) {
            Err(()) => return Failable::Mismatch,
            Ok(Some((end, _, seg))) => {
                self.ppn.copy(seg, &mut self.ppn.ckpt());
                self.pos = end;
                return Failable::Success;
            }
            Ok(None) => {}
        }
        let free = THRESHOLD != usize::MAX && !root && {
            if !self.mem.ret.contains_key(&typ) {
                let (mut seen, mut todo) = (Vec::from([typ]), Vec::from([Ty::LEFT]));
                while let Some(list) = todo.pop() {
                    for &Callee(title, left) in list {
                        let kind = TIx::of(title);
                        if !seen.contains(&kind) {
                            seen.push(kind);
                            todo.push(left());
                        }
                    }
                }
                seen.remove(0);
                seen.sort_unstable();
                self.mem.ret.insert(typ, seen);
            }
            !self.stk.reach(&self.mem.ret[&typ])
        };
        if let Some((out, end, list)) = free.then(|| self.mem.tab.get(&(typ, set, pos))).flatten() {
            let (out, end) = (*out, *end);
            self.err.extend_from_slice(list);
            self.stk.pop();
            if out == Failable::Success {
                self.ppn.push(Tag::Hole(Self::choose::<Ty, SET>, pos), &mut self.ppn.ckpt());
                self.mem.hit = true;
            }
            self.pos = end;
            return out;
        }
        let base = self.mem.cnt;
        let (mut miss, mut done, mut seeded) = (0u128, 0u128, false);
        let fail = 'grow: loop {
            let (_, end, err, mut ppn, hits) = self.stk.top().expect("peggen: `choose` lost its call");
            let mut rest = set & !miss;
            let first = loop {
                if rest == 0 {
                    break None;
                }
                let bit = rest & rest.wrapping_neg();
                rest ^= bit;
                if done & bit != 0 {
                    break 'grow false;
                }
                let vix = VIx(bit.trailing_zeros() as u16);
                self.rollback(pos, err, ppn);
                self.mem.cnt += 1;
                let since = self.stk.top().map_or(0, |top| top.4);
                let found = match Ty::variant(self, vix) {
                    Failable::Success => Some(vix),
                    Failable::Mismatch => None,
                    Failable::Failure => {
                        let after = Ty::ERROR.checked_shr(vix.0 as u32 + 1).unwrap_or(0);
                        let mut fixes = (vix.0 + 1..vix.0 + 1 + (!after).trailing_zeros() as u16).map(VIx);
                        let (fail, kept) = (self.pos, self.err.split_off(err));
                        let fix = fixes.find(|&fix| {
                            self.rollback(pos, err, ppn);
                            self.mem.cnt += 1;
                            Ty::variant(self, fix) == Failable::Success
                        });
                        if fix.is_none() {
                            self.err.truncate(err);
                            self.err.extend(kept);
                            self.pos = fail;
                            break 'grow true;
                        }
                        fix
                    }
                };
                match (self.stk.top().is_some_and(|top| top.4 == since), found) {
                    (true, Some(_)) => done |= bit,
                    (true, None) => miss |= bit,
                    (false, _) => {}
                }
                if let Some(tag) = found {
                    break Some((vix, tag));
                }
            };
            match first {
                Some((vix, tag)) if self.pos > end || !seeded => {
                    if seeded {
                        self.ppn.unlink(&mut ppn);
                    }
                    self.ppn.push(Tag::Variant(tag), &mut ppn);
                    self.stk.seed(vix, self.pos, self.err.len(), ppn);
                    seeded = true;
                    if self.stk.top().is_some_and(|top| top.4 == hits) {
                        break 'grow false;
                    }
                }
                _ => break 'grow false,
            }
        };
        let (end, err, ppn, _) = self.stk.pop();
        let out = match (fail, seeded) {
            (true, _) => Failable::Failure,
            (false, true) => Failable::Success,
            (false, false) => Failable::Mismatch,
        };
        if !fail {
            self.rollback(end, err, ppn);
        }
        if free && self.mem.cnt - base > THRESHOLD {
            self.mem.tab.insert((typ, set, pos), (out, self.pos, self.err[mark..].to_vec()));
            self.mem.cnt = base;
        }
        out
    }

    /// The position, message count and a fresh checkpoint.
    fn snapshot(&self) -> (usize, usize, Checkpoint) {
        (self.pos, self.err.len(), self.ppn.ckpt())
    }

    /// Back to `pos` with `err` messages, the tags undone to `ppn`. Panics if `err` is past the messages.
    /// Caller obligation: `ppn` is valid, which fulfills `TTLList::undo`'s.
    fn rollback(&mut self, pos: usize, err: usize, ppn: Checkpoint) {
        assert!(err <= self.err.len(), "peggen: `rollback` got more messages than are recorded");
        self.ppn.undo(ppn);
        self.err.truncate(err);
        self.pos = pos;
    }
}

use crate::chain::{Chain, ChainSnapshot, NodeId};
use crate::{Assembler, Match, ErrorMsg, ErrorKind, Regex, TGIx, Tag, VIx};
use alloc::vec::Vec;
use hashbrown::HashMap;
use rustc_hash::FxBuildHasher;

/// A call keeps a memo entry only with more branching points than this, and no message.
const MEMO_BRANCHES: usize = 16;

/// **Matcher** phase 1 state: the atoms that generated variant code calls.
/// * `ast` the tags so far, in prefix order.
/// * `err` the messages, in recording order.
/// * `inp` the input given to `new`.
/// * `pos` how many bytes of `inp` are matched.
/// * `act` the running group calls: group, start position, and whether a nested call marked it to grow.
/// * `rec` the growing call: group, reuse point, and the point a reuse moves to; `None` if no call grows.
/// * `hit` whether the growing call's seed was reused since its reuse point.
/// * `cmp` the branching points so far: variants tried and `repeat` items started; never rewound.
/// * `mem` the memo: at (position, group), `Some(len)` for a match of `len` bytes, `None` for `Mismatch`.
pub struct Matcher<'a> {
    ast: Chain<Tag<'a>>,
    err: Vec<ErrorMsg<'a>>,
    inp: &'a str,
    pos: usize,
    act: Vec<(TGIx, usize, bool)>,
    rec: Option<(TGIx, MatcherSnapshot, MatcherSnapshot)>,
    hit: bool,
    cmp: usize,
    mem: HashMap<(usize, TGIx), Option<usize>, FxBuildHasher>,
}

/// **Failable** how matching an element ended; the caller can always rewind or go on.
/// * `Success` matched; the next element goes on from here.
/// * `Mismatch` no match before `%`; the choice tries the next variant.
/// * `Failure` an element after `%` failed; the choice tries the `#[error]` variants after it.
/// * `Fatal` no `#[error]` variant recovered: the parse ends; inside an `#[error]` pattern it becomes `Mismatch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    Success,
    Mismatch,
    Failure,
    Fatal,
}

/// **MatcherSnapshot** a point that `rewind` restores; it stays on the stack of the method that took it.
/// * `ast` the chain point.
/// * `err` the message count.
/// * `pos` the position.
/// * `hit` whether the seed was reused since the reuse point.
#[derive(Clone, Copy, PartialEq, Eq)]
struct MatcherSnapshot {
    ast: ChainSnapshot,
    err: usize,
    pos: usize,
    hit: bool,
}

impl<'a> Matcher<'a> {
    /// Starts at the front of `input` with no tags, no messages and an empty memo.
    pub fn new(input: &'a str) -> Self {
        let (ast, err, act, mem) = (Chain::new(), Vec::new(), Vec::new(), HashMap::default());
        Matcher { ast, err, inp: input, pos: 0, act, rec: None, hit: false, cmp: 0, mem }
    }

    
    /// Ends phase 1. `Success` with no input left: runs each `Hole`'s call again in its place, then `Ok` with an
    /// `Assembler` over the chain, and messages. Else `Err` with messages, plus a `Fatal` "parsing stops here" over the
    /// input left unless `done` is `Fatal`. Panics if a hole's call fails again.
    /// Caller obligation: `done` is what the last element returned.
    pub fn end(mut self, done: Failable) -> Result<(Assembler<'a>, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
        match done {
            Failable::Success if self.pos == self.inp.len() => {
                let mut out = Chain::new();
                let mut stack = Vec::from([core::mem::replace(&mut self.ast, Chain::new()).into_iter()]);
                while let Some(read) = stack.last_mut() {
                    match read.next() {
                        Some(Tag::Hole(call, pos)) => {
                            let err = self.err.len();
                            self.pos = pos;
                            let same = call(&mut self) == Failable::Success && self.err.len() == err;
                            assert!(same, "peggen: a memoized call ran again to another result");
                            stack.push(core::mem::replace(&mut self.ast, Chain::new()).into_iter());
                        }
                        Some(tag) => {
                            out.insert(tag, out.snapshot(None));
                        }
                        None => {
                            stack.pop();
                        }
                    }
                }
                Ok((Assembler::new(out), self.err))
            }
            Failable::Fatal => Err(self.err),
            _ => {
                let span = &self.inp[self.pos..];
                self.err.push(ErrorMsg { span, kind: ErrorKind::Fatal, text: "parsing stops here" });
                Err(self.err)
            }
        }
    }

    /// Records a message of `kind` over the input from the start of the innermost running group call, or from the
    /// front if none runs, to the current position. An `#[error]` variant calls it last, so it covers what it ate.
    pub fn message(&mut self, kind: ErrorKind, text: &'static str) {
        let from = self.act.last().map_or(0, |call| call.1);
        self.err.push(ErrorMsg { span: &self.inp[from..self.pos], kind, text });
    }

    /// Eats `lit` at the front. `Mismatch` if the input does not start with it.
    pub fn literal(&mut self, lit: &str) -> Failable {
        match {
            let this = &self;
            &this.inp[this.pos..]
        }.starts_with(lit) {
            true => {
                self.pos += lit.len();
                Failable::Success
            }
            false => Failable::Mismatch,
        }
    }

    /// Eats what `rx` matches at the front and pushes `Text`. `Mismatch` if nothing matches there.
    pub fn regex(&mut self, rx: &Regex) -> Failable {
        match rx.find({
            let this = &self;
            &this.inp[this.pos..]
        }) {
            Some(end) => {
                let text = &self.inp[self.pos..self.pos + end];
                self.ast.insert(Tag::Text(text), self.ast.snapshot(None));
                self.pos += end;
                Failable::Success
            }
            None => Failable::Mismatch,
        }
    }

    /// Eats the spaces `rx` matches at the front; pushes nothing; never misses.
    pub fn skip(&mut self, rx: &Regex) {
        if let Some(end) = rx.find({
            let this = &self;
            &this.inp[this.pos..]
        }) {
            self.pos += end;
        }
    }

    /// Matches at most `max` items, `sep` before each but the first; an item that misses or eats nothing is rewound
    /// and ends them. Then pushes a `Many` tag, linked before the items. `Failure` and `Fatal` pass on; `Mismatch`,
    /// rewound, if fewer than `min` matched.
    pub fn repeat(
        &mut self, min: usize, max: usize, 
        sep: fn(&mut Self) -> Failable, 
        item: fn(&mut Self) -> Failable,
    ) -> Failable {
        let start = self.snapshot();
        let mut count = 0;
        while count < max {
            let snap = self.snapshot();
            self.cmp += 1;
            let step = match count > 0 {
                true => match sep(self) {
                    Failable::Success => item(self),
                    other => other,
                },
                false => item(self),
            };
            match step {
                Failable::Success if self.pos > snap.pos => count += 1,
                Failable::Success | Failable::Mismatch => {
                    self.rewind(snap);
                    break;
                }
                other => return other,
            }
        }
        if count < min {
            self.rewind(start);
            return Failable::Mismatch;
        }
        self.ast.insert(Tag::Many(count), start.ast);
        Failable::Success
    }

    /// One call of `Ty`'s variants in `SET`; `0`: all but `Ty::ERROR`. Reuses `rec`'s seed at its reuse point if this
    /// group's. Else `Mismatch`, marking a running call of it here. Under an earlier call, a memo entry gives
    /// `Mismatch` or a `Hole`. Else tries the variants, `rescue` after `Failure`, `grow` if marked, memoizing past
    /// `MEMO_BRANCHES`. Fulfills `grow`'s obligation.
    /// SADDLER: SHAME(TALLFUNC)
    pub fn group<Ty: Match, const SET: u128>(&mut self) -> Failable {
        let (owner, set) = const {
            let every = if Ty::VNAME.is_empty() { 0 } else { u128::MAX >> (128 - Ty::VNAME.len()) };
            let set = if SET == 0 { every & !Ty::ERROR } else { SET };
            (TGIx::of(Ty::TITLE, set), set)
        };
        if let Some((group, from, after)) = self.rec {
            if group == owner && self.snapshot() == from {
                self.rewind(after);
                return Failable::Success;
            }
        }
        let (pos, cmp) = (self.pos, self.cmp);
        let running = self.act.iter_mut().rev().take_while(|call| call.1 == pos).find(|call| call.0 == owner);
        if let Some((_, _, again)) = running {
            *again = true;
            return Failable::Mismatch;
        }
        let free = self.act.last().is_some_and(|call| call.1 != pos);
        match free.then(|| self.mem.get(&(pos, owner)).copied()).flatten() {
            Some(None) => return Failable::Mismatch,
            Some(Some(len)) => {
                self.ast.insert(Tag::Hole(Self::group::<Ty, SET>, pos), self.ast.snapshot(None));
                self.pos += len;
                return Failable::Success;
            }
            None => {}
        }
        self.act.push((owner, pos, false));
        let start = self.snapshot();
        let mut rest = set;
        let mut done = Failable::Mismatch;
        while rest != 0 && done == Failable::Mismatch {
            let vix = VIx(rest.trailing_zeros() as u16);
            rest &= rest - 1;
            self.cmp += 1;
            self.rewind(start);
            done = match Ty::variant(self, vix) {
                Failable::Success => {
                    let root = self.ast.insert(Tag::Variant(vix), start.ast);
                    match self.act.last().is_some_and(|call| call.2) {
                        true => self.grow::<Ty>(owner, set, start, root),
                        false => Failable::Success,
                    }
                }
                Failable::Mismatch => Failable::Mismatch,
                Failable::Failure => self.rescue::<Ty>(vix, start),
                Failable::Fatal => Failable::Fatal,
            };
        }
        if done == Failable::Mismatch {
            self.rewind(start);
        }
        self.act.pop();
        let keep = free && self.cmp - cmp > MEMO_BRANCHES && self.err.len() == start.err;
        match done {
            Failable::Success if keep => self.mem.insert((pos, owner), Some(self.pos - pos)),
            Failable::Mismatch if keep => self.mem.insert((pos, owner), None),
            _ => None,
        };
        done
    }

    /// Grows a marked call of `owner` from `start`, root `seed`. Reuse point: `start`'s position, the seed in the
    /// chain, no reuse yet. Each try of `set` starts there; the first eating past the seed gets a new root; unless it
    /// reused the seed, `purge` first drops it.
    /// Caller obligation: `group` calls it after its first match. Fulfills `Chain::purge`'s obligation.
    fn grow<Ty: Match>(&mut self, owner: TGIx, set: u128, start: MatcherSnapshot, mut seed: NodeId) -> Failable {
        let outer = self.rec;
        let mut kept = self.hit;
        let done = 'round: loop {
            let snap = self.snapshot();
            let from = MatcherSnapshot { ast: self.ast.snapshot(Some(start.ast)), pos: start.pos, hit: false, ..snap };
            let after = MatcherSnapshot { pos: snap.pos, hit: true, ..from };
            self.rec = Some((owner, from, after));
            let mut rest = set;
            while rest != 0 {
                let vix = VIx(rest.trailing_zeros() as u16);
                rest &= rest - 1;
                self.rewind(from);
                self.cmp += 1;
                match Ty::variant(self, vix) {
                    Failable::Success if self.pos > snap.pos => {
                        if !self.hit {
                            self.ast.purge(start.ast, Some(seed));
                            kept = start.hit;
                        }
                        seed = self.ast.insert(Tag::Variant(vix), start.ast);
                        continue 'round;
                    }
                    Failable::Success | Failable::Mismatch => {}
                    Failable::Failure => break 'round self.rescue::<Ty>(vix, start),
                    Failable::Fatal => break 'round Failable::Fatal,
                }
            }
            self.rewind(after);
            self.hit = kept;
            break 'round Failable::Success;
        };
        self.rec = outer;
        done
    }

    /// After `Ty`'s variant `vix` returned `Failure`, rewinds to `start` and tries the `ERROR` run after `vix`; the
    /// first that matches gets its tag: `Success`. Else `Fatal`, with a message over what the failed try ate.
    /// Caller obligation: the call that took `start` is running, and `vix`'s try began at or after it.
    fn rescue<Ty: Match>(&mut self, vix: VIx, start: MatcherSnapshot) -> Failable {
        let span = &self.inp[start.pos..self.pos];
        self.rewind(start);
        let after = Ty::ERROR.checked_shr(vix.0 as u32 + 1).unwrap_or(0);
        for fix in vix.0 + 1..vix.0 + 1 + (!after).trailing_zeros() as u16 {
            self.cmp += 1;
            match Ty::variant(self, VIx(fix)) {
                Failable::Success => {
                    self.ast.insert(Tag::Variant(VIx(fix)), start.ast);
                    return Failable::Success;
                }
                Failable::Mismatch | Failable::Failure | Failable::Fatal => self.rewind(start),
            }
        }
        let text = "no match after `%`, and no `#[error]` variant matched";
        self.err.push(ErrorMsg { span, kind: ErrorKind::Fatal, text });
        Failable::Fatal
    }

    /// The current chain point, message count, position and reuse flag. At the growing call's reuse point it returns
    /// that point, whose anchor is where the growing call's tag goes, so a call starting there inserts its tag before
    /// the seed.
    fn snapshot(&self) -> MatcherSnapshot {
        let now = MatcherSnapshot { ast: self.ast.snapshot(None), err: self.err.len(), pos: self.pos, hit: self.hit };
        match self.rec {
            Some((_, from, _)) if MatcherSnapshot { ast: self.ast.snapshot(Some(from.ast)), ..now } == from => from,
            _ => now,
        }
    }

    /// Moves to `snap`: purges the chain to its point, and sets messages, position and reuse flag to its own; `snap`
    /// may have a further position, as `after` does. Panics if `snap` holds more messages.
    /// Caller obligation: `snap` was taken from this matcher by a method that is still running, which fulfills
    /// `Chain::purge`'s.
    fn rewind(&mut self, snap: MatcherSnapshot) {
        let fits = snap.err <= self.err.len();
        assert!(fits, "peggen: `rewind` got a snapshot from another matcher or from a later point");
        self.ast.purge(snap.ast, None);
        self.err.truncate(snap.err);
        self.pos = snap.pos;
        self.hit = snap.hit;
    }
}

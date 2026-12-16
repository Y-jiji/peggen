use crate::ttll::{Checkpoint, TTLList};
use crate::ix::TIx;
use crate::{Assembler, Match, MatchNested, ErrorMsg, ErrorKind, Regex, TGIx, Tag, VIx};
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
/// * `act` the running group calls: type, group, start position, and whether a nested call marked it to grow.
/// * `rec` the growing call: type, the seed's variant, reuse point, and the point a reuse moves to; `None` if none.
/// * `hit` whether the growing call's seed was reused since its reuse point.
/// * `cmp` the branching points so far: variants tried and `repeat` items started; never rewound.
/// * `mem` the memo: at (position, group), `Some(len)` for a match of `len` bytes, `None` for `Mismatch`.
pub struct Matcher<'a> {
    ast: TTLList<Tag<'a>>,
    err: Vec<ErrorMsg<'a>>,
    inp: &'a str,
    pos: usize,
    act: Vec<(TIx, TGIx, usize, bool)>,
    rec: Option<(TIx, VIx, MatcherSnapshot, MatcherSnapshot)>,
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
/// * `ast` the checkpoint `rewind` undoes to; at the reuse point, a duplicate of the growing call's.
/// * `own` a fresh `ckpt` taken at that point: a tag pushed at it lands after the seed.
/// * `err` the message count.
/// * `pos` the position.
/// * `hit` whether the seed was reused since the reuse point.
#[derive(Clone, Copy, PartialEq, Eq)]
struct MatcherSnapshot {
    ast: Checkpoint,
    own: Checkpoint,
    err: usize,
    pos: usize,
    hit: bool,
}

impl<'a> Matcher<'a> {
    /// Starts at the front of `input` with no tags, no messages and an empty memo.
    pub fn new(input: &'a str) -> Self {
        let (ast, err, act, mem) = (TTLList::new(), Vec::new(), Vec::new(), HashMap::default());
        Matcher { ast, err, inp: input, pos: 0, act, rec: None, hit: false, cmp: 0, mem }
    }

    
    /// Ends phase 1. `Success` with no input left: runs each `Hole`'s call again in its place, then `Ok` with an
    /// `Assembler` over the list, and messages. Else `Err` with messages, plus a `Fatal` "parsing stops here" over the
    /// input left unless `done` is `Fatal`. Panics if a hole's call fails again.
    /// Caller obligation: `done` is what the last element returned.
    pub fn end(mut self, done: Failable) -> Result<(Assembler<'a>, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
        match done {
            Failable::Success if self.pos == self.inp.len() => {
                let mut out = TTLList::new();
                let mut stack = Vec::from([core::mem::replace(&mut self.ast, TTLList::new()).finalize()]);
                while let Some(read) = stack.last_mut() {
                    match read.next() {
                        Some(Tag::Hole(call, pos)) => {
                            let err = self.err.len();
                            self.pos = pos;
                            let same = call(&mut self) == Failable::Success && self.err.len() == err;
                            assert!(same, "peggen: a memoized call ran again to another result");
                            stack.push(core::mem::replace(&mut self.ast, TTLList::new()).finalize());
                        }
                        Some(tag) => {
                            out.push(tag, &mut out.ckpt());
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
        let from = self.act.last().map_or(0, |call| call.2);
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
                self.ast.push(Tag::Text(text), &mut self.ast.ckpt());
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
    /// and ends them. Then pushes a `Many` tag before the items, at a duplicate of its start's `ast` if the seed was
    /// read in place, else of its `own`. `Failure` and `Fatal` pass on; `Mismatch`, rewound, if fewer than `min`
    /// matched. Fulfills `TTLList::push`'s obligation.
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
        let mut at = if self.hit { start.ast } else { start.own };
        self.ast.push(Tag::Many(count), &mut at);
        Failable::Success
    }

    /// Calls `Ty`'s variants in `SET` as `enter` does; `Ty` is not `nullable`, so every call eats input.
    pub fn group<Ty: MatchNested, const SET: u128>(&mut self) -> Failable {
        self.enter::<Ty, SET>()
    }

    /// Calls `Ty`'s variants in `SET`; `0`: all but `Ty::ERROR`. At `rec`'s reuse point, takes a seed of `Ty` with its
    /// variant in `SET`. Else `Mismatch` if `Ty` grows here or this group runs here, marking `Ty`'s outermost call
    /// here. Else a memo entry under an earlier call, or the variants: tag pushed, as `repeat` pushes, `rescue`, `grow`
    /// if marked, memo. Fulfills `grow`'s obligation and `TTLList::push`'s.
    /// SADDLER: SHAME(TALLFUNC)
    pub(crate) fn enter<Ty: Match, const SET: u128>(&mut self) -> Failable {
        let (owner, kind, set) = const {
            let every = if Ty::VNAME.is_empty() { 0 } else { u128::MAX >> (128 - Ty::VNAME.len()) };
            let set = if SET == 0 { every & !Ty::ERROR } else { SET };
            (TGIx::of(Ty::TITLE, set), TIx::of(Ty::TITLE), set)
        };
        if let Some((typ, vix, from, after)) = self.rec {
            if typ == kind && set >> vix.0 & 1 == 1 && self.snapshot() == from {
                self.rewind(after);
                return Failable::Success;
            }
        }
        let (pos, cmp) = (self.pos, self.cmp);
        let growing = self.rec.is_some_and(|(typ, _, from, _)| typ == kind && from.pos == pos);
        let first = self.act.len() - self.act.iter().rev().take_while(|call| call.2 == pos).count();
        if growing || self.act[first..].iter().any(|call| call.1 == owner) {
            if let Some(call) = self.act[first..].iter_mut().find(|call| call.0 == kind) {
                call.3 = true;
            }
            return Failable::Mismatch;
        }
        let free = self.act.last().is_some_and(|call| call.2 != pos);
        match free.then(|| self.mem.get(&(pos, owner)).copied()).flatten() {
            Some(None) => return Failable::Mismatch,
            Some(Some(len)) => {
                self.ast.push(Tag::Hole(Self::enter::<Ty, SET>, pos), &mut self.ast.ckpt());
                self.pos += len;
                return Failable::Success;
            }
            None => {}
        }
        self.act.push((kind, owner, pos, false));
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
                    let mut root = if self.hit { start.ast } else { start.own };
                    self.ast.push(Tag::Variant(vix), &mut root);
                    match self.act.last().is_some_and(|call| call.3) {
                        true => self.grow::<Ty>(vix, set, start, root),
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

    /// Grows `Ty`'s marked call from `start`; its tag of variant `label` was pushed at `root`. Reuse point: `start`'s
    /// position right after `root`'s last operation, no reuse yet. Each try of `set` starts there; the first eating
    /// past the seed pushes a new tag at `root`; unless it reused the seed, `unlink` at `root` first drops it.
    /// Caller obligation: `enter` calls it after its first match. Fulfills `TTLList`'s obligations.
    fn grow<Ty: Match>(&mut self, mut label: VIx, set: u128, start: MatcherSnapshot, mut root: Checkpoint) -> Failable {
        let owner = const { TIx::of(Ty::TITLE) };
        let outer = self.rec;
        let mut kept = self.hit;
        let done = 'round: loop {
            let snap = self.snapshot();
            let from = MatcherSnapshot { ast: root, pos: start.pos, hit: false, ..snap };
            let after = MatcherSnapshot { pos: snap.pos, hit: true, ..from };
            self.rec = Some((owner, label, from, after));
            let mut rest = set;
            while rest != 0 {
                let vix = VIx(rest.trailing_zeros() as u16);
                rest &= rest - 1;
                self.rewind(from);
                self.cmp += 1;
                match Ty::variant(self, vix) {
                    Failable::Success if self.pos > snap.pos => {
                        if !self.hit {
                            self.ast.unlink(&mut root);
                            kept = start.hit;
                        }
                        self.ast.push(Tag::Variant(vix), &mut root);
                        label = vix;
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
    /// first that matches gets its tag, pushed as `repeat` pushes: `Success`. Else `Fatal`, with a message over what
    /// the failed try ate.
    /// Caller obligation: the call that took `start` is running, and `vix`'s try began at or after it.
    fn rescue<Ty: Match>(&mut self, vix: VIx, start: MatcherSnapshot) -> Failable {
        let span = &self.inp[start.pos..self.pos];
        self.rewind(start);
        let after = Ty::ERROR.checked_shr(vix.0 as u32 + 1).unwrap_or(0);
        for fix in vix.0 + 1..vix.0 + 1 + (!after).trailing_zeros() as u16 {
            self.cmp += 1;
            match Ty::variant(self, VIx(fix)) {
                Failable::Success => {
                    let mut at = if self.hit { start.ast } else { start.own };
                    self.ast.push(Tag::Variant(VIx(fix)), &mut at);
                    return Failable::Success;
                }
                Failable::Mismatch | Failable::Failure | Failable::Fatal => self.rewind(start),
            }
        }
        let text = "no match after `%`, and no `#[error]` variant matched";
        self.err.push(ErrorMsg { span, kind: ErrorKind::Fatal, text });
        Failable::Fatal
    }

    /// The current checkpoint, message count, position and reuse flag. At the growing call's reuse point, where all
    /// but `ast` equal that point, it returns that point, whose checkpoint duplicates the growing call's, so a call
    /// starting there that reads the seed pushes its tag before the seed.
    fn snapshot(&self) -> MatcherSnapshot {
        let (ast, err, pos, hit) = (self.ast.ckpt(), self.err.len(), self.pos, self.hit);
        let now = MatcherSnapshot { ast, own: ast, err, pos, hit };
        match self.rec {
            Some((_, _, from, _)) if MatcherSnapshot { ast: from.ast, ..now } == from => from,
            _ => now,
        }
    }

    /// Moves to `snap`: undoes the list to its checkpoint, and sets messages, position and reuse flag to its own;
    /// `snap` may have a further position, as `after` does. Panics if `snap` holds more messages.
    /// Caller obligation: `snap` was taken from this matcher by a method that is still running, which fulfills
    /// `TTLList::undo`'s.
    fn rewind(&mut self, snap: MatcherSnapshot) {
        let fits = snap.err <= self.err.len();
        assert!(fits, "peggen: `rewind` got a snapshot from another matcher or from a later point");
        self.ast.undo(snap.ast);
        self.err.truncate(snap.err);
        self.pos = snap.pos;
        self.hit = snap.hit;
    }
}

use crate::chain::{Chain, ChainSnapshot, NodeId};
use crate::{Assembler, Match, ErrorMsg, ErrorKind, Regex, TGIx, Tag, VIx};
use alloc::vec::Vec;

/// Phase 1 state: the atoms a variant's generated code calls, each working in place and returning `Failable`.
pub struct Matcher<'a> {
    /// Tags so far, parent before children.
    ast: Chain<Tag<'a>>,
    /// Messages, in the order they were recorded.
    err: Vec<ErrorMsg<'a>>,
    /// The input given to `new`; it never changes.
    inp: &'a str,
    /// How many bytes of `inp` are matched.
    pos: usize,
    /// The calls of variant groups still running, in start order: group, start position, and whether a call of the
    /// same group at the same place cut it off, so it must repeat. The calls at one place sit at the end.
    act: Vec<(TGIx, usize, bool)>,
    /// The growing call's group, its reuse point, where each try starts, and the point a reuse of its seed moves to;
    /// `None` when no call grows.
    rec: Option<(TGIx, MatcherSnapshot, MatcherSnapshot)>,
    /// Whether the growing call's seed was reused since its reuse point; `rewind` restores it.
    hit: bool,
}

/// How matching an element ended. The matcher stays with the caller, which can always rewind or go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failable {
    /// Matched; the next element goes on from here.
    Success,
    /// No match before `%`; the choice rewinds and tries the next variant.
    Mismatch,
    /// An element after `%` failed, or a part returned `Failure`; the choice tries the `#[error]` variants after it.
    Failure,
    /// No `#[error]` variant recovered; the parse ends, 
    /// unless an `#[error]` pattern called it, which makes it `Mismatch`.
    Fatal,
}

/// A point to rewind to: chain point, message count, position, and whether the seed was reused. It stays on the call
/// stack of the method that took it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct MatcherSnapshot {
    ast: ChainSnapshot,
    err: usize,
    pos: usize,
    hit: bool,
}

impl<'a> Matcher<'a> {
    /// Starts at the front of `input` with no tags and no messages.
    pub fn new(input: &'a str) -> Self {
        Matcher { ast: Chain::new(), err: Vec::new(), inp: input, pos: 0, act: Vec::new(), rec: None, hit: false }
    }

    
    /// Ends phase 1. `Success` with no input left: `Ok` with an `Assembler` over the chain, and the messages. Else
    /// `Err` with the messages, plus a `Fatal` "parsing stops here" over the input left unless `done` is `Fatal`.
    /// Caller obligation: `done` is what the last element returned.
    pub fn end(mut self, done: Failable) -> Result<(Assembler<'a>, Vec<ErrorMsg<'a>>), Vec<ErrorMsg<'a>>> {
        match done {
            Failable::Success if self.pos == self.inp.len() => Ok((Assembler::new(self.ast), self.err)),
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

    /// One call of `Ty`'s variants in `SET`, bit `n` for `VIx(n)`; `0` means all but `Ty::ERROR`. Reuses the seed if
    /// `rec` is this group's and at its reuse point. Else `Mismatch` if a call of it runs here, marking that call. Else
    /// tries the variants, `rescue` after `Failure`; a match while marked goes on in `grow`.
    /// Fulfills `grow`'s obligation.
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
        let pos = self.pos;
        let running = self.act.iter_mut().rev().take_while(|call| call.1 == pos).find(|call| call.0 == owner);
        if let Some((_, _, again)) = running {
            *again = true;
            return Failable::Mismatch;
        }
        self.act.push((owner, pos, false));
        let start = self.snapshot();
        let mut rest = set;
        let mut done = Failable::Mismatch;
        while rest != 0 && done == Failable::Mismatch {
            let vix = VIx(rest.trailing_zeros() as u16);
            rest &= rest - 1;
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
